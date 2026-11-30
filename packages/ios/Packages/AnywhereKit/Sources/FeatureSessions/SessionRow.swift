import DesignSystem
import Domain
import Foundation
import Stores
import SwiftUI

/// A session's card row: its agent's tile, ringed while it works, its title over `meta`, and at the end "Needs you", its
/// status glyph while it works or wants a look, else how long ago it moved. It reads only its own session, so an agent's
/// activity redraws only its row. `nested` is the smaller row under a worktree in a project's card.
@MainActor
struct SessionRow: View {
    let session: SessionModel
    var meta: [MetaLine.Part] = []
    /// It's in Up next, so a finished or failed one shows its glyph rather than a time.
    var look = false
    var nested = false
    @Environment(\.staleSince) private var stale

    var body: some View {
        let s = session.summary
        let status = session.status
        HStack(spacing: nested ? 10 : Space.m) {
            AgentTile(s.provider, running: status == .working && stale == nil)
            VStack(alignment: .leading, spacing: 2) {
                Text(SessionText.title(s))
                    .font(.system(size: nested ? 14 : 15, weight: .medium))
                    .foregroundStyle(Palette.text.color)
                    .lineLimit(1)
                    .shimmer(status == .working && stale == nil)
                if !meta.isEmpty { MetaLine(meta) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            trailing(status, updatedAt: s.updatedAt)
        }
        .padding(.leading, nested ? 38 : Space.m)
        .padding(.trailing, Space.m)
        .frame(minHeight: nested ? 48 : meta.isEmpty ? RowHeight.single : RowHeight.double)
        .opacity(stale == nil ? 1 : 0.55)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func trailing(_ status: Status, updatedAt: Int) -> some View {
        if status == .needsYou || status == .working || (look && status != .idle) {
            StatusTrailing(status)
        } else {
            Elapsed(updatedAt: updatedAt)
        }
    }
}

/// How long ago a session moved, by the minute.
@MainActor
struct Elapsed: View {
    let updatedAt: Int

    var body: some View {
        TimelineView(.everyMinute) { context in
            Text(TimeText.ago(ms: updatedAt, now: Self.ms(context.date)))
        }
        .font(Typography.meta.monospacedDigit())
        .foregroundStyle(Palette.text2.color)
    }

    static func ms(_ date: Date) -> Int { Int(date.timeIntervalSince1970 * 1000) }
}
