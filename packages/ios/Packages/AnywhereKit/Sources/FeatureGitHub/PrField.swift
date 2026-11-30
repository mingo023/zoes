import DesignSystem
import SwiftUI

extension View {
    /// A text field's card: the design's 12pt-padded surface with a hairline.
    func prField() -> some View {
        padding(Space.m).frame(maxWidth: .infinity, alignment: .leading).cardBackground()
    }
}
