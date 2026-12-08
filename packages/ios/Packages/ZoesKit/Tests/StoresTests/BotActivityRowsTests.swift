import Foundation
import Testing
import Wire
@testable import Stores

private let utc = TimeZone(secondsFromGMT: 0)!

/// 2026-12-02 is a Wednesday.
private func at(_ month: Int, _ day: Int, _ hour: Int, _ minute: Int = 0) -> Int {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = utc
    return Int(calendar.date(from: DateComponents(year: 2026, month: month, day: day, hour: hour, minute: minute))!.timeIntervalSince1970 * 1000)
}

private func entry(_ kind: String, _ state: String, at: Int = 0, title: String = "t", _ edit: (inout ActivityEntry) -> Void = { _ in }) -> ActivityEntry {
    var e = ActivityEntry(id: "\(kind):\(at)", kind: kind, at: Int64(at), title: title, state: state)
    edit(&e)
    return e
}

@Suite("Bot activity rows")
struct BotActivityRowsTests {
    @Test("a ticket reads by where the Board has it")
    func ticketWords() {
        func word(_ state: String, _ status: String? = nil, why: String? = nil) -> String {
            BotActivityRows.word(entry("ticket", state) { $0.status = status; $0.closedWhy = why }).0
        }
        #expect(word("todo") == "To do" && word("queued") == "Queued")
        #expect(word("live", "working") == "Working" && word("live", "needsYou") == "Needs you" && word("live", "failed") == "Failed")
        #expect(word("live", "idle") == "In review" && word("live") == "In review")
        #expect(word("closed", why: "merged") == "Merged" && word("closed", why: "closed") == "Closed" && word("closed") == "Closed")
    }

    @Test("a run reads by how it ended, a handoff by whether it was answered")
    func runAndHandoffWords() {
        #expect(BotActivityRows.word(entry("run", "quiet")) == ("Quiet", .quiet))
        #expect(BotActivityRows.word(entry("run", "failed")) == ("Failed", .failed))
        #expect(BotActivityRows.word(entry("handoff", "sent")).0 == "Sent")
        #expect(BotActivityRows.word(entry("handoff", "noanswer")).0 == "No answer")
        #expect(BotActivityRows.word(entry("memory", "added")).0 == "Memory")
    }

    @Test("a run's meta says what woke it and how long it took")
    func runMeta() {
        let run = entry("run", "done", at: at(12, 1, 9)) { $0.trigger = "schedule"; $0.endedAt = Int64(at(12, 1, 9, 1) + 52_000) }
        #expect(BotActivityRows.rest(run) == " · Run · schedule · 1m 52s")
        let going = entry("run", "working", at: 5) { $0.trigger = "manual" }
        #expect(BotActivityRows.rest(going) == " · Run · run now")
        #expect(BotActivityRows.rest(entry("run", "done", at: 5) { $0.trigger = "ticket"; $0.endedAt = 5 + 48_000 }) == " · Run · ticket wake · 48s")
    }

    @Test("a handoff says no answer yet until it has one, a ticket that you closed says so, a memory change where it came from")
    func otherMeta() {
        #expect(BotActivityRows.rest(entry("handoff", "sent")) == " · Handoff · no answer yet")
        #expect(BotActivityRows.rest(entry("handoff", "answered") { $0.detail = "only devDependencies changed" }) == " · Handoff · only devDependencies changed")
        #expect(BotActivityRows.rest(entry("ticket", "closed") { $0.closedWhy = "closed" }) == " · Ticket · closed by you")
        #expect(BotActivityRows.rest(entry("ticket", "queued")) == " · Ticket")
        #expect(BotActivityRows.rest(entry("memory", "added") { $0.detail = "from #42 merged" }) == " · from #42 merged")
        #expect(BotActivityRows.rest(entry("memory", "kept")) == "")
    }

    @Test("a ticket's title leads with its number")
    func ticketTitle() {
        #expect(BotActivityRows.title(entry("ticket", "queued", title: "Fix flaky login test") { $0.number = 42 }) == "#42 Fix flaky login test")
        #expect(BotActivityRows.title(entry("ticket", "queued", title: "Fix") { $0.number = 0 }) == "Fix")
    }

