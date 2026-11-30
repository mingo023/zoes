import DesignSystem
import Stores

extension ConnectionBanner {
    /// `host`'s link once it has dropped, as the shell's `init(host:)` in FeaturePairing reads it; features don't import each other.
    init(host: HostModel) {
        self.init(name: host.name, marks: host.reachabilityMarks) {
            switch host.reachability(at: $0) {
            case .reconnecting: .reconnecting
            case .unreachable: .unreachable
            default: nil
            }
        } retry: {
            host.scene(active: true)
        }
    }
}
