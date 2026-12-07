import DesignSystem
import Domain
import Foundation
import Stores
import SwiftUI
import Wire

/// The bots of this Mac and of every other paired Mac, each with its face and one status line. The phone chats with
/// them, answers them and undoes what they remembered; making and editing bots stays on the Mac.
@MainActor
struct BotsView: View {
    let host: HostModel
    let mac: String
    var open: ((Route) -> Void)?
    @Environment(\.pairedHosts) private var pairedHosts
    @State private var toast: Toast?
    @State private var explaining = false
    /// The bot whose home chat was asked for; its chat opens once pocketd lists it.
    @State private var opening: String?

    var body: some View {
        VStack(spacing: 0) {
            TopBar(center: { EmptyView() }, trailing: {
                CircleButton(.plus, label: "New bot on your Mac") { explaining = true }
            })
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    LargeTitle("Bots").padding(.top, 6).padding(.bottom, Space.l)
                    content
                }
                .padding(.horizontal, Space.l)
                .padding(.bottom, Space.xl)
            }
        }
        .screenBackground()
        .hidesNavigationBar()
        .toast($toast)
        .onChange(of: openedHome) { _, route in
            guard let route else { return }
            opening = nil
            open?(route)
        }
        .alert("New bot on your Mac", isPresented: $explaining) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Bots are made on your Mac. Open Bots in Zoes there and choose New bot. They show up here once they exist.")
        }
    }

    @ViewBuilder
    private var content: some View {
        if !host.bots.listed && !others.contains(where: \.bots.listed) {
            switch host.link {
            case .retrying, .ended: unreachable
            default: BotsSkeleton()
            }
        } else {
            TimelineView(.everyMinute) { context in
                let built = build(now: Int(context.date.timeIntervalSince1970 * 1000))
                if !host.bots.listed {
                    Text("Can’t reach \(host.name) yet. Bots on your other computers are below.")
                        .textStyle(.footnote).foregroundStyle(Palette.text2.color)
                        .padding(.horizontal, Space.xs).padding(.bottom, Space.m)
                }
                if built.isEmpty { empty } else { sections(built) }
            }
        }
    }

    private var others: [HostModel] { pairedHosts.filter { $0 !== host } }

    private func build(now: Int) -> BotListing.Built {
        let here = host.bots.listed ? host.botSource() : BotListing.Source(mac: mac, host: host.name, bots: [])
        return BotListing.build(here: here, others: others.filter { $0.bots.listed }.map { $0.botSource() }, now: now)
    }

    private var openedHome: Route? {
        guard let opening else { return nil }
        let built = build(now: 0)
        guard let row = (built.here + built.others).first(where: { $0.botId == opening }), let agentId = row.homeAgentId else { return nil }
        return Route.chat(mac: row.mac, agentId: agentId)
    }

    @ViewBuilder
    private func sections(_ built: BotListing.Built) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if !built.here.isEmpty {
                SectionHeader(host.name, count: "\(built.here.count)")
                list(built.here, here: true)
            }
            if !built.others.isEmpty {
                SectionHeader("On other computers", count: "\(built.others.count)").padding(.top, built.here.isEmpty ? 0 : Space.xl)
                list(built.others, here: false)
            }
            Text("Make and edit bots on your Mac. Here you can chat with them, answer them and undo what they remembered.")
                .textStyle(.footnote).foregroundStyle(Palette.text2.color)
                .padding(.horizontal, Space.xs).padding(.top, Space.m)
        }
    }

    private func list(_ rows: [BotListing.Row], here: Bool) -> some View {
        GroupCard(rows, separatorInset: 60) { row in
            if let agentId = row.homeAgentId {
                PushRow(value: Route.chat(mac: row.mac, agentId: agentId)) { BotRow(row: row, here: here) }
            } else {
                Button { start(row) } label: { BotRow(row: row, here: here) }.buttonStyle(.plain)
            }
        }
    }

    /// A bot's home chat is made when it is first opened, on its Mac; the row opens it once that session is listed.
    private func start(_ row: BotListing.Row) {
        guard let owner = ([host] + others).first(where: { ($0.hello?.serverId ?? $0.id) == row.mac }) else { return }
        Haptics.tap()
        opening = row.botId
        toast = Toast("Starting \(row.name)'s chat on \(row.host)…")
        Task {
            do { try await owner.bots.open(row.botId) } catch {
                opening = nil
                guard let text = ErrorText.describe(error, mac: owner.name) else { return }
                Haptics.warning()
                toast = Toast("Couldn't open \(row.name) · \(text)")
            }
        }
    }

    private var empty: some View {
        EmptyState(
            "No bots yet", figure: { BotFaceView(BotFace(), size: 64) },
            detail: "Bots you make on your Mac show up here, so you can chat with them and answer them."
        )
        .padding(.top, 96).padding(.horizontal, 24)
    }

    private var unreachable: some View {
        EmptyState(
            "Can’t reach \(host.name)", figure: { Mascot(.stuck, size: 72) },
            detail: "Bots live on your Mac. They keep running; this list comes back when the Mac does.", actionTitle: "Try again"
        ) { Task { await host.connection.reconnectNow() } }
        .padding(.top, 96).padding(.horizontal, 24)
    }
}

@MainActor
struct BotRow: View {
    let row: BotListing.Row
    let here: Bool

    var body: some View {
        HStack(spacing: Space.m) {
            BotFaceView(row.face, size: 36, light: row.line.light, dim: row.line.tone == .paused)
            VStack(alignment: .leading, spacing: 2) {
                Text(row.name).font(row.unseen ? Typography.rowTitle.weight(.semibold) : Typography.rowTitle)
                    .foregroundStyle(Palette.text.color).lineLimit(1)
                line.font(Typography.meta).foregroundStyle(Palette.text2.color).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, Space.m)
        .frame(minHeight: 64)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    private var line: Text {
        Text(BotListing.lead(row, here: here)) + Text(row.line.word).foregroundStyle(Self.tone(row.line.tone).color) + Text(row.line.rest)
    }

    static func tone(_ tone: BotStatus.Tone) -> Token {
        switch tone {
        case .waiting: Palette.waiting
        case .working: Palette.working
        case .failed: Palette.failed
        case .quiet: Palette.text2
        case .paused: Palette.text3
        }
    }
}

/// Rows hold their height while the list is on its way.
@MainActor
private struct BotsSkeleton: View {
    var body: some View {
        VStack(spacing: 0) {
            ForEach([(0.4, 0.6), (0.34, 0.52), (0.46, 0.64)], id: \.0) { name, line in
                HStack(spacing: Space.m) {
                    RoundedRectangle(cornerRadius: 15, style: .continuous).fill(Palette.fill.color).frame(width: 36, height: 30)
                    VStack(alignment: .leading, spacing: 8) {
                        bar(name, height: 11)
                        bar(line, height: 9)
                    }
                }
                .padding(.horizontal, Space.m)
                .frame(minHeight: 64)
            }
        }
        .cardBackground()
        .accessibilityElement()
        .accessibilityLabel("Loading bots")
    }

    private func bar(_ fraction: CGFloat, height: CGFloat) -> some View {
        Color.clear.frame(height: height).overlay(alignment: .leading) {
            GeometryReader { box in
                RoundedRectangle(cornerRadius: 4, style: .continuous).fill(Palette.fill.color).frame(width: box.size.width * fraction)
            }
        }
    }
}
