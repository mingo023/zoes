import DesignSystem
import SwiftUI

/// A terminal screen's top bar: 52pt, round buttons at the edges and the centre as given. The system bar is hidden under it.
@MainActor
struct TerminalBar<Leading: View, Center: View, Trailing: View>: View {
    @ViewBuilder let leading: Leading
    @ViewBuilder let center: Center
    @ViewBuilder let trailing: Trailing

    var body: some View {
        HStack(spacing: Space.s) {
            leading
            center.frame(maxWidth: .infinity)
            HStack(spacing: Space.s) { trailing }
        }
        .padding(.horizontal, Space.l)
        .frame(height: 52)
    }
}

/// The round back button, which leaves the screen.
@MainActor
struct BackButton: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        CircleButton(.chevronLeft, label: "Back") { dismiss() }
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
    func terminalScreen<Bar: View>(@ViewBuilder bar: () -> Bar) -> some View {
        let bar = bar()
        return safeAreaInset(edge: .top, spacing: 0) { bar }
            .screenBackground()
            #if os(iOS)
                .toolbar(.hidden, for: .navigationBar)
            #endif
    }
}
