import Foundation
import Testing
@testable import Wire

@Suite("Bot tasks v2")
struct WorkTasksTests {
    private func server(_ name: String) throws -> ServerMessage {
        try ServerFrame.decode(Golden.data("server", name)).message
    }

    @Test("a list carries its rows in pocketd's order, the counts, the hosts and the next cursor")
    func list() throws {
        guard case .workList(let list) = try server("bottask_list.json") else {
            Issue.record("not a task list")
            return
        }
        #expect(list.rows.map(\.taskId) == ["bt_3", "bt_1", "bt_4", "bt_5"])
        #expect(list.rows[2].queue?.of == 3)
        #expect(list.rows[3].quiet && list.rows[3].copy)
        #expect(list.hosts.map(\.state) == ["offline", "outdated"])
        #expect(list.cursor == "c2")
    }

    @Test("a task's page says what it allows and how each check was made")
    func page() throws {
        guard case .workTask(let task) = try server("bottask_get.json") else {
            Issue.record("not a task page")
            return
        }
        #expect(task.actions.contains("merge"))
        #expect(task.handin?.checks.map(\.source) == ["seen", ""])
        #expect(task.runs[1].usage == nil)
    }

    @Test("a sparse page has no hand-in and offers nothing")
    func sparse() throws {
        guard case .workTask(let task) = try server("bottask_get_sparse.json") else {
            Issue.record("not a task page")
            return
        }
        #expect(task.handin == nil && task.actions.isEmpty && task.copy)
    }

    @Test("a row in a state this build doesn't know still decodes")
    func unknownState() throws {
        let raw = #"{"type":"bottask.done","id":"1","botId":"b","taskId":"t","row":{"botId":"b","taskId":"t","title":"x","state":"parked","reason":"later","reasonText":"","reasonBranch":"","stateAt":1,"createdAt":1,"origin":"owner","originName":"","project":"","projectName":"","round":1,"preview":"","changedSince":false,"quiet":false,"host":"","copy":false}}"#
        guard case .workDone(let done) = try ServerFrame.decode(Data(raw.utf8)).message else {
            Issue.record("not a done")
            return
        }
        #expect(done.row?.state == "parked")
    }

    @Test("moving a task last sends an empty before")
    func moveLast() throws {
        let decoded = try ClientFrame.decode(Golden.data("client", "bottask_move_last.json"))
        guard case .workMove(let move) = decoded.message else {
            Issue.record("not a move")
            return
        }
        #expect(move.before == "")
    }
}
