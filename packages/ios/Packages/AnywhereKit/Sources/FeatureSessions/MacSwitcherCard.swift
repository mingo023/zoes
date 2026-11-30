import DesignSystem
import SwiftUI

/// The Mac switcher under Home's title (2.4) as a card: the shell's menu rows (each Mac over what waits on it and its
/// link, pairing another, Terminals), drawn as the design's menu rows rather than a system menu.
@MainActor
public struct MacSwitcherCard<Content: View>: View {
    @ViewBuilder let content: Content

    public init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.card, style: .continuous)
        VStack(alignment: .leading, spacing: 0) { content }
            .labelStyle(MacRowLabel())
            .buttonStyle(MacRowButton())
            .frame(width: 290)
            .background(Palette.menu.color, in: shape)
            .clipShape(shape)
            .overlay(shape.strokeBorder(Palette.line.color, lineWidth: Border.width))
            .floatingShadow()
    }
}

private struct MacRowLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Space.m) {
            configuration.icon.font(.system(size: 16)).foregroundStyle(Palette.text2.color).frame(width: 22)
            VStack(alignment: .leading, spacing: 3) { configuration.title }
                .font(Typography.body)
                .foregroundStyle(Palette.text.color)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

private struct MacRowButton: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(.horizontal, 14)
            .padding(.vertical, Space.s)
            .frame(maxWidth: .infinity, minHeight: RowHeight.single, alignment: .leading)
            .background(configuration.isPressed ? Palette.press.color : .clear)
            .overlay(alignment: .bottom) { Palette.line.color.frame(height: Border.width) }
            .contentShape(Rectangle())
    }
}
