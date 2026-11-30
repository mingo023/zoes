import ChatModel
import DesignSystem
import Stores
import SwiftUI
import Wire

/// A screen's top bar as the design draws it: Back, the title between, and the screen's own buttons at the trailing end.
@MainActor
struct ScreenBar<Middle: View, Trailing: View>: View {
    let back: () -> Void
    @ViewBuilder let middle: Middle
    @ViewBuilder let trailing: Trailing

    var body: some View {
        HStack(spacing: Space.s) {
            CircleButton(.chevronLeft, label: "Back", action: back)
            middle.frame(maxWidth: .infinity)
            trailing
        }
        .padding(.horizontal, Space.l)
        .frame(height: 52)
    }
}

/// The chat's bar: its title over the branch and how much it changed, the context ring and the ⋯ menu.
@MainActor
struct ChatHeader: View {
    let title: String
    /// The agent's status, shown until the tree's branch is read.
    let subtitle: String
    let branch: String?
    let git: TreeChanges?
    let context: (used: Int, window: Int)?
    let hasMore: Bool
    @Binding var overlay: ChatOverlay?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ScreenBar(back: { dismiss() }) {
            VStack(spacing: 2) {
                Text(title).font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.text.color).frame(maxWidth: 220)
                HeaderDetail(subtitle: subtitle, branch: branch, git: git).frame(maxWidth: 200)
            }
            .lineLimit(1)
            .accessibilityElement(children: .combine)
        } trailing: {
            HStack(spacing: Space.s) {
                if let context {
                    ContextRingButton(used: context.used, window: context.window, open: overlay == .context) { toggle(.context) }
                }
                if hasMore { CircleButton(.more, label: "More") { toggle(.more) } }
            }
        }
    }

    private func toggle(_ o: ChatOverlay) {
        Haptics.tap()
        overlay = overlay == o ? nil : o
    }
}

/// The bar's second line on its own, so a status read redraws only it: the branch in mono, then +N −N.
@MainActor
private struct HeaderDetail: View {
    let subtitle: String
    let branch: String?
    let git: TreeChanges?

    var body: some View {
        if let head = git?.head {
            line(ChatTitle.branch(head.branch, detached: head.detached), head.totals)
        } else if let branch, !branch.isEmpty {
            line(branch, nil)
        } else {
            Text(subtitle).font(.system(size: 12)).foregroundStyle(Palette.text2.color)
        }
    }

    private func line(_ branch: String, _ totals: GitTotals?) -> some View {
        HStack(spacing: 5) {
            Text(branch).font(.system(size: 11, design: .monospaced)).foregroundStyle(Palette.text2.color).truncationMode(.middle)
            if let totals, totals.files > 0 {
                Circle().fill(Palette.text3.color).frame(width: 2.5, height: 2.5)
                if totals.added + totals.removed > 0 {
                    DiffStat(added: totals.added, removed: totals.removed).fixedSize()
                } else {
                    Text(ChatTitle.change(files: totals.files, added: 0, removed: 0) ?? "").font(.system(size: 12)).foregroundStyle(Palette.text2.color)
                        .fixedSize()
                }
            }
        }
    }
}

/// How full the context window is, as the bar's 20 pt ring in a circle button; amber from 75%, red from 90%.
@MainActor
struct ContextRingButton: View {
    let used: Int
    let window: Int
    let open: Bool
    let tap: () -> Void

    var body: some View {
        let percent = ContextMeter.percent(used, window)
        Button(action: tap) {
            ContextRing(percent: percent, tint: ContextRing.tint(used, window), size: 20)
                .frame(width: 36, height: 36)
                .background(Palette.surface.color, in: Circle())
                .overlay(Circle().strokeBorder((open ? Palette.text : Palette.line).color, lineWidth: open ? 1.5 : Border.width))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Context \(percent)% used")
    }
}

/// The ring itself: a track and an arc for the share used.
@MainActor
struct ContextRing: View {
    let percent: Int
    let tint: Token
    let size: CGFloat

    var body: some View {
        let width = size * 2.5 / 20
        ZStack {
            Circle().stroke(Palette.line2.color, lineWidth: width)
            Circle().trim(from: 0, to: Double(percent) / 100).rotation(.degrees(-90))
                .stroke(tint.color, style: StrokeStyle(lineWidth: width, lineCap: .round))
        }
        .frame(width: size * 15 / 20, height: size * 15 / 20)
        .frame(width: size, height: size)
    }

    static func tint(_ used: Int, _ window: Int) -> Token {
        switch ContextMeter.level(used, window) {
        case .low: Palette.text
        case .warn: Palette.amberDot
        case .danger: Palette.red
        }
    }
}

/// 6.16: the ring at size with how much of the window is used.
@MainActor
struct ContextCard: View {
    let used: Int
    let window: Int

    var body: some View {
        let percent = ContextMeter.percent(used, window)
        HStack(spacing: 14) {
            ContextRing(percent: percent, tint: ContextRing.tint(used, window), size: 36)
            VStack(alignment: .leading, spacing: 2) {
                Text("Context window").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.text.color)
                Text("\(percent)% used").font(.system(size: 12)).foregroundStyle(Palette.text2.color)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Space.l)
        .padding(.vertical, 14)
        .frame(width: 220)
        .background(Palette.popover.color, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Palette.line.color, lineWidth: Border.width))
        .floatingShadow()
        .accessibilityElement(children: .combine)
        .accessibilityValue(ContextMeter.lines(used, window).0)
    }
}
