import DesignSystem
import Domain
import Foundation
import MarkdownView
import Stores
import SwiftUI
import Wire

/// A bot's standing instructions, as SOUL.md reads, and how its tickets are filed. The phone only reads them: editing
/// the soul, its code work and its skills happen on the Mac.
@MainActor
struct BotSoulView: View {
    let host: HostModel
    let botId: String
    @State private var soul: String?
    @State private var failed = false

    init(host: HostModel, botId: String, soul: String? = nil) {
        self.host = host
        self.botId = botId
        _soul = State(initialValue: soul)
    }

    private var bot: BotInfo? { host.bots.bot(botId) }
    private var name: String { bot?.name ?? "This bot" }

    var body: some View {
        VStack(spacing: 0) {
            TopBar(center: { Text(name).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.text.color).lineLimit(1) })
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    LargeTitle("Soul").padding(.top, 6).padding(.bottom, Space.s)
                    Text("\(name)’s standing instructions, read from SOUL.md. Edit them, and its skills, on your Mac; changes apply from the next run.")
                        .textStyle(.footnote).foregroundStyle(Palette.text2.color).padding(.horizontal, Space.xs).padding(.bottom, Space.l)
                    content
                }
                .padding(.horizontal, Space.l)
                .padding(.bottom, Space.xl)
            }
        }
        .screenBackground()
        .hidesNavigationBar()
        .task(id: host.link == .online) {
            guard host.link == .online, soul == nil else { return }
            await load()
        }
    }

    @ViewBuilder
    private var content: some View {
        if let soul {
            if soul.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Text("Nothing written yet.").textStyle(.footnote).foregroundStyle(Palette.text2.color).padding(.horizontal, Space.xs)
            } else {
                MarkdownView(soul, style: .compact)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(Space.m)
                    .cardBackground()
            }
            if let bot, let work = BotCodeWork.rows(bot) {
                SectionHeader("Code work").padding(.top, Space.xl)
                GroupCard(work, id: \.0, separatorInset: Space.m) { label, value in
                    HStack {
                        Text(label).font(.subheadline).foregroundStyle(Palette.text.color)
                        Spacer(minLength: Space.m)
                        Text(value).font(.subheadline).foregroundStyle(Palette.text2.color).lineLimit(1)
                    }
                    .padding(.horizontal, Space.m).padding(.vertical, Space.m)
                    .accessibilityElement(children: .combine)
                }
            }
        } else if failed || offline {
            EmptyState(
                "Can’t load the soul", figure: { Mascot(.stuck, size: 72) }, detail: "\(name) lives on your Mac. This comes back when the Mac does.",
                actionTitle: "Try again"
            ) { Task { await retry() } }
            .padding(.top, 72)
        } else {
            ProgressView().frame(maxWidth: .infinity).padding(.top, 72)
        }
    }

    private func load() async {
        do {
            soul = try await host.bots.readFile(botId, path: "SOUL.md")
            failed = false
        } catch {
            failed = true
        }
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
}
