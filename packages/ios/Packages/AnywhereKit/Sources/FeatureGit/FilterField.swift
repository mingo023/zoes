import DesignSystem
import SwiftUI

/// The filter beside the scope: 36pt, the filter mark, then the box to type in.
@MainActor
struct FilterField: View {
    let prompt: String
    @Binding var text: String

    var body: some View {
        HStack(spacing: 10) {
            Icon.filter.image(size: 15).foregroundStyle(Palette.text3.color)
            TextField(prompt, text: $text)
                .textFieldStyle(.plain)
                .font(.system(size: 14))
                .autocorrectionDisabled()
            if !text.isEmpty {
                Button { text = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(Palette.text3.color).hitTarget() }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Clear")
            }
        }
        .padding(.leading, Space.m)
        .padding(.trailing, text.isEmpty ? Space.m : Space.xs)
        .frame(height: 36)
        .cardBackground()
    }
}
