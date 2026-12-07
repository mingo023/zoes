import Domain
import Wire

/// The Bots list over plain data: one row per bot, this Mac's first and every other paired Mac's after.
public enum BotListing {
    /// One Mac's bots with what decides their status lines.
    public struct Source: Sendable {
        public var mac: String
        public var host: String
        public var bots: [BotInfo]
        public var sessions: [AgentSummary]
        /// Agents with an ask open.
        public var asking: Set<String>
        /// The Mac's automations, whose wakes say when a quiet bot next runs.
        public var automations: [Automation]

        public init(
            mac: String, host: String, bots: [BotInfo], sessions: [AgentSummary] = [], asking: Set<String> = [], automations: [Automation] = []
        ) {
            self.mac = mac
            self.host = host
            self.bots = bots
            self.sessions = sessions
            self.asking = asking
            self.automations = automations
        }
    }

    public struct Row: Hashable, Identifiable, Sendable {
        public var id: String { mac + "/" + botId }
        public var mac: String
        public var host: String
        public var botId: String
        public var name: String
        public var face: BotFace
        public var line: BotStatus.Line
        /// The session of its home chat, nil until pocketd has opened it.
        public var homeAgentId: String?

        /// Nothing says a bot was seen, so one that waits on you reads as unseen: its name goes semibold.
        public var unseen: Bool { line.waiting }
    }

    public struct Built: Hashable, Sendable {
        public var here: [Row]
        public var others: [Row]
        public var isEmpty: Bool { here.isEmpty && others.isEmpty }
        public var waiting: Int { (here + others).count(where: \.line.waiting) }
    }

    public static func build(here: Source, others: [Source], now: Int) -> Built {
        Built(here: rows(here, now: now), others: others.flatMap { rows($0, now: now) })
    }

    private static func rows(_ source: Source, now: Int) -> [Row] {
        source.bots.map { bot in
            Row(
                mac: source.mac, host: source.host, botId: bot.id, name: bot.name, face: BotFace(avatar: bot.avatar),
                line: BotStatus.line(
                    bot, in: source.sessions, asking: source.asking, nextWake: BotStatus.nextWake(of: bot, in: source.automations, now: now), now: now),
                homeAgentId: BotStatus.home(of: bot, in: source.sessions)?.id)
        }
    }

    /// How many bots across every Mac wait on you in their own chats: the Options menu's Bots entry.
    public static func waiting(_ sources: [Source], now: Int) -> Int {
        sources.reduce(0) { $0 + rows($1, now: now).count(where: \.line.waiting) }
    }

    /// "1 needs you", "3 need you"; nil for none.
    public static func needsYou(_ count: Int) -> String? {
        count == 0 ? nil : count == 1 ? "1 needs you" : "\(count) need you"
    }

    /// What leads a bot's line when it lives on another Mac: "On p1 · ".
    public static func lead(_ row: Row, here: Bool) -> String {
        here ? "" : "On \(row.host) · "
    }
}

extension HostModel {
    /// This Mac's bots and the sessions that decide their lines, in a fixed order.
    public func botSource() -> BotListing.Source {
        BotListing.Source(
            mac: hello?.serverId ?? id, host: name, bots: bots.bots,
            sessions: sessions.sessions.values.map(\.summary).sorted { $0.id < $1.id },
            asking: Set(sessions.requests.values.map(\.agentId)), automations: workspace.automations?.automations ?? [])
    }
}
