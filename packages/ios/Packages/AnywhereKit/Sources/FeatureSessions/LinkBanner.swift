import DesignSystem
import Stores
import SwiftUI

/// "Reconnecting to <Mac>…" once a drop lasts 4 s, and "Can’t reach <Mac>" with Retry after 30 s, under Home's status line
/// (1.6, 1.7). The same reading as the shell's `ConnectionBanner`, which FeatureSessions can't import.
@MainActor
struct LinkBanner: View {
    let host: HostModel

    var body: some View {
        if let since = host.offlineSince, !host.reachability(at: since).isFinal {
            // The schedule only wakes the view at the marks; the clock is read fresh, as an entry's date may be an older mark.
            TimelineView(.explicit([since, since + Reachability.reconnectingAfter, since + Reachability.unreachableAfter])) { _ in
                switch host.reachability(at: .now) {
                case .reconnecting: Banner.reconnecting(host.name)
                case .unreachable:
                    Banner.unreachable(host.name) {
                        Haptics.tap()
                        host.scene(active: true)
                    }
                default: EmptyView()
                }
            }
            .transition(.move(edge: .top).combined(with: .opacity))
        }
    }
}
