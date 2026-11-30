import DesignSystem
import SwiftUI

/// What a swipe on a card row reveals: a coloured band with its label on the side it came from.
struct SwipeButton {
    let title: String
    let icon: Icon
    let tint: Color
    /// How far the row slides to show it.
    let width: CGFloat
    let action: @MainActor () -> Void

    static func pin(_ pinned: Bool, action: @escaping @MainActor () -> Void) -> SwipeButton {
        SwipeButton(title: pinned ? "Unpin" : "Pin", icon: .pin, tint: Color(red: 0x5E / 255, green: 0x5E / 255, blue: 0x59 / 255), width: 116, action: action)
    }

    static func close(action: @escaping @MainActor () -> Void) -> SwipeButton {
        SwipeButton(title: "Close", icon: .close, tint: Palette.redBar.color, width: 104, action: action)
    }
}

/// A card row's swipes, drawn here because `swipeActions` needs a `List` and the cards aren't one. A horizontal drag
/// slides the row to show `leading` or `trailing`; a press on the band runs it, a press on the row puts it back. A
/// vertical drag is left to the scroll view. `open` starts it slid, for the gallery.
@MainActor
struct Swipe: ViewModifier {
    let leading: SwipeButton?
    let trailing: SwipeButton?
    var open: HorizontalEdge?
    @State private var settled: CGFloat?
    @State private var drag: CGFloat = 0
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        let rest = settled ?? open.map { $0 == .leading ? leading?.width ?? 0 : -(trailing?.width ?? 0) } ?? 0
        let shown = clamp(rest + drag)
        content
            // Opaque only while slid: at rest it would cover the card's hairline edge.
            .background(shown == 0 ? Color.clear : Palette.surface.color)
            .overlay {
                if shown != 0 { Color.clear.contentShape(Rectangle()).onTapGesture { settle(0) } }
            }
            .offset(x: shown)
            .background { band(shown) }
            .clipped()
            .simultaneousGesture(
                DragGesture(minimumDistance: 16)
                    .onChanged { value in
                        guard abs(value.translation.width) > abs(value.translation.height) else { return }
                        drag = value.translation.width
                    }
                    .onEnded { value in
                        let end = clamp(rest + (abs(value.translation.width) > abs(value.translation.height) ? value.translation.width : 0))
                        drag = 0
                        if end > (leading?.width ?? 0) / 2 {
                            settle(leading?.width ?? 0)
                        } else if -end > (trailing?.width ?? 0) / 2 {
                            settle(-(trailing?.width ?? 0))
                        } else {
                            settle(0)
                        }
                    }
            )
            .accessibilityActions {
                if let leading { Button(leading.title) { leading.action() } }
                if let trailing { Button(trailing.title) { trailing.action() } }
            }
    }

    @ViewBuilder
    private func band(_ shown: CGFloat) -> some View {
        if shown > 0, let leading {
            button(leading, alignment: .leading)
        } else if shown < 0, let trailing {
            button(trailing, alignment: .trailing)
        }
    }

    private func button(_ swipe: SwipeButton, alignment: Alignment) -> some View {
        Button {
            settle(0)
            swipe.action()
        } label: {
            HStack(spacing: 6) {
                if alignment == .leading { swipe.icon.image(size: 14).font(.system(size: 13, weight: .semibold)) }
                Text(swipe.title)
                if alignment == .trailing { swipe.icon.image(size: 14).font(.system(size: 13, weight: .semibold)) }
            }
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(.white)
            .padding(.horizontal, 18)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: alignment)
            .background(swipe.tint)
        }
        .buttonStyle(.plain)
        .accessibilityHidden(true)
    }

    private func clamp(_ x: CGFloat) -> CGFloat {
        min(max(x, -(trailing?.width ?? 0)), leading?.width ?? 0)
    }

    private func settle(_ x: CGFloat) {
        withAnimation(reduceMotion ? nil : .snappy(duration: 0.25)) { settled = x }
    }
}

extension View {
    func swipe(leading: SwipeButton? = nil, trailing: SwipeButton? = nil, open: HorizontalEdge? = nil) -> some View {
        modifier(Swipe(leading: leading, trailing: trailing, open: open))
    }
}
