import Domain
import Foundation
import Wire

/// What a bot's Memory screen on the phone shows, over plain data, as the desktop's `bots/memory/logic.rs`. The phone
/// reads facts and takes back what a bot saved; it keeps, archives and edits nothing.
public enum BotMemoryRows {
    public struct Row: Hashable, Identifiable, Sendable {
        public var id: String { fact.id }
        public var fact: MemoryFact
        /// "from #42 merged · 11:06".
        public var meta: String
        /// The change Undo takes back, when this row offers it.
        public var undo: MemoryEntry?
        /// Taken back on this screen, not yet sent: shown struck through with "Removed just now".
        public var removed: Bool
    }

    public struct Sections: Hashable, Sendable {
        public var new: [Row]
        public var kept: [Row]
        /// Rows still in the memory, so a removed one doesn't count.
        public var newCount: Int { new.count { !$0.removed } }
        public var keptCount: Int { kept.count { !$0.removed } }
    }

    /// New facts newest first, so the latest sits on top; Kept by their latest change. Archived ones aren't shown.
    public static func sections(_ memory: BotMemory, removed: Set<String> = [], now: Int, timeZone: TimeZone = .current) -> Sections {
        func rows(_ state: String, by time: (MemoryFact) -> Int64) -> [Row] {
            memory.facts.filter { $0.state == state }.sorted { time($0) > time($1) }.map { fact in
                Row(fact: fact, meta: meta(fact, now: now, timeZone: timeZone), undo: undoable(fact, in: memory.history),
                    removed: removed.contains(fact.id))
            }
        }
        return Sections(new: rows("new") { $0.createdAt }, kept: rows("kept") { $0.changedAt })
    }

    /// The fact's latest change when a bot made it: the phone takes back a bot's saving, never the owner's own keep or edit.
    public static func undoable(_ fact: MemoryFact, in history: [MemoryEntry]) -> MemoryEntry? {
        history.first { $0.factId == fact.id && $0.undoable && $0.actor == "bot" }
    }

    /// "from run Dec 1 9:00 · Dec 1": where the fact came from, then when.
    public static func meta(_ fact: MemoryFact, now: Int, timeZone: TimeZone = .current) -> String {
        "\(source(fact.source)) · \(when(fact, now: now, timeZone: timeZone))"
    }

    public static func source(_ source: MemorySource) -> String {
        if !source.label.isEmpty { return "from \(source.label)" }
        switch source.kind {
        case "chat": return "from chat"
        case "run": return "from a run"
        case "ticket": return "from a ticket"
        case "bot": return "from another bot"
        default: return "from you"
        }
    }

    /// A New fact from today reads as its time, any other as its date.
    public static func when(_ fact: MemoryFact, now: Int, timeZone: TimeZone = .current) -> String {
        let isNew = fact.state == "new"
        let ms = Int(isNew ? fact.createdAt : fact.changedAt)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        if isNew, calendar.isDate(date(ms), inSameDayAs: date(now)) { return TimeText.paddedClock(ms: ms, timeZone: timeZone) }
        let c = calendar.dateComponents([.month, .day], from: date(ms))
        return "\(months[(c.month ?? 1) - 1]) \(c.day ?? 1)"
    }

    /// "Removed “login.spec.ts is flaky…”", the toast of an Undo: the fact cut at a word within `limit` characters.
    public static func removedNote(_ text: String, limit: Int = 28) -> String {
        guard text.count > limit else { return "Removed \u{201c}\(text)\u{201d}" }
        var cut = String(text.prefix(limit))
        if text[text.index(text.startIndex, offsetBy: limit)] != " ", let space = cut.lastIndex(of: " ") { cut = String(cut[..<space]) }
        return "Removed \u{201c}\(cut.trimmingCharacters(in: CharacterSet(charactersIn: " :,;")))…\u{201d}"
    }

    private static let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    private static func date(_ ms: Int) -> Date { Date(timeIntervalSince1970: Double(ms) / 1000) }
}
