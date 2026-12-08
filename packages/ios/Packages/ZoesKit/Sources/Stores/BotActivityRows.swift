import Domain
import Foundation
import Wire

/// What a bot's Activity screen on the phone shows, over plain data, as the desktop's `bots/activity/logic.rs`: the
/// entries grouped by day, each with its state word, meta line and time. The phone reads it and takes back what the bot
/// remembered; it has no ticket page, run detail, filter or Run again.
public enum BotActivityRows {
    /// The colour of a state word and of its mark.
    public enum Tone: Hashable, Sendable {
        case working, needs, failed, done, review, merged, quiet
    }

    public struct Row: Hashable, Identifiable, Sendable {
        public var id: String { entry.id }
        public var entry: ActivityEntry
        public var title: String
        public var word: String
        public var tone: Tone
        /// What follows the state word: " · Run · schedule · 1m 52s".
        public var rest: String
        public var time: String
        /// The memory history entry Undo takes back, when this row offers it.
        public var undo: String?
        /// The session of a run, which its row opens.
        public var agentId: String? { entry.kind == "run" ? entry.agentId.flatMap { $0.isEmpty ? nil : $0 } : nil }
        /// The memory change's own words, for the toast that follows its Undo.
        public var fact: String { Self.quoted(entry.title) }

        static func quoted(_ title: String) -> String {
            guard let open = title.firstIndex(of: "\u{201c}"), let close = title.lastIndex(of: "\u{201d}"), open < close else { return title }
            return String(title[title.index(after: open)..<close])
        }
    }

    public struct Group: Hashable, Identifiable, Sendable {
        public var id: String { label }
        public var label: String
        public var rows: [Row]
    }

    /// `entries` newest first as pocketd sends them, under a heading for each day or week they fall in. Undo is offered
    /// on what a bot saved while `memory` says its change is still the latest; the owner's own changes stay.
    public static func groups(_ entries: [ActivityEntry], memory: BotMemory?, now: Int, timeZone: TimeZone = .current) -> [Group] {
        let undoable = Set((memory?.history ?? []).filter { $0.undoable && $0.actor == "bot" }.map(\.id))
        var groups: [Group] = []
        for entry in entries {
            let label = dayLabel(Int(entry.at), now: now, timeZone: timeZone)
            let undo = entry.undo.flatMap { $0.isEmpty || !undoable.contains($0) ? nil : $0 }
            let (word, tone) = word(entry)
            let row = Row(
                entry: entry, title: title(entry), word: word, tone: tone, rest: rest(entry), time: when(Int(entry.at), now: now, timeZone: timeZone),
                undo: entry.kind == "memory" ? undo : nil)
            if groups.last?.label == label { groups[groups.count - 1].rows.append(row) } else { groups.append(Group(label: label, rows: [row])) }
        }
        return groups
    }

    /// "#42 Fix flaky login test" for a ticket, the entry's own title otherwise.
    static func title(_ e: ActivityEntry) -> String {
        guard e.kind == "ticket", let number = e.number, number > 0 else { return e.title }
        return "#\(number) \(e.title)"
    }

    /// The state word of an entry and its tone: a ticket by where the Board has it, a run by how it ended.
    public static func word(_ e: ActivityEntry) -> (String, Tone) {
        switch (e.kind, e.state) {
        case ("ticket", "todo"): ("To do", .quiet)
        case ("ticket", "queued"): ("Queued", .quiet)
        case ("ticket", "closed"): e.closedWhy == "merged" ? ("Merged", .merged) : ("Closed", .quiet)
        case ("ticket", _):
            switch e.status ?? "" {
            case "starting", "working": ("Working", .working)
            case "needsYou", "stopped": ("Needs you", .needs)
            case "failed": ("Failed", .failed)
            case "done": ("Done", .done)
            default: ("In review", .review)
            }
        case ("run", "working"): ("Working", .working)
        case ("run", "done"): ("Done", .done)
        case ("run", "quiet"): ("Quiet", .quiet)
        case ("run", "failed"): ("Failed", .failed)
        case ("handoff", "answered"): ("Answered", .done)
        case ("handoff", "noanswer"): ("No answer", .quiet)
        case ("handoff", _): ("Sent", .quiet)
        default: ("Memory", .quiet)
        }
    }

