import Foundation
import Testing
import Wire
@testable import Stores

private let utc = TimeZone(secondsFromGMT: 0)!

private func ms(_ day: Int, _ hour: Int, _ minute: Int = 0) -> Int {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = utc
    let date = calendar.date(from: DateComponents(year: 2026, month: 12, day: day, hour: hour, minute: minute))!
    return Int(date.timeIntervalSince1970 * 1000)
}

private func fact(_ id: String, _ state: String, created: Int, changed: Int? = nil, label: String = "run Dec 1 9:00") -> MemoryFact {
    MemoryFact(id: id, text: "fact \(id)", state: state, source: MemorySource(kind: "run", label: label), createdAt: Int64(created),
               changedAt: Int64(changed ?? created))
}

private func entry(_ id: String, _ factId: String, actor: String = "bot", change: String = "added", undoable: Bool = true) -> MemoryEntry {
    MemoryEntry(id: id, factId: factId, change: change, actor: actor, text: "fact \(factId)", at: 0, undoable: undoable)
}

@Suite("Bot memory rows")
struct BotMemoryRowsTests {
    @Test("new facts sit newest first, kept ones by their latest change, and archived ones aren't shown")
    func sections() {
        let facts = [
            fact("a", "new", created: 1, changed: 9), fact("b", "kept", created: 2, changed: 3), fact("c", "new", created: 5),
            fact("d", "kept", created: 1, changed: 8), fact("e", "archived", created: 1),
        ]
        let s = BotMemoryRows.sections(BotMemory(botId: "ci", facts: facts, history: []), now: 0, timeZone: utc)
        #expect(s.new.map(\.id) == ["c", "a"])
        #expect(s.kept.map(\.id) == ["d", "b"])
    }

    @Test("a new fact from today reads as its time and any other as its date, after where it came from")
    func when() {
        let now = ms(2, 12)
        #expect(BotMemoryRows.meta(fact("a", "new", created: ms(2, 9)), now: now, timeZone: utc) == "from run Dec 1 9:00 · 09:00")
        #expect(BotMemoryRows.meta(fact("a", "new", created: ms(1, 9)), now: now, timeZone: utc) == "from run Dec 1 9:00 · Dec 1")
        #expect(BotMemoryRows.meta(fact("a", "kept", created: ms(2, 9), changed: ms(2, 10)), now: now, timeZone: utc) == "from run Dec 1 9:00 · Dec 2")
    }

    @Test("a source without a label falls back to its kind")
    func source() {
        #expect(BotMemoryRows.source(MemorySource(kind: "chat", label: "")) == "from chat")
        #expect(BotMemoryRows.source(MemorySource(kind: "owner", label: "")) == "from you")
        #expect(BotMemoryRows.source(MemorySource(kind: "ticket", label: "#42 merged")) == "from #42 merged")
    }

    @Test("Undo is offered only for the latest change when a bot made it")
    func undoable() {
        let history = [
            entry("m1", "a"), entry("m2", "b", actor: "owner", change: "kept"), entry("m3", "c", undoable: false), entry("m4", "d", change: "edited"),
        ]
        func undo(_ id: String) -> String? { BotMemoryRows.undoable(fact(id, "new", created: 0), in: history)?.id }
        #expect(undo("a") == "m1")
        #expect(undo("b") == nil, "the owner's own keep isn't the phone's to undo")
        #expect(undo("c") == nil, "an older change can't be taken back")
        #expect(undo("d") == "m4")
        #expect(undo("zz") == nil)
    }

    @Test("a removed row stays in place and stops counting")
    func removed() {
        let memory = BotMemory(botId: "ci", facts: [fact("a", "new", created: 2), fact("b", "new", created: 1)], history: [entry("m1", "a"), entry("m2", "b")])
        let s = BotMemoryRows.sections(memory, removed: ["a"], now: 0, timeZone: utc)
        #expect(s.new.map(\.removed) == [true, false])
        #expect(s.newCount == 1)
        #expect(s.new[0].undo?.id == "m1")
    }

    @Test("the toast quotes the start of the fact")
    func note() {
        #expect(BotMemoryRows.removedNote("Never merge") == "Removed “Never merge”")
        #expect(BotMemoryRows.removedNote("login.spec.ts is flaky: about 1 run in 6 on main") == "Removed “login.spec.ts is flaky…”")
    }
}
