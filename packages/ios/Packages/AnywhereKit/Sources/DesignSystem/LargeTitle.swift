import SwiftUI

/// A screen's large title at the top of its content.
@MainActor
public struct LargeTitle: View {
    let title: String

    public init(_ title: String) {
        self.title = title
    }

    public var body: some View {
        Text(title).textStyle(.largeTitle).foregroundStyle(Palette.text.color).accessibilityAddTraits(.isHeader)
    }
}
