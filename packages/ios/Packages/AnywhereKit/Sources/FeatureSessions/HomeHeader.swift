import DesignSystem
import Domain
import Stores
import SwiftUI

/// Home's title: the Mac's name, which switches Macs where there are several, and how it's connected.
@MainActor
struct HomeHeader: View {
    let host: HostModel
    /// Opens the Mac switcher at once, for the gallery.
    var switching = false
    @State private var showsMacs = false
    @Environment(\.macSwitch) private var macSwitch

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            if let macSwitch {
                Button {
                    Haptics.tap()
                    showsMacs.toggle()
                } label: {
                    title
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Mac: \(host.name)")
                .accessibilityValue(macSwitch.othersWaiting ? "Another Mac has sessions up next" : "")
                .popover(isPresented: $showsMacs, arrowEdge: .top) {
                    // A row's press switches Macs or pushes, and the card goes with it.
                    MacSwitcherCard { macSwitch.menu() }
                        .simultaneousGesture(TapGesture().onEnded { showsMacs = false })
                        .presentationCompactAdaptation(.popover)
                }
                .onAppear { if switching { showsMacs = true } }
            } else {
                title
            }
            TimelineView(.explicit(host.reachabilityMarks)) { _ in
                let reachability = host.reachability(at: .now)
                HStack(spacing: 6) {
                    Dot(Self.dot(reachability), size: 6)
                    Text(Self.status(reachability, sessions: host.sessions.sessions.count)).textStyle(.meta).foregroundStyle(Palette.text2.color).lineLimit(1)
                }
            }
        }
    }

    private var title: some View {
        HStack(spacing: 6) {
            Text(host.name).textStyle(.largeTitle).foregroundStyle(Palette.text.color).lineLimit(1).minimumScaleFactor(0.7)
            if macSwitch?.othersWaiting == true { Dot(Dot.unread, size: 7) }
            if macSwitch != nil {
                Image(systemName: showsMacs ? "chevron.up" : "chevron.down").font(.system(size: 15, weight: .semibold)).foregroundStyle(Palette.text2.color).padding(.top, 4)
            }
        }
    }

    static func dot(_ reachability: Reachability) -> Token {
        switch reachability {
        case .online: Dot.online
        case .connecting, .reconnecting: Dot.reconnecting
        default: Dot.offline
        }
    }

    /// "Connected over Tailscale · 40 sessions".
    nonisolated static func status(_ reachability: Reachability, sessions: Int) -> String {
        let link = reachability == .online ? "Connected over Tailscale" : reachability.label
        return "\(link) · \(sessions) session\(sessions == 1 ? "" : "s")"
    }
}
