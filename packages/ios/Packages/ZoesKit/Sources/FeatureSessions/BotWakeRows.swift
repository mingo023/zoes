import Domain
import Foundation
import Wire

/// What a bot's Wakes screen on the phone lists, over plain data, as the desktop's `bots/wakes/logic.rs`: the
/// automations that wake the bot, then the ticket wake. The phone shows them and changes none.
enum BotWakeRows {
    enum Kind: Hashable {
        case schedule, webhook, ticket
    }

    struct Row: Hashable, Identifiable {
        var id: String
        var kind: Kind
        var title: String
        var meta: String
        /// "Done today 09:00 · next tomorrow 09:00"; none for the ticket wake.
        var status: String?
        var on: Bool
    }

    /// The `ticketQuiet` words with the label they read as in a title, in the order the title lists them.
    private static let ticketChanges = [("merged", "Merged"), ("failed", "Failed"), ("closed", "Closed")]

    static func rows(_ bot: BotInfo, _ automations: Automations, now: Int, timeZone: TimeZone = .current) -> [Row] {
        let wakes = automations.automations.filter { $0.botId == bot.id }.map { wake in
            let last = automations.runs.filter { $0.automationId == wake.id }.max { $0.startedAt < $1.startedAt }
            let webhook = wake.schedule == .webhook
            return Row(
                id: wake.id, kind: webhook ? .webhook : .schedule, title: webhook ? "When its webhook is called" : AutomationText.when(wake.schedule),
                meta: (webhook ? "Webhook" : "Schedule") + " · results in a new chat each time",
                status: status(wake, last: last, now: now, timeZone: timeZone), on: wake.enabled)
        }
        let quiet = bot.ticketQuiet ?? []
        let waking = ticketChanges.filter { !quiet.contains($0.0) }
        let ticket = Row(
            id: "ticket", kind: .ticket, title: "When a ticket I filed is " + orList((waking.isEmpty ? ticketChanges : waking).map(\.1)),
            meta: "Ticket · results to the home chat", status: nil, on: !waking.isEmpty)
        return wakes + [ticket]
    }

    static func status(_ wake: Automation, last: Run?, now: Int, timeZone: TimeZone = .current) -> String {
        let ran = last.map { "\(label($0.status)) \(stamp($0.startedAt, now: now, timeZone: timeZone))".trimmingCharacters(in: .whitespaces) } ?? "Not woken yet"
        guard wake.enabled, let next = wake.nextRunAt, next > 0 else { return ran }
        return "\(ran) · next \(stamp(next, now: now, timeZone: timeZone))"
    }

    static func label(_ status: RunStatus) -> String {
        switch status {
        case .waiting: "Needs you"
        case .running, .pending: "Working"
        case .succeeded: "Done"
        case .failed: "Failed"
        case .skipped: "Skipped"
        case .cancelled: "Stopped"
        default: ""
        }
    }

    /// "today 09:00", "yesterday 14:12", "tomorrow 09:00", "Fri 16:00" within a week, else "Fri 4 Dec 16:00".
    static func stamp(_ ms: Int, now: Int, timeZone: TimeZone = .current) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        let at = Date(timeIntervalSince1970: Double(ms) / 1000)
        let today = calendar.startOfDay(for: Date(timeIntervalSince1970: Double(now) / 1000))
        let ahead = calendar.dateComponents([.day], from: today, to: calendar.startOfDay(for: at)).day ?? 0
        let clock = TimeText.paddedClock(ms: ms, timeZone: timeZone)
        let weekday = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][calendar.component(.weekday, from: at) - 1]
        switch ahead {
        case 0: return "today \(clock)"
        case -1: return "yesterday \(clock)"
        case 1: return "tomorrow \(clock)"
        case -6...6: return "\(weekday) \(clock)"
        default:
            let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
            return "\(weekday) \(calendar.component(.day, from: at)) \(months[calendar.component(.month, from: at) - 1]) \(clock)"
        }
    }

    private static func orList(_ words: [String]) -> String {
        guard let last = words.last, words.count > 1 else { return words.first ?? "" }
        return words.dropLast().joined(separator: ", ") + " or " + last
    }
}
