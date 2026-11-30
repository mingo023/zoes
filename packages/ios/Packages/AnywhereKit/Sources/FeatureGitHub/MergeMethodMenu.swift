import DesignSystem
import Stores
import SwiftUI

/// The merge methods, the picked one checked, opening above the bar's method pill.
@MainActor
struct MergeMethodMenu: View {
    @Binding var method: MergeMethod
    @Binding var open: Bool

    var body: some View {
        MenuCard([
            MenuSection(leadingChecks: true, items: MergeMethod.allCases.map { choice in
                MenuItem(choice.label, checked: choice == method) {
                    method = choice
                    open = false
                }
            })
        ], width: 250)
    }
}
