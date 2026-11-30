import SwiftUI

/// A strip under a screen's title about the link to the Mac (1.6, 1.7): a 40pt bordered card with the working grid
/// ("Reconnecting to MacBook Pro…") or an icon ("Can't reach MacBook Pro"), and at most one small action (Retry).
@MainActor
public struct Banner: View {
    public enum Leading: Hashable, Sendable {
        case working
        case icon(Icon)
    }

    let text: String
    let leading: Leading
    let actionTitle: String?
    let action: (() -> Void)?

    public init(_ text: String, leading: Leading, actionTitle: String? = nil, action: (() -> Void)? = nil) {
        self.text = text
        self.leading = leading
        self.actionTitle = actionTitle
        self.action = action
    }

    public var body: some View {
        HStack(spacing: Space.s) {
            switch leading {
            case .working: GradientSpinner(size: 9)
            case .icon(let icon): icon.image(size: 16).font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.text2.color)
            }
            Text(text).font(.system(size: 13, weight: .medium)).foregroundStyle(Palette.text.color).lineLimit(1)
            Spacer(minLength: 0)
            if let actionTitle, let action {
                Button(actionTitle, action: action)
                    .buttonStyle(BannerActionStyle())
            }
        }
        .padding(.leading, Space.m)
        .padding(.trailing, 6)
        .frame(minHeight: 40)
        .cardBackground()
        .accessibilityElement(children: .combine)
    }

    /// Reconnecting to `mac`.
    public static func reconnecting(_ mac: String) -> Banner {
        Banner("Reconnecting to \(mac)…", leading: .working)
    }

    /// `mac` can't be reached, with Retry.
    public static func unreachable(_ mac: String, retry: @escaping () -> Void) -> Banner {
        Banner("Can’t reach \(mac)", leading: .icon(.offline), actionTitle: "Retry", action: retry)
    }
}

/// The banner's small bordered capsule, 28pt.
private struct BannerActionStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(Palette.text.color)
            .padding(.horizontal, Space.m)
            .frame(height: 28)
            .background(Palette.surface.color, in: Capsule(style: .circular))
            .overlay(Capsule(style: .circular).strokeBorder(Palette.line.color, lineWidth: Border.width))
            .opacity(configuration.isPressed ? 0.7 : 1)
            .padding(.vertical, 8)
            .contentShape(Rectangle())
            .padding(.vertical, -8)
    }
}
