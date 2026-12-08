import DesignSystem
import Domain
import Foundation
import Stores
import SwiftUI
import Wire

/// What a bot has learned. The phone only reads it and takes back what the bot just saved; keeping, archiving and
/// editing facts happen on the Mac.
@MainActor
struct BotMemoryView: View {
    let host: HostModel
    let botId: String
    @State private var undos: MemoryUndos
    @State private var toast: Toast?
    @State private var failed = false
    @Environment(\.scenePhase) private var scenePhase

    init(host: HostModel, botId: String) {
        self.init(host: host, botId: botId, undos: MemoryUndos { entry in try await host.bots.undo(botId, entryId: entry) })
    }

    /// With `undos` and `toast` already in a state, as the gallery shows a row just removed.
    init(host: HostModel, botId: String, undos: MemoryUndos, toast: Toast? = nil) {
        self.host = host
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
                    LargeTitle("Memory").padding(.top, 6).padding(.bottom, Space.s)
                    Text("What \(name) has learned. Undo what it saved here; edit facts on your Mac.")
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
        if let memory = host.bots.memory[botId] {
            let sections = BotMemoryRows.sections(memory, removed: undos.ids, now: Int(Date().timeIntervalSince1970 * 1000))
            if sections.new.isEmpty && sections.kept.isEmpty {
                Text("Nothing saved yet.").textStyle(.footnote).foregroundStyle(Palette.text2.color).padding(.horizontal, Space.xs)
            }
            if !sections.new.isEmpty { section("New", count: sections.newCount, rows: sections.new) }
            if !sections.kept.isEmpty { section("Kept", count: sections.keptCount, rows: sections.kept).padding(.top, sections.new.isEmpty ? 0 : Space.xl) }
        } else if failed || offline {
            EmptyState(
                "Can’t load memory", figure: { Mascot(.stuck, size: 72) }, detail: "\(name) lives on your Mac. This comes back when the Mac does.",
                actionTitle: "Try again"
            ) { Task { await retry() } }
            .padding(.top, 72)
        } else {
            ProgressView().frame(maxWidth: .infinity).padding(.top, 72)
        }
    }

    private func load() async {
        do {
            try await host.bots.loadMemory(botId)
            failed = false
        } catch {
            failed = host.bots.memory[botId] == nil
        }
    }

    /// Online, the request failed on its own, so it is sent again; offline, the Mac is dialed and the task above asks once it answers.
    private func retry() async {
        if host.link == .online { await load() } else { await host.connection.reconnectNow() }
    }

    private var offline: Bool {
        switch host.link {
        case .retrying, .ended: true
        default: false
        }
    }

    private func section(_ title: String, count: Int, rows: [BotMemoryRows.Row]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            SectionHeader(title, count: "\(count)")
            GroupCard(rows, separatorInset: 52) { row in FactRow(row: row) { remove(row) } }
        }
    }

    private func remove(_ row: BotMemoryRows.Row) {
        Haptics.tap()
        undos.remove(row)
        toast = Toast(BotMemoryRows.removedNote(row.fact.text), lasts: .seconds(5), actionTitle: "Undo") { undos.restore(row.id) }
    }
}

@MainActor
private struct FactRow: View {
    let row: BotMemoryRows.Row
    let undo: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            RowIcon(Self.icon(row.fact.source.kind))
            VStack(alignment: .leading, spacing: 3) {
                Text(row.fact.text).font(.subheadline).strikethrough(row.removed).foregroundStyle(Palette.text.color)
                Text(row.removed ? "Removed just now" : row.meta).font(Typography.meta).foregroundStyle(Palette.text2.color)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if row.undo != nil && !row.removed {
                Button("Undo", action: undo).buttonStyle(.action(.secondary, size: .small))
            }
        }
        .padding(.horizontal, Space.m)
        .padding(.vertical, Space.m)
        .opacity(row.removed ? 0.55 : 1)
        .accessibilityElement(children: .combine)
    }

    static func icon(_ kind: String) -> Icon {
        switch kind {
        case "chat": .sessions
        case "run": .history
        case "ticket": .queue
        case "bot": .cpu
        default: .edit
        }
    }
}
