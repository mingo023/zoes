import DesignSystem
import Domain
import Foundation
import Stores
import SwiftUI
import Wire

/// What makes a bot start a run. The phone shows each wake and its last and next run; adding, editing and switching
/// them happen on the Mac.
@MainActor
struct BotWakesView: View {
    let host: HostModel
    let botId: String

    private var bot: BotInfo? { host.bots.bot(botId) }
    private var name: String { bot?.name ?? "This bot" }

    var body: some View {
        VStack(spacing: 0) {
            TopBar(center: { Text(name).font(.system(size: 17, weight: .semibold)).foregroundStyle(Palette.text.color).lineLimit(1) })
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    LargeTitle("Wakes").padding(.top, 6).padding(.bottom, Space.s)
                    Text("What makes \(name) start a run: a schedule, a webhook, or a ticket it filed changing. Add and edit wakes on your Mac.")
                        .textStyle(.footnote).foregroundStyle(Palette.text2.color).padding(.horizontal, Space.xs).padding(.bottom, Space.l)
                    content
                }
                .padding(.horizontal, Space.l)
                .padding(.bottom, Space.xl)
            }
        }
        .screenBackground()
        .hidesNavigationBar()
    }

    @ViewBuilder
    private var content: some View {
        if let bot, let automations = host.workspace.automations {
            TimelineView(.everyMinute) { context in
                GroupCard(BotWakeRows.rows(bot, automations, now: Int(context.date.timeIntervalSince1970 * 1000)), separatorInset: 52) { row in
                    WakeRow(row: row)
                }
            }
        } else {
            switch host.link {
            case .retrying, .ended:
                EmptyState("Can’t load wakes", figure: { Mascot(.stuck, size: 72) }, detail: "\(name) lives on your Mac. This comes back when the Mac does.",
                           actionTitle: "Try again") { Task { await host.connection.reconnectNow() } }
                    .padding(.top, 72)
            default:
                ProgressView().frame(maxWidth: .infinity).padding(.top, 72)
            }
        }
    }
}

@MainActor
private struct WakeRow: View {
    let row: BotWakeRows.Row

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            RowIcon(icon)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.title).font(.subheadline).foregroundStyle(Palette.text.color)
                Text(row.meta).font(Typography.meta).foregroundStyle(Palette.text2.color)
                if let status = row.status { Text(status).font(Typography.meta).foregroundStyle(Palette.text3.color) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if !row.on { Text("Off").font(Typography.meta).foregroundStyle(Palette.text3.color) }
        }
        .padding(.horizontal, Space.m)
        .padding(.vertical, Space.m)
        .opacity(row.on ? 1 : 0.7)
        .accessibilityElement(children: .combine)
    }

    private var icon: Icon {
        switch row.kind {
        case .schedule: .automation
        case .webhook: .remote
        case .ticket: .queue
        }
    }
}
