import DesignSystem
import Domain
import Stores
import SwiftUI
import Wire

/// Home's three groups, of the sessions in `ids`.
struct SessionGroups: Equatable {
    var upNext: [String]
    var working: [String]
    var recent: [String]

    init(upNext: [String], cards: [Sidebar.Card], ids: Set<String>) {
        self.upNext = upNext.filter(ids.contains)
        let cards = cards.filter { ids.contains($0.id) }
        working = Workspaces.working(cards)
        recent = Workspaces.recent(cards, skipping: Set(upNext))
    }

    var isEmpty: Bool { upNext.isEmpty && working.isEmpty && recent.isEmpty }
}

@MainActor
struct UpNextSections: View {
    let host: HostModel
    let mac: String
    let groups: SessionGroups
    let places: SessionPlaces
    @Binding var action: RowAction?
    var swiped: Set<String> = []
    @State private var showsAll = false
    private static let recentLimit = 20

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            group("Up next", groups.upNext, look: true)
            group("Working", groups.working)
            group("Recent", groups.recent, limit: showsAll ? .max : Self.recentLimit)
        }
    }

    @ViewBuilder
    private func group(_ title: String, _ ids: [String], look: Bool = false, limit: Int = .max) -> some View {
        if !ids.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                SectionHeader(title, count: "\(ids.count)")
                SessionCard(host: host, mac: mac, ids: Array(ids.prefix(limit)), look: look, action: $action, swiped: swiped, meta: meta)
                if ids.count > limit {
                    Button("Show all \(ids.count)") { showsAll = true }
                        .font(Typography.footnote).foregroundStyle(Palette.text2.color)
                        .frame(maxWidth: .infinity, minHeight: HitTarget.minimum)
                }
            }
        }
    }

    private func meta(_ session: SessionModel) -> [MetaLine.Part] {
        let status = session.status
        let ask = SessionText.ask(session.summary, status, requests: session.requests).map { MetaLine.Part.ask($0, Self.color(status)) }
        return places.meta(session.id, pinned: session.summary.pinned == true, ask: ask)
    }

    private static func color(_ status: Status) -> Token {
        switch status {
        case .needsYou: Palette.amber
        case .failed: Palette.red
        case .done: Palette.green
        default: Palette.text2
        }
    }
}

@MainActor
struct SessionCard: View {
    let host: HostModel
    let mac: String
    let ids: [String]
    var look = false
    var answers = true
    @Binding var action: RowAction?
    var swiped: Set<String> = []
    let meta: (SessionModel) -> [MetaLine.Part]

    var body: some View {
        GroupCard(ids, id: \.self) { id in
            if let session = host.sessions.session(id) {
                let ask = answers ? session.requests.first.flatMap { SessionText.answersInPlace($0) && host.canApprove ? $0 : nil } : nil
                VStack(spacing: 0) {
                    PushRow(value: Route.chat(mac: mac, agentId: id)) {
                        SessionRow(session: session, meta: meta(session), look: look)
                    }
                    if let ask { AnswerRow(host: host, request: ask) }
                }
                .modifier(SessionActions(host: host, session: session, action: $action, open: swiped.contains(id)))
            }
        }
    }
}

/// Apart from the row's push target, so a press can't also open the chat.
@MainActor
private struct AnswerRow: View {
    let host: HostModel
    let request: PermissionRequest
    /// By request id: the next ask queued on the session takes this row over and needs its own answer.
    @State private var answering: String?
    @State private var failed: String?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xxs) {
            HStack(spacing: Space.s) {
                Text(SessionText.subject(request)).font(.system(size: 12, design: .monospaced)).foregroundStyle(Palette.text2.color)
                    .lineLimit(1).truncationMode(.tail).frame(maxWidth: .infinity, alignment: .leading)
                Button("Deny") { answer(.deny) }.buttonStyle(.action(.secondary, size: .small))
                Button("Approve") { answer(.allow) }.buttonStyle(.action(.primary, size: .small))
            }
            .disabled(answering == request.requestId || host.link != .online)
            if failed == request.requestId {
                Text("Couldn't send your answer. Try again.").textStyle(.footnote).foregroundStyle(Palette.red.color)
            }
        }
        .padding(.leading, 52)
        .padding(.trailing, Space.m)
        .padding(.top, -10)
        .padding(.bottom, Space.xs)
    }

    private func answer(_ decision: Decision) {
        let id = request.requestId
        guard host.link == .online, host.canApprove, host.sessions.requests[id] != nil, answering != id else { return }
        answering = id
        failed = nil
        Haptics.tap()
        Task {
            do {
                try await host.answer(request, decision)
                Haptics.success()
            } catch {
                if answering == id { answering = nil }
                failed = id
                Haptics.warning()
            }
        }
    }
}
