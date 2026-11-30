import SwiftUI

/// The top bar's round icon button: 36pt on `surface` with a hairline, a 44pt hit area, an optional accent badge dot.
/// `ghost` drops the fill, over a dithered header.
@MainActor
public struct CircleButton: View {
    let icon: Icon
    let label: String
    let badge: Bool
    let ghost: Bool
    let action: () -> Void

    public init(_ icon: Icon, label: String, badge: Bool = false, ghost: Bool = false, action: @escaping () -> Void) {
        self.icon = icon
        self.label = label
        self.badge = badge
        self.ghost = ghost
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            icon.image(size: 18)
                .font(.system(size: icon == .more ? 15 : 16, weight: .medium))
                .foregroundStyle(Palette.text.color)
                .frame(width: 36, height: 36)
                .background(ghost ? Color.clear : Palette.surface.color, in: Circle())
                .overlay(Circle().strokeBorder(Palette.line.color, lineWidth: Border.width))
                .overlay(alignment: .topTrailing) {
                    if badge {
                        Circle().fill(Palette.accent.color).frame(width: 9, height: 9)
                            .overlay(Circle().strokeBorder(Palette.bg.color, lineWidth: 2).padding(-2))
                            .offset(x: 1, y: -1)
                    }
                }
                // A 44pt hit area around the 36pt circle without taking the room in the bar's layout.
                .padding(4)
                .contentShape(Circle())
                .padding(-4)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}
