import ActivityModel
import DesignSystem
import Domain
import SwiftUI

/// Everything a Live Activity region needs: the widget fills it from its ActivityKit context, the gallery from fixtures.
public struct ActivitySnapshot: Hashable, Sendable {
    public var attributes: MacActivity
    public var state: MacActivity.ContentState
    /// The Mac stopped pushing past the stale date: asleep or offline.
    public var isStale: Bool
    /// The top session's title and place, from the App Group cache.
    public var entry: ActivityTitles.Entry

    public init(attributes: MacActivity, state: MacActivity.ContentState, isStale: Bool, entry: ActivityTitles.Entry) {
        self.attributes = attributes
        self.state = state
        self.isStale = isStale
        self.entry = entry
    }

    public var link: URL { ActivityDisplay.link(mac: attributes.mac, top: state.top) }

    /// Allow and Deny show for a plain ask while the Mac is reachable.
    public var answer: (mac: String, request: String)? {
        guard !isStale, let top = state.top, top.answerable, let request = top.request else { return nil }
        return (attributes.mac, request)
    }

    /// The status the activity leads with.
    public var status: Status { isStale ? .idle : Self.status(ActivityDisplay.glyph(state)) }

    /// The title line: the top session, or the Mac when none is on top.
    public var title: String { state.top == nil ? attributes.macName : entry.title }

    /// The line under the title: what the top session asks and where, else the Mac's counts. The island leaves the
    /// subject out when it shows the command on a line of its own.
    public func subtitle(withSubject: Bool = true) -> String {
        if isStale { return ActivityDisplay.offline(attributes.macName) }
        guard let top = state.top else { return ActivityDisplay.summary(state) }
        let ask = withSubject ? ActivityDisplay.ask(top) : top.verb.flatMap { $0.isEmpty ? nil : $0 } ?? ActivityDisplay.label(top.status)
        return entry.place.isEmpty ? ask : "\(ask) · \(entry.place)"
    }

    /// "MacBook Pro · 2 working · 3 done".
    public var footer: String { "\(attributes.macName) · \(ActivityDisplay.summary(state))" }

    /// The command an answerable ask wants to run, for the expanded island.
    public var command: String? { answer == nil ? nil : state.top?.subject }

    public nonisolated static func status(_ glyph: ActivityDisplay.Glyph) -> Status {
        switch glyph {
        case .needsYou: .needsYou
        case .failed: .failed
        case .working: .working
        case .done: .done
        case .idle: .idle
        }
    }
}

/// The colours the Lock Screen card and the island share: both are dark whatever the appearance.
enum ActivityInk {
    static let lockSubtitle = Token.fixed(0xC9C6D8FF).color
    static let lockFooter = Token.fixed(0xA9A5BCFF).color
    static let islandSubtitle = Token.fixed(0xA9A9A3FF).color
    static let command = Token.fixed(0xDADAD5FF).color
    static let needsYou = Token.fixed(0xF0A04AFF).color
}

/// The top session's agent on its tile, ringed while it works.
@MainActor
struct ActivityTile: View {
    let snapshot: ActivitySnapshot
    let size: CGFloat
    /// Circles the tile with the working ring while its session works.
    var ringed = true

    var body: some View {
        AgentTile(snapshot.entry.provider, size: size, running: ringed && !snapshot.isStale && snapshot.state.top?.status == MacActivity.Top.working)
    }
}
