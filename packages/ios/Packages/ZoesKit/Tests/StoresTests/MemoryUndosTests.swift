import Testing
import Wire
@testable import Stores

private func row(_ id: String = "a", undo: String? = "m1") -> BotMemoryRows.Row {
    BotMemoryRows.Row(
        fact: MemoryFact(id: id, text: "fact \(id)", state: "new", source: MemorySource(kind: "run", label: ""), createdAt: 0, changedAt: 0),
        meta: "", undo: undo.map { MemoryEntry(id: $0, factId: id, change: "added", actor: "bot", text: "", at: 0, undoable: true) }, removed: false)
}

@MainActor
private final class Sent {
    var entries: [String] = []
    var fails = false
}

@Suite("Memory undos")
@MainActor
struct MemoryUndosTests {
    private func undos(_ sent: Sent, grace: Duration = .milliseconds(30)) -> MemoryUndos {
        MemoryUndos(grace: grace) { entry in
            if sent.fails { throw DaemonFailure() }
            sent.entries.append(entry)
        }
    }

    @Test("an Undo marks the row removed at once and sends only after the grace")
    func sendsAfterGrace() async throws {
        let sent = Sent()
        let u = undos(sent)
        u.remove(row())
        #expect(u.ids == ["a"] && sent.entries.isEmpty)
        await eventually { !sent.entries.isEmpty }
        #expect(sent.entries == ["m1"])
    }

    @Test("an Undo keyed by any row id, as the Activity screen's, sends its entry after the grace")
    func byId() async throws {
        let sent = Sent()
        let u = undos(sent)
        u.remove(id: "memory:m1", entryId: "m1", text: "fact")
        u.remove(id: "memory:m1", entryId: "m1", text: "fact")
        #expect(u.ids == ["memory:m1"])
        await eventually { !sent.entries.isEmpty }
        #expect(sent.entries == ["m1"])
    }

    @Test("the toast's Undo brings the row back and sends nothing")
    func restore() async throws {
        let sent = Sent()
        let u = undos(sent)
        u.remove(row())
        u.restore("a")
        #expect(u.ids.isEmpty)
        try await Task.sleep(for: .milliseconds(200))
        #expect(sent.entries.isEmpty)
    }

    @Test("leaving the screen sends what is waiting now, once")
    func flush() async throws {
        let sent = Sent()
        let u = undos(sent, grace: .seconds(30))
        u.remove(row("a", undo: "m1"))
        u.remove(row("b", undo: "m2"))
        u.flush()
        u.flush()
        await eventually { sent.entries.count >= 2 }
        try await Task.sleep(for: .milliseconds(50))
        #expect(sent.entries.sorted() == ["m1", "m2"])
    }

    @Test("a row with no change to take back isn't removed")
    func nothingToUndo() {
        let u = undos(Sent())
        u.remove(row(undo: nil))
        #expect(u.ids.isEmpty)
    }

    @Test("an Undo pocketd refuses puts the row back and says so")
    func refused() async throws {
        let sent = Sent()
        sent.fails = true
        let u = undos(sent)
        u.remove(row())
        await eventually { u.failure != nil }
        #expect(u.ids.isEmpty)
        #expect(u.failure == "Couldn't undo “fact a”. It's still saved.")
    }
}

private struct DaemonFailure: Error {}

/// Waits for `done`, up to two seconds, so a busy machine slows the test rather than failing it.
@MainActor
private func eventually(_ done: () -> Bool) async {
    for _ in 0..<200 where !done() { try? await Task.sleep(for: .milliseconds(10)) }
}
