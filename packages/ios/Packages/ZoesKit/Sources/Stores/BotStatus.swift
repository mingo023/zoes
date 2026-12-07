import Domain
import Wire

/// A bot's one status line over plain data, as the desktop's `pocket/src/bots/status.rs`: the word that is the signal,
/// what follows it and its antenna light.
public enum BotStatus {
    public enum Tone: Hashable, Sendable {
        case waiting, working, failed, quiet, paused
    }

    public struct Line: Hashable, Sendable {
        public var word: String
        public var rest: String
        public var tone: Tone
        public var light: BotFace.Light

        public var waiting: Bool { tone == .waiting }

        init(_ word: String, rest: String = "", _ tone: Tone, _ light: BotFace.Light) {
            self.word = word
            self.rest = rest
            self.tone = tone
            self.light = light
        }
    }

    /// The bot's home chat, if its session is on this Mac.
    public static func home(of bot: BotInfo, in list: [AgentSummary]) -> AgentSummary? {
        guard let terminal = bot.terminalId, !terminal.isEmpty else { return nil }
        return list.first { $0.terminalId == terminal }
    }

    /// The sessions playing the bot, its home chat, and every session they delegated or forked, at any depth.
    public static func sessions(of bot: BotInfo, in list: [AgentSummary]) -> [AgentSummary] {
        let terminal = bot.terminalId ?? ""
        var ids = Set(list.filter { $0.bot?.botId == bot.id || (!terminal.isEmpty && $0.terminalId == terminal) }.map(\.id))
        while true {
            let before = ids.count
            for a in list where !(a.parent ?? "").isEmpty && ids.contains(a.parent ?? "") { ids.insert(a.id) }
            if ids.count == before { break }
        }
        return list.filter { ids.contains($0.id) }
    }

    /// "just now", "9m ago", "2h ago", "1d ago"; `ms` and `now` are unix milliseconds.
    public static func finishedAgo(_ ms: Int, now: Int) -> String {
        let minutes = max(now - ms, 0) / 60_000
        switch minutes {
        case 0: return "just now"
        case ..<60: return "\(minutes)m ago"
        case ..<(24 * 60): return "\(minutes / 60)h ago"
        default: return "\(minutes / (24 * 60))d ago"
        }
    }

    /// The bot's line from its sessions in `list` and the agents with an ask open (`asking`), at `now`. Most pressing
    /// first: paused, an ask waiting on the owner, a run at work, its last run failing, its last run finishing.
    public static func line(_ bot: BotInfo, in list: [AgentSummary], asking: Set<String>, now: Int) -> Line {
        if bot.paused == true { return Line("Paused", .paused, .off) }
        let own = sessions(of: bot, in: list)
        if own.contains(where: { asking.contains($0.id) || status($0) == .needsYou }) { return Line("Waiting on you", .waiting, .waiting) }
        if own.contains(where: { status($0) == .working }) { return Line("Working", .working, .working) }
        guard let last = own.max(by: { $0.updatedAt < $1.updatedAt }) else { return Line("Idle", .quiet, .off) }
        if status(last) == .failed { return Line("Failed", .failed, .failed) }
        return Line("Finished", rest: " " + finishedAgo(last.updatedAt, now: now), .quiet, .off)
    }

    private static func status(_ a: AgentSummary) -> Status {
        Status(status: a.status.rawValue, failed: a.failed ?? false, attached: a.attached)
    }
}
