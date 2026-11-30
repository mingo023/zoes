import SwiftUI

/// A `MacSwitch` as a system menu's rows, where the switcher opens from a small pill rather than a screen's title.
@MainActor
public struct MacSwitchMenu: View {
    let macSwitch: MacSwitch

    public init(macSwitch: MacSwitch) {
        self.macSwitch = macSwitch
    }

    public var body: some View {
        ForEach(macSwitch.macs) { mac in
            Button { macSwitch.select(mac.id) } label: {
                Label {
                    Text(mac.name)
                    Text(mac.detail)
                } icon: {
                    Image(systemName: mac.current ? "checkmark" : Icon.laptop.systemName)
                }
            }
        }
        Divider()
        Button("Pair another Mac", systemImage: Icon.plus.systemName, action: macSwitch.pair)
        if let terminals = macSwitch.terminals {
            Button("Terminals", systemImage: Icon.terminal.systemName, action: terminals)
        }
    }
}
