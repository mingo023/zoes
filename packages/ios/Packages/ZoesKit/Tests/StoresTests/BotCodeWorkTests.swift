import Testing
import Wire
@testable import Stores

@Suite("Bot code work")
struct BotCodeWorkTests {
    private func bot(_ work: String?, project: String? = "/Users/mingo/zoes", open: Int? = 3) -> BotInfo {
        BotInfo(id: "ci", name: "CI Watch", project: project, access: "ask", createdAt: 0, codeWork: work, openAtOnce: open)
    }

    @Test("a bot that files tickets says where they land, its project and how many it keeps open")
    func files() {
        let rows = BotCodeWork.rows(bot("queued"))!
        #expect(rows.map(\.0) == ["New tickets land in", "Project", "Open at once"])
        #expect(rows.map(\.1) == ["Queued", "zoes", "At most 3"])
        #expect(BotCodeWork.rows(bot("todo"))![0].1 == "To do")
    }

    @Test("a bot that never changes code says only that, and one the list says nothing of has no card")
    func never() {
        #expect(BotCodeWork.rows(bot("never"))!.map(\.1) == ["Never"])
        #expect(BotCodeWork.rows(bot(nil)) == nil)
    }
}
