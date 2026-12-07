import Domain
import Testing
import Wire
@testable import Stores

private func bot(_ id: String, _ name: String, terminal: String? = nil, avatar: String? = nil) -> BotInfo {
    BotInfo(id: id, name: name, access: "ask", terminalId: terminal, avatar: avatar, createdAt: 0)
}

private func session(_ id: String, terminal: String, _ status: AgentStatus, updated: Int = 0) -> AgentSummary {
    AgentSummary(id: id, terminalId: terminal, title: id, cwd: "/w", provider: "claude", status: status, attached: true, epoch: 1, maxSeq: 0,
                 createdAt: 0, updatedAt: updated)
}

@Suite("Bot listing")
struct BotListingTests {
    private let here = BotListing.Source(
        mac: "mbp", host: "MacBook Pro", bots: [bot("ci", "CI Watch", terminal: "t-ci", avatar: "face:mascot:sage")],
        sessions: [session("ci-home", terminal: "t-ci", .done, updated: 1_000_000)])
    private let other = BotListing.Source(
        mac: "p1", host: "p1", bots: [bot("dep", "Dep Review", terminal: "t-dep", avatar: "face:dots:plum"), bot("rel", "Release Notes")],
        sessions: [session("dep-home", terminal: "t-dep", .needsYou)])

    @Test("this Mac's bots come first and each other Mac's after, with the face from its avatar")
    func sections() {
        let built = BotListing.build(here: here, others: [other], now: 1_540_000)
        #expect(built.here.map(\.name) == ["CI Watch"])
        #expect(built.others.map(\.name) == ["Dep Review", "Release Notes"])
        #expect(built.here[0].face == BotFace(eyes: .mascot, tone: .sage))
        #expect(built.others[0].face == BotFace(eyes: .dots, tone: .plum))
        #expect(built.here[0].homeAgentId == "ci-home" && built.others[1].homeAgentId == nil)
        #expect(Set(built.here.map(\.id)).isDisjoint(with: built.others.map(\.id)))
    }

    @Test("only a bot waiting on you reads unseen, and the count spans every Mac")
    func unseen() {
        let built = BotListing.build(here: here, others: [other], now: 1_540_000)
        #expect(built.here.map(\.unseen) == [false] && built.others.map(\.unseen) == [true, false])
        #expect(built.waiting == 1)
        #expect(BotListing.waiting([here, other], now: 1_540_000) == 1)
        #expect(BotListing.waiting([here], now: 1_540_000) == 0)
    }

    @Test("a bot on another Mac names it before its line")
    func lead() {
        let built = BotListing.build(here: here, others: [other], now: 0)
        #expect(BotListing.lead(built.others[0], here: false) == "On p1 · ")
        #expect(BotListing.lead(built.here[0], here: true) == "")
    }

    @Test("Options says how many bots need you, one at a time")
    func needsYou() {
        #expect(BotListing.needsYou(0) == nil)
        #expect(BotListing.needsYou(1) == "1 needs you")
        #expect(BotListing.needsYou(3) == "3 need you")
    }

    @Test("a quiet bot's line carries the next time of its Mac's wake for it")
    func quietLine() {
        let now = 1_540_000 + 90 * 60_000
        let wake = Automation(
            id: "w", name: "w", prompt: "", provider: .claude, folder: "/w", schedule: .days([5], time: "16:00"), enabled: true,
            nextRunAt: now + 60 * 60_000, botId: "ci")
        var source = here
        source.automations = [wake]
        let row = BotListing.build(here: source, others: [], now: now).here[0]
        #expect(row.line.word == "Quiet" && row.line.rest.hasPrefix(" · next "))
        #expect(BotListing.build(here: here, others: [], now: now).here[0].line.word == "Finished")
    }
}
