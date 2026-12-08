/// A bot's face: the mascot's body in one of eight tones with one of eight eyes. It travels in the bot's `avatar` as
/// `face:<eyes>:<tone>`; anything else (an old emoji, nothing) reads as the default face, as the desktop's `Face`.
public struct BotFace: Hashable, Sendable {
    public enum Eyes: String, CaseIterable, Sendable {
        case mascot, happy, sleepy, dots, wide, wink, squint, round
    }

    public enum Tone: String, CaseIterable, Sendable {
        case graphite, sage, clay, plum, slate, ochre, rose, teal

        public var hex: UInt32 {
            switch self {
            case .graphite: 0x6c6c6c
            case .sage: 0x59725d
            case .clay: 0x896353
            case .plum: 0x7f637c
            case .slate: 0x586d89
            case .ochre: 0x7d6948
            case .rose: 0x886267
            case .teal: 0x4a7275
            }
        }
    }

    /// What the antenna light says: off while idle or quiet.
    public enum Light: Hashable, Sendable {
        case off, waiting, working, failed
    }

    public var eyes: Eyes
    public var tone: Tone

    public init(eyes: Eyes = .mascot, tone: Tone = .graphite) {
        self.eyes = eyes
        self.tone = tone
    }

    public init(avatar: String?) {
        let parts = (avatar ?? "").split(separator: ":", omittingEmptySubsequences: false)
        guard parts.first == "face" else {
            self.init()
            return
        }
        self.init(
            eyes: parts.dropFirst().first.flatMap { Eyes(rawValue: String($0)) } ?? .mascot,
            tone: parts.dropFirst(2).first.flatMap { Tone(rawValue: String($0).lowercased()) } ?? .graphite)
    }

    public var avatar: String { "face:\(eyes.rawValue):\(tone.rawValue)" }
}
