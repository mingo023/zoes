import DesignSystem
import Domain
import Stores
import SwiftUI

/// Home with Threads picked: chats started with no project, and loose rows, sessions in a folder no project holds, under
/// their path in grey mono. "New thread" starts a session with no project.
@MainActor
struct ThreadsScope: View {
    let host: HostModel
    let mac: String
    let ids: [String]
    @Binding var making: Making?
    @Binding var action: RowAction?
    var swiped: [String: HorizontalEdge] = [:]

    /// An empty project, not nil, which the sheet fills with the first one.
    static let newThread = Making.session(project: "", place: nil)

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SectionHeader("Threads", count: "\(ids.count)") {
                Button { making = Self.newThread } label: {
                    HStack(spacing: 4) {
                        Icon.plus.image(size: 14).font(.system(size: 13, weight: .medium))
                        Text("New thread").font(.system(size: 13, weight: .medium))
                    }
                    .foregroundStyle(Palette.text.color)
                    .padding(.leading, Space.s)
                    .padding(.trailing, 10)
                    .frame(height: 28)
                    .cardBackground(radius: 14)
                    .padding(.vertical, -5)
                }
                .buttonStyle(.plain)
            }
            if ids.isEmpty {
                EmptyState("No threads yet", detail: "Chats with no project, and folders no project holds, show here.")
                    .padding(.vertical, Space.xl)
                    .cardBackground()
            } else {
                GroupCard(ids, id: \.self) { id in
                    if let session = host.sessions.session(id) {
                        PushRow(value: Route.chat(mac: mac, agentId: id)) { ThreadRow(session: session) }
                            .swipe(trailing: .close { action = .close(sessionId: id, title: SessionText.title(session.summary)) }, open: swiped[id])
                            .contextMenu {
                                ChoiceButtons([Choice(title: "Close Session", icon: .close, destructive: true) {
                                    action = .close(sessionId: id, title: SessionText.title(session.summary))
                                }])
                            }
                    }
                }
            }
        }
    }
}

/// A thread's row: a folder, its title, and for a loose one the folder it runs in; at the end its glyph while it works,
/// else how long ago it moved.
@MainActor
struct ThreadRow: View {
    let session: SessionModel
    @Environment(\.staleSince) private var stale

    var body: some View {
        let s = session.summary
        let loose = s.chatOnly != true
        HStack(spacing: Space.m) {
            Icon.folder.image(size: 18).font(.system(size: 15)).foregroundStyle(Palette.text2.color).frame(width: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(SessionText.title(s)).textStyle(.rowTitle).foregroundStyle(Palette.text.color).lineLimit(1)
                    .shimmer(session.status == .working && stale == nil)
                if loose {
                    Text(FileText.home(s.cwd)).font(.system(size: 12, design: .monospaced)).foregroundStyle(Palette.text2.color).lineLimit(1)
                        .truncationMode(.head)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if session.status == .working || session.status == .needsYou {
                StatusTrailing(session.status)
            } else {
                Elapsed(updatedAt: s.updatedAt)
            }
        }
        .padding(.horizontal, Space.m)
        .frame(minHeight: loose ? RowHeight.double : RowHeight.single)
        .opacity(stale == nil ? 1 : 0.55)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}
