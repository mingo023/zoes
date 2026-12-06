import Foundation

/// Times here are seconds on one clock, as `Date.timeIntervalSinceReferenceDate`.
public typealias Seconds = Double

/// How much of a streaming message shows. What arrives is let out at an even pace,
/// so a whole paragraph landing at once still reads as being written.
public struct Reveal: Hashable, Sendable {
    /// Bytes a reply lets out each second, until a big chunk needs it faster.
    static let pace = 320
    /// However much arrives at once, it shows within this…
    static let quickest: Seconds = 0.3
    /// …and this.
    static let slowest: Seconds = 1.4
    /// How long a word takes to fade in once it shows.
    public static let fade: Seconds = 0.24

    var from: Int
    var to: Int
    var start: Seconds
    var took: Seconds

    /// A message `len` UTF-8 bytes long, all of it showing.
    public static func shown(_ len: Int, _ now: Seconds) -> Reveal {
        Reveal(from: len, to: len, start: now, took: 0)
    }

    /// The message is now `len` bytes: let out what's new from wherever the reveal is.
    public mutating func arrive(_ len: Int, _ now: Seconds) {
        if len <= to {
            if len < to { self = .shown(len, now) }
            return
        }
        let from = at(now)
        let took = min(max(Double((len - from) * 1000 / Self.pace) / 1000, Self.quickest), Self.slowest)
        self = Reveal(from: from, to: len, start: now, took: took)
    }

    /// Whether any of the message before byte `end` is still to show: a block ending before the reveal began is whole.
    public func reaches(before end: Int) -> Bool { from < end }

    func at(_ now: Seconds) -> Int {
        if took == 0 { return to }
        let t = min(max(now - start, 0) / took, 1)
        return from + Int(Double(to - from) * t)
    }

    /// How many bytes of `text` show at `now`, in whole words: a word shows once the reveal reaches it.
    /// `text` may be a block of the message starting `from` bytes in; the cut is then into the block.
    public func cut(_ text: String, from offset: Int = 0, _ now: Seconds) -> Int {
        let utf8 = Array(text.utf8)
        var at = min(max(self.at(now) - offset, 0), utf8.count)
        if at == 0 || at == utf8.count { return at }
        while at > 0 && utf8[at] & 0xC0 == 0x80 { at -= 1 }
        var offset = at
        for u in String(decoding: utf8[at...], as: UTF8.self).unicodeScalars {
            if u.properties.isWhitespace { return offset }
            offset += UTF8.width(u)
        }
        return utf8.count
    }

    /// How fast it lets text out, in bytes a second, and how long since the last of it showed; nil once shown whole.
    public func pace(_ now: Seconds) -> (rate: Double, since: Seconds)? {
        guard took > 0, to > from else { return nil }
        return (Double(to - from) / took, max(now - start - took, 0))
    }

    /// Whether it's still letting text out, or fading in the last of it.
    public func moving(_ now: Seconds) -> Bool {
        now < start + took + Self.fade
    }
}

/// A scroll to the end, eased over 300 ms however far the end is.
public enum Glide {
    public static let duration: Seconds = 0.3
}

/// Once offered, the jump pill stays until the end is within 2 pt; one 320 pt threshold dropped it halfway through a scroll down.
public func jumpVisibility(wasShown: Bool, distance: Double) -> Bool {
    distance > (wasShown ? 2 : 320)
}

/// The list's padding over and under its rows.
public enum ListPadding {
    public static let top: Double = 8
    public static let bottom: Double = 24
}

/// A sent prompt held a quarter down the chat while its reply grows under it, by room padded under the list's end: the
/// list keeps to its end as ever, and the end of what came before stays in sight over the prompt.
public enum PromptHold {
    /// How far down the viewport the prompt is held.
    static let depth = 0.25

    /// The held prompt's row: the last sent but for the `steers` sent into its turn since, whose rows land under it.
    public static func row(_ rows: [Row], steers: Int) -> Int? {
        rows.indices.reversed().filter {
            switch rows[$0] {
            case .prompt, .pending: true
            default: false
            }
        }.dropFirst(steers).first
    }

    /// The room under the list's last row that holds the prompt in a `viewport` tall chat, under the rows `above` it,
    /// when the prompt and what follows it are `below` tall; 0 once they fill what's under it.
    public static func room(viewport: Double, above: Double, below: Double) -> Double {
        let held = min(viewport * depth, ListPadding.top + above)
        return max(viewport - held - ListPadding.bottom - below, 0)
    }
}

/// How far below their place rows are drawn as they rise after a send, on a critically damped spring. A push midway
/// adds to the offset and keeps the speed, so the prompt landing, the room under it and the keyboard going down read
/// as one move rather than a restart each.
public struct Rise: Equatable, Sendable {
    static let stiffness = 14.0
    /// By then it's within a point of rest from any offset a screen tall.
    public static let duration: Seconds = 0.7

    var from = 0.0
    var speed = 0.0
    public private(set) var at: Seconds = 0

    public init() {}

    public func y(_ now: Seconds) -> Double {
        let t = max(now - at, 0)
        return (from + (speed + Self.stiffness * from) * t) * exp(-Self.stiffness * t)
    }

    func velocity(_ now: Seconds) -> Double {
        let t = max(now - at, 0)
        return (speed - Self.stiffness * t * (speed + Self.stiffness * from)) * exp(-Self.stiffness * t)
    }

    /// The rows jumped `distance` up: they're drawn that much lower, no more than `cap` below their place.
    public mutating func push(_ distance: Double, cap: Double, _ now: Seconds) {
        let y = min(y(now) + distance, cap)
        speed = velocity(now)
        from = y
        at = now
    }
}