    @Test("days are Today, Yesterday, a date this week, Last week, then dates, counted from Monday")
    func dayLabels() {
        let now = at(12, 2, 15)
        func label(_ month: Int, _ day: Int) -> String { BotActivityRows.dayLabel(at(month, day, 9), now: now, timeZone: utc) }
        #expect(label(12, 2) == "Today" && label(12, 1) == "Yesterday")
        #expect(BotActivityRows.dayLabel(at(12, 2, 23), now: at(12, 2, 1), timeZone: utc) == "Today")
        #expect(label(11, 30) == "Nov 30", "Monday Nov 30 starts this week, so it is named by its date")
        #expect(label(11, 29) == "Last week")
    }

    @Test("a day earlier this week is named by its date, and the week before reads Last week")
    func weekBoundaries() {
        let friday = at(12, 4, 15)
        #expect(BotActivityRows.dayLabel(at(12, 1, 9), now: friday, timeZone: utc) == "Dec 1")
        #expect(BotActivityRows.dayLabel(at(11, 30, 9), now: friday, timeZone: utc) == "Nov 30")
        #expect(BotActivityRows.dayLabel(at(11, 23, 9), now: friday, timeZone: utc) == "Last week")
        #expect(BotActivityRows.dayLabel(at(11, 22, 9), now: friday, timeZone: utc) == "Nov 22")
        #expect(BotActivityRows.dayLabel(at(12, 3, 9), now: friday, timeZone: utc) == "Yesterday")
    }

    @Test("a time is a clock for this week and a date for an earlier one")
    func times() {
        let now = at(12, 2, 15)
        #expect(BotActivityRows.when(at(12, 2, 9, 31), now: now, timeZone: utc) == "9:31")
        #expect(BotActivityRows.when(at(11, 30, 9), now: now, timeZone: utc) == "9:00")
        #expect(BotActivityRows.when(at(11, 29, 9), now: now, timeZone: utc) == "Nov 29")
    }

    @Test("entries group under their day, newest first, and Undo goes only to what the bot saved and can still be taken back")
    func groupsAndUndo() {
        let now = at(12, 2, 15)
        let mine = entry("memory", "added", at: at(12, 2, 11), title: "Remembered “a”") { $0.undo = "m1" }
        let owners = entry("memory", "kept", at: at(12, 2, 10), title: "Kept “b”") { $0.undo = "m2" }
        let stale = entry("memory", "added", at: at(12, 2, 9), title: "Remembered “c”") { $0.undo = "m3" }
        let old = entry("run", "done", at: at(12, 1, 9))
        let history = [
            MemoryEntry(id: "m1", factId: "a", change: "added", actor: "bot", text: "a", at: 0, undoable: true),
            MemoryEntry(id: "m2", factId: "b", change: "kept", actor: "owner", text: "b", at: 0, undoable: true),
            MemoryEntry(id: "m3", factId: "c", change: "added", actor: "bot", text: "c", at: 0, undoable: false),
        ]
        let groups = BotActivityRows.groups([mine, owners, stale, old], memory: BotMemory(botId: "ci", facts: [], history: history), now: now, timeZone: utc)
        #expect(groups.map(\.label) == ["Today", "Yesterday"])
        #expect(groups[0].rows.map(\.undo) == ["m1", nil, nil])
        #expect(BotActivityRows.groups([mine], memory: nil, now: now, timeZone: utc)[0].rows[0].undo == nil, "until the memory has loaded nothing offers Undo")
    }

    @Test("a run opens its session, and an Undo's toast names the fact in the title's quotes")
    func openAndFact() {
        let run = entry("run", "done", at: 1) { $0.agentId = "a-ci" }
        let rows = BotActivityRows.groups([run, entry("run", "done", at: 2) { $0.agentId = "" }, entry("memory", "added", at: 3) { $0.agentId = "x" }], memory: nil, now: 5, timeZone: utc)[0].rows
        #expect(rows.map(\.agentId) == ["a-ci", nil, nil])
        #expect(BotActivityRows.Row.quoted("Remembered “login.spec.ts is flaky”") == "login.spec.ts is flaky")
        #expect(BotActivityRows.Row.quoted("Woke on schedule") == "Woke on schedule")
    }
}
