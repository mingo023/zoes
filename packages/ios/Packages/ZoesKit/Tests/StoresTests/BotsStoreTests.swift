import Testing
import Wire
@testable import Stores

private func bot(_ id: String, terminal: String? = nil) -> BotInfo { BotInfo(id: id, name: id, access: "ask", terminalId: terminal, createdAt: 0) }

private func ticket(_ id: String, agent: String?, by name: String?) -> Ticket {
    Ticket(id: id, title: id, prompt: "", provider: .claude, folder: "/w", state: "working", order: 0, agentId: agent, createdAt: 0, changedAt: 0, filedByName: name)
}

@Suite("Bots store")
@MainActor
struct BotsStoreTests {
    @Test("the list says whether it has arrived, so none isn't confused with not yet")
    func listed() {
        let s = BotsStore()
        #expect(!s.listed && s.bots.isEmpty)
        #expect(s.apply(.botList(BotList(bots: []))))
        #expect(s.listed)
        #expect(!s.apply(.botList(BotList(bots: []))), "the same list changes nothing")
        #expect(s.apply(.botList(BotList(bots: [bot("ci", terminal: "t-ci")]))))
        #expect(s.bot("ci")?.terminalId == "t-ci" && s.bot(terminal: "t-ci")?.id == "ci" && s.bot(terminal: "") == nil)
    }

    @Test("a bot's memory is kept by its id, and a push replaces it")
    func memory() {
        let s = BotsStore()
        let first = BotMemory(botId: "ci", facts: [], history: [])
        #expect(s.apply(.botMemory(first)))
        #expect(!s.apply(.botMemory(first)))
        let fact = MemoryFact(id: "f", text: "t", state: "new", source: MemorySource(kind: "run", label: ""), createdAt: 1, changedAt: 1)
        #expect(s.apply(.botMemory(BotMemory(botId: "ci", facts: [fact], history: []))))
        #expect(s.memory["ci"]?.facts.count == 1 && s.memory["dep"] == nil)
    }

    @Test("a bot's activity is kept by its id, and a push replaces it")
    func activity() {
        let s = BotsStore()
        let entry = ActivityEntry(id: "run:1", kind: "run", at: 1, title: "Woke on schedule", state: "done")
        let first = BotActivity(botId: "ci", entries: [])
        #expect(s.apply(.botActivity(first)))
        #expect(!s.apply(.botActivity(first)))
        #expect(s.apply(.botActivity(BotActivity(botId: "ci", entries: [entry]))))
        #expect(s.activity["ci"]?.entries == [entry] && s.activity["dep"] == nil)
    }

    @Test("the board tells which bot filed the ticket an agent works on")
    func filedBy() {
        let s = BotsStore()
        let board = Board(tickets: [ticket("t1", agent: "a1", by: "CI Watch"), ticket("t2", agent: "a2", by: nil), ticket("t3", agent: nil, by: "CI Watch")], limit: 4)
        #expect(s.apply(.board(board)))
        #expect(s.filedBy == ["a1": "CI Watch"])
        #expect(!s.apply(.board(board)))
    }

    @Test("reading a file with no connection is offline")
    func fileOffline() async {
        await #expect(throws: (any Error).self) { try await BotsStore().readFile("ci", path: "SOUL.md") }
        await #expect(throws: (any Error).self) { try await BotsStore().loadActivity("ci") }
    }

    @Test("a request with no connection is offline")
    func offline() async {
        await #expect(throws: (any Error).self) { try await BotsStore().undo("ci", entryId: "m1") }
    }
}
