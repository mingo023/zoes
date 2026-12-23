import SwiftUI

extension View {
    /// Liquid Glass where the OS has it (iOS 26), a material otherwise, and a solid surface with Reduce Transparency on.
    /// Interactive glass flexes and lights under a touch.
    public func glass<S: Shape>(in shape: S, interactive: Bool = false) -> some View {
        modifier(Glass(shape: shape, interactive: interactive))
    }

    /// A solid card floating over content, as toasts, banners and bottom bars sit: a hairline edge and a soft shadow.
    public func raised<S: InsettableShape>(in shape: S, fill: Token = Palette.popover) -> some View {
        background(fill.color, in: shape)
            .overlay(shape.strokeBorder(Palette.line.color, lineWidth: Border.width))
            .floatingShadow()
    }

    /// A solid band behind the navigation bar, so content scrolling under it never meets the bar's words; it fades out over
    /// `fade` points below the bar.
    public func solidBar(_ color: Color, fade: CGFloat = 0) -> some View {
        overlay(alignment: .top) {
            VStack(spacing: 0) {
                Color.clear.frame(height: 0).background(color, ignoresSafeAreaEdges: .top)
                LinearGradient(colors: [color, color.opacity(0)], startPoint: .top, endPoint: .bottom).frame(height: fade)
            }
            .allowsHitTesting(false)
        }
    }
}

private struct Glass<S: Shape>: ViewModifier {
    let shape: S
    let interactive: Bool
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    func body(content: Content) -> some View {
        if reduceTransparency {
            content.background(Palette.surface.color, in: shape)
        } else {
            #if os(iOS) && compiler(>=6.2)
                if #available(iOS 26, *) {
                    content.glassEffect(.regular.interactive(interactive), in: shape)
                } else {
                    content.background(.regularMaterial, in: shape)
                }
            #else
                content.background(.regularMaterial, in: shape)
            #endif
        }
    }
}
