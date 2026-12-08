import Foundation
import Testing
import Wire
@testable import FeatureSessions

private let utc = TimeZone(secondsFromGMT: 0)!

private func at(_ day: Int, _ hour: Int, _ minute: Int = 0) -> Int {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = utc
    return Int(calendar.date(from: DateComponents(year: 2026, month: 12, day: day, hour: hour, minute: minute))!.timeIntervalSince1970 * 1000)
}

private func wake(_ id: String, _ schedule: Schedule, bot: String? = "ci", on: Bool = true, next: Int? = nil) -> Automation {
    Automation(id: id, name: id, prompt: "", provider: .claude, folder: "/w", schedule: schedule, enabled: on, nextRunAt: next, botId: bot)
}

private func run(_ automation: String, _ status: RunStatus, started: Int) -> Run {
    Run(id: "\(automation)-\(started)", automationId: automation, status: status, trigger: "schedule", startedAt: started)
}

@Suite("Bot wake rows")
struct BotWakeRowsTests {
    /// 2026-12-02 is a Wednesday.
    private let now = at(2, 15)
    private let ci = BotInfo(id: "ci", name: "CI Watch", access: "ask", createdAt: 0)

    @Test("a bot's wakes are its own automations, a webhook titled by its call, then the ticket wake")
    func rows() {
        let autos = Automations(
            automations: [wake("w1", .days([1, 2, 3, 4, 5], time: "09:00")), wake("w2", .webhook, on: false), wake("x", .webhook, bot: "dep"), wake("plain", .webhook, bot: nil)],
            runs: [])
        let rows = BotWakeRows.rows(ci, autos, now: now, timeZone: utc)
        #expect(rows.map(\.id) == ["w1", "w2", "ticket"])
        #expect(rows[0].title == "Weekdays at 09:00" && rows[0].meta == "Schedule · results in a new chat each time" && rows[0].on)
        #expect(rows[1].title == "When its webhook is called" && rows[1].meta == "Webhook · results in a new chat each time" && !rows[1].on)
    }

    @Test("the ticket wake names the changes that wake the bot and is off only when none do")
    func ticketWake() {
        func ticket(_ quiet: [String]?) -> BotWakeRows.Row {
            var bot = ci
            bot.ticketQuiet = quiet
            return BotWakeRows.rows(bot, Automations(automations: [], runs: []), now: now, timeZone: utc)[0]
        }
        #expect(ticket(nil).title == "When a ticket I filed is Merged, Failed or Closed" && ticket(nil).on)
        #expect(ticket(["failed"]).title == "When a ticket I filed is Merged or Closed" && ticket(["failed"]).on)
        #expect(ticket(["merged", "failed"]).title == "When a ticket I filed is Closed")
        #expect(ticket(["merged", "failed", "closed"]).title == "When a ticket I filed is Merged, Failed or Closed" && !ticket(["merged", "failed", "closed"]).on)
    }

    @Test("a wake's status says how its last run went and when the next one is, or that it hasn't woken yet")
    func status() {
        let weekdays = wake("w", .days([1, 2, 3, 4, 5], time: "09:00"), next: at(3, 9))
        let autos = Automations(automations: [weekdays], runs: [run("w", .failed, started: at(1, 9)), run("w", .succeeded, started: at(2, 9))])
        #expect(BotWakeRows.rows(ci.with(id: "ci"), autos, now: now, timeZone: utc)[0].status == "Done today 09:00 · next tomorrow 09:00")
        #expect(BotWakeRows.status(weekdays, last: nil, now: now, timeZone: utc) == "Not woken yet · next tomorrow 09:00")
        let off = wake("w", .webhook, on: false, next: at(3, 9))
        #expect(BotWakeRows.status(off, last: run("w", .failed, started: at(1, 14, 12)), now: now, timeZone: utc) == "Failed yesterday 14:12")
    }

    @Test("a time reads as today, yesterday or tomorrow, then by weekday within a week, then by date")
    func stamps() {
        #expect(BotWakeRows.stamp(at(2, 9), now: now, timeZone: utc) == "today 09:00")
        #expect(BotWakeRows.stamp(at(1, 14, 12), now: now, timeZone: utc) == "yesterday 14:12")
        #expect(BotWakeRows.stamp(at(4, 16), now: now, timeZone: utc) == "Fri 16:00")
        #expect(BotWakeRows.stamp(at(20, 16), now: now, timeZone: utc) == "Sun 20 Dec 16:00")
    }
}

private extension BotInfo {
    func with(id: String) -> BotInfo {
        var bot = self
        bot.id = id
        return bot
    }
}
