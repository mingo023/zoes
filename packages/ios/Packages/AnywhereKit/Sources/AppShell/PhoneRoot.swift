import DesignSystem
import Domain
import FeaturePairing
import Stores
import SwiftUI

/// iPhone: a section per tab, each with its own stack, scoped to the selected Mac. Git, GitHub, files and terminals live
/// inside a worktree's screens or the Mac menu, since each needs a tree; a tab for them would repeat the sessions tree as a picker.
@MainActor
struct PhoneRoot: View {
    let app: AppModel
    @Bindable var navigator: Navigator
    @State private var typing = false

    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                ForEach([Tab.sessions, .settings], id: \.self) { tab in
                    section(tab)
                        .opacity(navigator.tab == tab ? 1 : 0)
                        .allowsHitTesting(navigator.tab == tab)
                        .accessibilityHidden(navigator.tab != tab)
                }
            }
            if !hidesTabBar {
                TabBar(Self.items(upNext: host?.sessions.upNext.count ?? 0), selected: navigator.tab.rawValue) { id in
                    Haptics.tap()
                    navigator.tab = Tab(rawValue: id) ?? .sessions
                }
            }
        }
        #if os(iOS)
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in typing = true }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in typing = false }
        #endif
    }

    /// A session takes the screen, as the composer sits where the tab bar would; the keyboard takes the bar's place too.
    private var hidesTabBar: Bool {
        if typing { return true }
        switch navigator.path(navigator.tab).last {
        case .chat, .subAgent: return true
        default: return false
        }
    }

    nonisolated static func items(upNext: Int) -> [TabItem] {
        [TabItem(Tab.sessions.title, icon: .sessions, badge: upNext), TabItem(Tab.settings.title, icon: .gear)]
    }

    private var host: HostModel? {
        navigator.macId.flatMap { id in app.hosts.first { $0.id == id } }
    }

    private func section(_ tab: Tab) -> some View {
        NavigationStack(path: Binding(get: { navigator.path(tab) }, set: { navigator.setPath($0, for: tab) })) {
            Destination.root(tab, host: host, app: app, pair: pair, open: navigator.push, leave: navigator.leave)
                // Inside the stack, so it sits under the bar rather than over its buttons.
                .safeAreaInset(edge: .top, spacing: 0) {
                    if tab != .settings, let host { ConnectionBanner(host: host) }
                }
                .macSwitcher(app: app, navigator: navigator, shown: tab != .settings)
                .routeDestinations(app: app, navigator: navigator, banner: tab != .settings, pair: pair)
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if tab == .sessions, let text = HeldLinkRow.text(navigator.held, app: app) {
                HeldLinkRow(text: text, dismiss: navigator.dropHeld)
            }
        }
    }

    private func pair() { navigator.pairing = PairingRequest() }
}

extension Tab {
    var title: String {
        switch self {
        case .sessions: "Sessions"
        case .terminals: "Terminals"
        case .settings: "Settings"
        }
    }
}
