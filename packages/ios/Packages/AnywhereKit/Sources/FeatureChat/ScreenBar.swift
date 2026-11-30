import DesignSystem
import SwiftUI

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
