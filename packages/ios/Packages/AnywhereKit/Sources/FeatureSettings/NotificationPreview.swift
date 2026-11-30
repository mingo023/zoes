import DesignSystem
import PushSupport
import SwiftUI

/// How the system draws one of Zoes's notifications (16.4 to 16.6): the banner on the Lock Screen, and the card and
/// action list a long press opens. The app doesn't draw these; the previews show what its categories and alerts become.
@MainActor
struct NotificationCard<Content: View>: View {
    let title: String
    let detail: String?
    let time: String
    let expanded: Bool
    @ViewBuilder let content: Content

    private static var ink: Color { Token.fixed(0x1A1A18FF).color }
    private static var quiet: Color { Token.fixed(0x6E6E68FF).color }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: expanded ? .center : .top, spacing: 10) {
                NotificationIcon()
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(title).font(.system(size: 15, weight: .semibold)).lineLimit(1)
                        Spacer(minLength: 0)
                        if !expanded { Text(time).font(.system(size: 13)).foregroundStyle(Self.quiet) }
                    }
                    if expanded {
                        Text([detail, time].compactMap(\.self).joined(separator: " · ")).font(.system(size: 13)).foregroundStyle(Self.quiet).lineLimit(1)
                    } else {
                        content.font(.system(size: 14.5)).lineSpacing(2)
                    }
                }
            }
            if expanded { content.font(.system(size: 14.5)) }
        }
        .foregroundStyle(Self.ink)
        .padding(.horizontal, 14)
        .padding(.vertical, expanded ? 14 : 12)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .background(Token.fixed(0xF5F5F2D1).color, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .environment(\.colorScheme, .light)
    }
}

/// Zoes's app icon as a notification wears it: the mascot over a dithered field.
@MainActor
struct NotificationIcon: View {
    private static let field = Dither(.field, palette: [0x1B1730FF, 0x2C2650FF, 0x4A3E92FF, 0xE59A6BFF], cell: 2, fade: 2...3)

    var body: some View {
        ZStack {
            DitherBackground(Self.field)
            Mascot(.waiting, size: 31)
        }
        .frame(width: 38, height: 38)
        .clipShape(RoundedRectangle(cornerRadius: 9.12, style: .continuous))
        .padding(.top, 2)
    }
}

/// The actions under a long-pressed notification, as the app registers them for its category.
@MainActor
struct NotificationActions: View {
    let category: String

    var body: some View {
        let actions = NotificationCategory.actions.first { $0.id == category }?.actions ?? []
        VStack(spacing: 0) {
            ForEach(Array(actions.enumerated()), id: \.offset) { index, action in
                Text(action.title)
                    .font(.system(size: 16))
                    .foregroundStyle(action.style == .destructive ? Token.fixed(0xC33A32FF).color : Token.fixed(0x1A1A18FF).color)
                    .padding(.horizontal, Space.l)
                    .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
                    .overlay(alignment: .top) { if index > 0 { Color.black.opacity(0.08).frame(height: Border.width) } }
            }
        }
        .background(Token.fixed(0xF5F5F2DB).color, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
    }
}

/// The Lock Screen behind a notification: the dithered wallpaper, and the clock unless a long press has blurred it.
@MainActor
struct NotificationBackdrop<Content: View>: View {
    let blurred: Bool
    let top: CGFloat
    @ViewBuilder let content: Content

    var body: some View {
        ZStack(alignment: .top) {
            Color(red: 0.07, green: 0.06, blue: 0.12)
            DitherBackground(.lockScreen).blur(radius: blurred ? 14 : 0)
            if blurred {
                Color(red: 0.04, green: 0.03, blue: 0.08).opacity(0.5)
            } else {
                VStack(spacing: 2) {
                    Text("Monday 30 November").font(.system(size: 15, weight: .semibold)).opacity(0.85)
                    Text("9:41").font(.system(size: 92, weight: .bold)).tracking(-1.8)
                }
                .foregroundStyle(Token.fixed(0xF4F2FFFF).color)
                .padding(.top, 70)
            }
            VStack(spacing: 8) { content }.padding(.horizontal, 10).padding(.top, top)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .clipped()
        .ignoresSafeArea()
        .environment(\.colorScheme, .dark)
    }
}
