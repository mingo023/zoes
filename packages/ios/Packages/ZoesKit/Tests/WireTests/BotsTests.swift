import Foundation
import Testing
@testable import Wire

private func frame(_ json: String) throws -> ServerFrame {
    try ServerFrame.decode(Data(json.utf8))
}

@Suite("Bots")
struct BotsTests {
    /// A bot with every field decodes, and encodes back to the same JSON (paused stays a present true, the rest absent when unset).
    @Test("a bot list decodes every field and encodes back to the same JSON")
    func botList() throws {
        let json = #"{"type":"bot.list","bots":[{"id":"bot-1","name":"Tech Lead","project":"/Users/me/dev/pocket","template":"software-house","model":"opus","effort":"high","access":"full","githubIdentity":"app","paused":true,"terminalId":"t1","createdAt":1},{"id":"bot-2","name":"Scout","access":"ask","createdAt":2}]}"#
        let decoded = try frame(json)
        guard case .botList(let list) = decoded.message else {
            Issue.record("not a bot list: \(decoded.message)")
            return
        }
        #expect(list.bots.map(\.name) == ["Tech Lead", "Scout"])
        #expect(list.bots[0].paused == true)
        #expect(list.bots[1].project == nil)
        #expect(try Golden.json(decoded.encoded()) == Golden.json(Data(json.utf8)))
    }

    /// A group keeps its members in order and its (possibly empty) GitHub identity.
    @Test("a group list decodes its members in order")
    func groupList() throws {
        let json = #"{"type":"group.list","groups":[{"id":"team-a1b2c3","name":"Software house","project":"/Users/me/dev/pocket","template":"software-house","leadBotId":"bot-1","githubIdentity":"","members":["bot-1","bot-2"],"createdAt":1}]}"#
        let decoded = try frame(json)
        guard case .groupList(let list) = decoded.message else {
            Issue.record("not a group list: \(decoded.message)")
            return
        }
        #expect(list.groups[0].members == ["bot-1", "bot-2"])
        #expect(list.groups[0].leadBotId == "bot-1")
        #expect(try Golden.json(decoded.encoded()) == Golden.json(Data(json.utf8)))
    }

    /// A request a member asked, shown on its chain root, says which session and bot asked.
    @Test("a permission request shown on the chain root carries the member that asked")
    func permissionFrom() throws {
        let json = #"{"type":"permission.request","request":{"requestId":"r1","agentId":"a1","toolName":"Bash","detail":{"kind":"shell","command":"rm x","description":"remove"},"feedback":true,"fromAgentId":"a2","fromBot":"Tech Lead"}}"#
        guard case .permissionRequest(let ask) = try frame(json).message else {
            Issue.record("not a permission request")
            return
        }
        #expect(ask.request.fromAgentId == "a2")
        #expect(ask.request.fromBot == "Tech Lead")
    }

    @Test("the bots.v2 cap is pocketd's string")
    func cap() {
        #expect(Caps.botsV2 == "bots.v2")
    }
}
