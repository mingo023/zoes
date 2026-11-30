import DesignSystem
import SwiftUI

/// The Mac switcher under Home's title (2.4): each paired Mac over what waits on it and its link, the one shown checked,
/// then pairing another. Plain values, so the shell can fill it from every Mac it holds.
@MainActor
public struct MacSwitcherCard: View {
    public struct Mac: Identifiable, Hashable {
        public let id: String
        public let name: String
        /// "2 up next · Connected".
        public let detail: String
        public let current: Bool

        public init(id: String, name: String, detail: String, current: Bool) {
            self.id = id
            self.name = name
            self.detail = detail
            self.current = current
        }
    }

    let macs: [Mac]
    let pick: @MainActor (String) -> Void
    let pair: @MainActor () -> Void

    public init(macs: [Mac], pick: @escaping @MainActor (String) -> Void, pair: @escaping @MainActor () -> Void) {
        self.macs = macs
        self.pick = pick
        self.pair = pair
    }

    public var body: some View {
        MenuCard([
            MenuSection(items: macs.map { mac in MenuItem(mac.name, hint: mac.detail, icon: .laptop, checked: mac.current) { pick(mac.id) } }),
            MenuSection(items: [MenuItem("Pair another Mac", icon: .plus, action: pair)]),
        ], width: 290)
    }
}
