import DesignSystem
import SwiftUI

/// A Mac row's leading tile: the outline laptop on a 28pt `fill` square.
struct MacTile: View {
    var body: some View {
        LaptopOutline(size: 16).foregroundStyle(Palette.text.color)
            .frame(width: 28, height: 28)
            .background(Palette.fill.color, in: RoundedRectangle(cornerRadius: Radius.small, style: .continuous))
    }
}

/// A row's disclosure chevron, as light as the design draws it.
struct RowChevron: View {
    var body: some View {
        Image(systemName: "chevron.right").font(.system(size: 12, weight: .regular)).foregroundStyle(Palette.text3.color)
    }
}
