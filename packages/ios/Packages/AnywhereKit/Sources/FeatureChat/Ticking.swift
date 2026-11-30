import SwiftUI

extension EnvironmentValues {
    /// The time the chat's timers read, in ms, held still; gallery scenes set it so their fixtures read as the design's.
    @Entry var frozenNow: Int?
}

/// Content redrawn each second with the time in ms, or once with the frozen time.
@MainActor
struct Ticking<Content: View>: View {
    @ViewBuilder let content: (_ now: Int) -> Content
    @Environment(\.frozenNow) private var frozen

    var body: some View {
        if let frozen {
            content(frozen)
        } else {
            TimelineView(.periodic(from: .now, by: 1)) { context in content(Int(context.date.timeIntervalSince1970 * 1000)) }
        }
    }
}
