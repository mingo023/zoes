import DesignSystem
import Domain
import Foundation
import Stores
import SwiftUI
import Wire

/// Everything a bot did, newest first, by day. The phone reads it and takes back what the bot remembered; a run opens its
/// session, and tickets, handoffs, the filter and Run again stay on the Mac.
@MainActor
struct BotActivityView: View {
    let host: HostModel
    let mac: String
    let botId: String
    @State private var undos: MemoryUndos
    @State private var toast: Toast?
    @State private var failed = false
    @Environment(\.scenePhase) private var scenePhase

    init(host: HostModel, mac: String, botId: String) {
        self.init(host: host, mac: mac, botId: botId, undos: MemoryUndos { entry in try await host.bots.undo(botId, entryId: entry) })
    }

    /// With `undos` already in a state, as the gallery shows a row just removed.
    init(host: HostModel, mac: String, botId: String, undos: MemoryUndos, toast: Toast? = nil) {
        self.host = host
        self.mac = mac
        self.botId = botId
        _undos = State(initialValue: undos)
        _toast = State(initialValue: toast)
    }

    private var name: String { host.bots.bot(botId)?.name ?? "This bot" }

    var body: some View {
        VStack(spacing: 0) {
            TopBar(center: { Text(name).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.text.color).lineLimit(1) })
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    LargeTitle("Activity").padding(.top, 6).padding(.bottom, Space.s)
                    Text("Everything \(name) did: its runs, the tickets it filed, handoffs and memory changes. Undo what it remembered here.")
                        .textStyle(.footnote).foregroundStyle(Palette.text2.color).padding(.horizontal, Space.xs).padding(.bottom, Space.l)
                    content
                }
                .padding(.horizontal, Space.l)
                .padding(.bottom, Space.xl)
            }
        }
        .screenBackground()
        .hidesNavigationBar()
        .toast($toast)
        .task(id: host.link == .online) {
            guard host.link == .online else { return }
            await load()
        }
        .onChange(of: undos.failure) { _, text in
            if let text { toast = Toast(text) }
        }
        .onChange(of: scenePhase) { _, phase in
            if phase != .active { undos.flush(); toast = nil }
        }
        .onDisappear { undos.flush() }
    }

    @ViewBuilder
    private var content: some View {
        if let activity = host.bots.activity[botId] {
            let groups = BotActivityRows.groups(
                activity.entries, memory: host.bots.memory[botId], now: Int(Date().timeIntervalSince1970 * 1000))
            if groups.isEmpty {
                EmptyState(
                    "Nothing yet", figure: { BotFaceView(host.bots.bot(botId).map { BotFace(avatar: $0.avatar) } ?? BotFace(), size: 64) },
                    detail: "Its runs, the tickets it files, handoffs and memory changes show up here."
                )
                .padding(.top, 48)
            }
            ForEach(Array(groups.enumerated()), id: \.element.id) { index, group in
                SectionHeader(group.label).padding(.top, index == 0 ? 0 : Space.xl)
                GroupCard(group.rows, separatorInset: 52) { row in entry(row) }
            }
        } else if failed || offline {
            EmptyState(
                "Couldn’t load activity", figure: { Mascot(.stuck, size: 72) }, detail: "\(name) lives on your Mac. This comes back when the Mac does.",
                actionTitle: "Try again"
            ) { Task { await retry() } }
            .padding(.top, 72)
        } else {
            ProgressView().frame(maxWidth: .infinity).padding(.top, 72)
        }
    }

    @ViewBuilder
    private func entry(_ row: BotActivityRows.Row) -> some View {
        let removed = undos.ids.contains(row.id)
        if let agentId = row.agentId, host.sessions.sessions[agentId] != nil, !removed {
            PushRow(value: Route.chat(mac: mac, agentId: agentId)) { ActivityRow(row: row, removed: false) {} }
        } else {
            ActivityRow(row: row, removed: removed) { remove(row) }
        }
    }

    /// Memory is read too: only what it says the bot saved, and is still the latest change, offers Undo.
    private func load() async {
        async let memory: Void? = try? await host.bots.loadMemory(botId)
        do {
            try await host.bots.loadActivity(botId)
            failed = false
        } catch {
            failed = host.bots.activity[botId] == nil
        }
        _ = await memory
    }

    private func retry() async {
        if host.link == .online { await load() } else { await host.connection.reconnectNow() }
    }

    private var offline: Bool {
        switch host.link {
        case .retrying, .ended: true
        default: false
        }
    }

    private func remove(_ row: BotActivityRows.Row) {
        guard let undo = row.undo else { return }
        Haptics.tap()
        undos.remove(id: row.id, entryId: undo, text: row.fact)
        toast = Toast(BotMemoryRows.removedNote(row.fact), lasts: .seconds(5), actionTitle: "Undo") { undos.restore(row.id) }
    }
}

@MainActor
private struct ActivityRow: View {
    let row: BotActivityRows.Row
    let removed: Bool
    let undo: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            glyph.frame(width: 28, height: 28)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.title).font(.subheadline).strikethrough(removed).foregroundStyle(Palette.text.color).lineLimit(2)
                if removed {
                    Text("Removed just now").font(Typography.meta).foregroundStyle(Palette.text2.color)
                } else {
                    (Text(row.word).foregroundStyle(Self.color(row.tone).color) + Text(row.rest).foregroundStyle(Palette.text2.color))
                        .font(Typography.meta).lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if row.undo != nil && !removed {
                Button("Undo", action: undo).buttonStyle(.action(.secondary, size: .small))
            } else {
                Text(row.time).font(Typography.meta).foregroundStyle(Palette.text3.color)
            }
        }
        .padding(.horizontal, Space.m)
        .padding(.vertical, Space.m)
        .opacity(removed ? 0.55 : 1)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var glyph: some View {
        switch (row.entry.kind, row.tone) {
        case ("memory", _): Icon.history.image(size: 14).foregroundStyle(Palette.text2.color)
        case ("handoff", _): Icon.bot.image(size: 14).foregroundStyle(Palette.text2.color)
        case (_, .working): StatusGlyph(.working)
        case (_, .needs): StatusGlyph(.needsYou)
        case (_, .failed): StatusGlyph(.failed)
        case (_, .done): StatusGlyph(.done)
        case (_, .merged): Icon.merged.image(size: 14).foregroundStyle(Palette.accent.color)
        case (_, .review): Icon.prOpen.image(size: 14).foregroundStyle(Palette.text2.color)
        case (_, .quiet): StatusGlyph(.idle)
        }
    }

    static func color(_ tone: BotActivityRows.Tone) -> Token {
        switch tone {
        case .working: Palette.working
        case .needs: Palette.waiting
        case .failed: Palette.failed
        case .done: Palette.success
        case .merged: Palette.accent
        case .review, .quiet: Palette.text2
        }
    }
}
