import DesignSystem
import SwiftUI

/// A pushed screen's top bar: 52pt, a round back button, a centred title and round buttons at the end. The system bar
/// is hidden under it.
@MainActor
struct FileBar<Title: View, Trailing: View>: View {
    @ViewBuilder let title: Title
    @ViewBuilder let trailing: Trailing
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        HStack(spacing: Space.s) {
            CircleButton(.chevronLeft, label: "Back") { dismiss() }
            title.frame(maxWidth: .infinity)
            HStack(spacing: Space.s) { trailing }
        }
        .padding(.horizontal, Space.l)
        .frame(height: 52)
    }
}

/// A bar title: the name over a quieter line.
@MainActor
struct FileBarTitle<Detail: View>: View {
    let title: String
    @ViewBuilder let detail: Detail

    var body: some View {
        VStack(spacing: 2) {
            Text(title)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(Palette.text.color)
                .lineLimit(1)
                .truncationMode(.middle)
                .accessibilityAddTraits(.isHeader)
            detail.font(Typography.meta).foregroundStyle(Palette.text2.color).lineLimit(1)
        }
    }
}

/// The face of a bar button that opens a menu, drawn as `CircleButton` draws its own.
@MainActor
struct CircleMenuLabel: View {
    let systemName: String
    var size: CGFloat = 16

    init(icon: Icon) {
        systemName = icon.systemName
        size = icon == .more ? 15 : 16
    }

    init(systemName: String) {
        self.systemName = systemName
    }

    var body: some View {
        Image.named(systemName, size: 18)
            .font(.system(size: size, weight: .medium))
            .foregroundStyle(Palette.text.color)
            .frame(width: 36, height: 36)
            .background(Palette.surface.color, in: Circle())
            .overlay(Circle().strokeBorder(Palette.line.color, lineWidth: Border.width))
            .padding(4)
            .contentShape(Circle())
            .padding(-4)
    }
}

extension View {
    /// Draws `bar` where the system bar was.
    func fileScreen<Bar: View>(@ViewBuilder bar: () -> Bar) -> some View {
        let bar = bar()
        return safeAreaInset(edge: .top, spacing: 0) { bar }
            .screenBackground()
            #if os(iOS)
                .toolbar(.hidden, for: .navigationBar)
            #endif
    }
}