    /// The meta line after the word. A ticket's project, PR and diff come from the Board and git, which the phone doesn't read.
    static func rest(_ e: ActivityEntry) -> String {
        var parts: [String]
        switch e.kind {
        case "ticket":
            parts = ["Ticket"]
            if e.state == "closed", e.closedWhy == "closed" { parts.append("closed by you") }
        case "run":
            parts = ["Run", trigger(e.trigger ?? "")]
            if let took = took(e) { parts.append(took) }
        case "handoff":
            parts = ["Handoff", e.state == "sent" ? "no answer yet" : e.detail ?? ""]
        default:
            parts = [e.detail ?? ""]
        }
        return parts.filter { !$0.isEmpty }.map { " · " + $0 }.joined()
    }

    static func trigger(_ t: String) -> String {
        switch t {
        case "webhook": "webhook"
        case "manual": "run now"
        case "ticket": "ticket wake"
        default: "schedule"
        }
    }

    /// "48s", "1m 52s", "1h 5m"; none for a run still going or one that ended in under a second.
    static func took(_ e: ActivityEntry) -> String? {
        guard let ended = e.endedAt, ended > 0 else { return nil }
        let secs = Int(ended - e.at) / 1000
        switch secs {
        case ..<1: return nil
        case ..<60: return "\(secs)s"
        case ..<3600: return "\(secs / 60)m \(secs % 60)s"
        default: return "\(secs / 3600)h \(secs % 3600 / 60)m"
        }
    }

    private static func calendar(_ timeZone: TimeZone) -> Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        return calendar
    }

    private static func day(_ ms: Int, _ calendar: Calendar) -> Date {
        calendar.startOfDay(for: Date(timeIntervalSince1970: Double(ms) / 1000))
    }

    private static func monday(_ day: Date, _ calendar: Calendar) -> Date {
        let sinceMonday = (calendar.component(.weekday, from: day) + 5) % 7
        return calendar.date(byAdding: .day, value: -sinceMonday, to: day) ?? day
    }

    private static let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    private static func date(_ d: Date, _ calendar: Calendar, year: Bool) -> String {
        let c = calendar.dateComponents([.year, .month, .day], from: d)
        return "\(months[(c.month ?? 1) - 1]) \(c.day ?? 1)" + (year ? ", \(c.year ?? 0)" : "")
    }

    /// "Today", "Yesterday", a day this week by its date ("Nov 30"), "Last week", or an older day by its date.
    public static func dayLabel(_ at: Int, now: Int, timeZone: TimeZone = .current) -> String {
        let calendar = calendar(timeZone)
        let (d, today) = (day(at, calendar), day(now, calendar))
        let ago = calendar.dateComponents([.day], from: d, to: today).day ?? 0
        let thisMonday = monday(today, calendar)
        let lastMonday = calendar.date(byAdding: .day, value: -7, to: thisMonday) ?? thisMonday
        let named = date(d, calendar, year: calendar.component(.year, from: d) != calendar.component(.year, from: today))
        switch ago {
        case ...0: return "Today"
        case 1: return "Yesterday"
        default: return d >= thisMonday ? named : d >= lastMonday ? "Last week" : named
        }
    }

    /// "9:31" for a day this week, a date ("Nov 27") for an earlier one.
    public static func when(_ at: Int, now: Int, timeZone: TimeZone = .current) -> String {
        let calendar = calendar(timeZone)
        if day(at, calendar) >= monday(day(now, calendar), calendar) { return TimeText.clock(ms: at, timeZone: timeZone) }
        return date(day(at, calendar), calendar, year: false)
    }
}
