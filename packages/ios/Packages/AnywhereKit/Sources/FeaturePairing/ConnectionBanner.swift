import DesignSystem
import Stores
import SwiftUI

/// "Reconnecting to <Mac>…" once a drop lasts 4 s, and "Can’t reach <Mac>" with Retry after 30 s.
/// It redraws only when its reading can change: on a link change and at those two marks.
@MainActor
public struct ConnectionBanner: View {
    let host: HostModel

    public init(host: HostModel) {
        self.host = host
    }

    public var body: some View {
        if let since = host.offlineSince, !host.reachability(at: since).isFinal {
            // The schedule only wakes the view at the marks; the clock is read fresh, as an entry's date may be an older mark.
            TimelineView(.explicit([since, since + Reachability.reconnectingAfter, since + Reachability.unreachableAfter])) { _ in
                ConnectionBannerRow(name: host.name, reachability: host.reachability(at: .now)) {
                    Haptics.tap()
                    host.scene(active: true)
                }
            }
        }
    }
}

@MainActor
struct ConnectionBannerRow: View {
    let name: String
    let reachability: Reachability
    let retry: () -> Void

    var body: some View {
        Group {
            switch reachability {
            case .reconnecting: Banner.reconnecting(name)
            case .unreachable: Banner.unreachable(name, retry: retry)
            default: EmptyView()
            }
        }
        .padding(.horizontal, Space.l)
        .transition(.move(edge: .top).combined(with: .opacity))
    }
}
