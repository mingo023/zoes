import Domain
import Testing
import Wire
@testable import Stores

private let minute = 60_000

private func bot(_ id: String = "bot_ci", terminal: String? = "t-home", paused: Bool? = nil) -> BotInfo {
    BotInfo(id: id, name: "CI Watch", access: "ask", paused: paused, terminalId: terminal, createdAt: 0)
}

private func session(_ id: String, _ status: AgentStatus, updated: Int = 0, terminal: String? = nil, failed: Bool? = nil) -> AgentSummary {
    AgentSummary(id: id, terminalId: terminal ?? "t-\(id)", title: id, cwd: "/w", provider: "claude", status: status, failed: failed, attached: true,
                 epoch: 1, maxSeq: 0, createdAt: 0, updatedAt: updated)
}

private func home(_ status: AgentStatus, updated: Int = 0, failed: Bool? = nil) -> AgentSummary {
    session("home", status, updated: updated, terminal: "t-home", failed: failed)
}

@Suite("Bot status line")
struct BotStatusTests {
    @Test("a paused bot says paused whatever its runs do")
    func paused() {
        let line = BotStatus.line(bot(paused: true), in: [home(.working)], asking: ["home"], now: 0)
        #expect(line.word == "Paused" && line.tone == .paused && line.light == .off)
    }

    @Test("an ask in a worker it delegated is waiting on you")
    func delegatedAsk() {
        var worker = session("w1", .working)
        (worker.parent, worker.relationship) = ("home", "subagent")
        let line = BotStatus.line(bot(), in: [home(.working), worker], asking: ["w1"], now: 0)
        #expect(line.word == "Waiting on you" && line.light == .waiting && line.waiting)
    }

    @Test("a session that needs you counts without an ask open")
    func needsYouStatus() {
        #expect(BotStatus.line(bot(), in: [home(.needsYou)], asking: [], now: 0).waiting)
    }

    @Test("a run at work says working with the antenna lit")
    func working() {
        var run = session("run", .working)
        run.bot = Bot(role: "", name: "CI Watch", botId: "bot_ci")
        let line = BotStatus.line(bot(), in: [home(.idle), run], asking: [], now: 0)
        #expect(line.word == "Working" && line.light == .working)
    }

    @Test("a finished run says how long ago")
    func finished() {
        let now = 1_000 * minute
        func at(_ updated: Int) -> BotStatus.Line { BotStatus.line(bot(), in: [home(.done, updated: updated)], asking: [], now: now) }
        #expect(at(now).rest == " just now")
        #expect(at(now - 9 * minute).rest == " 9m ago")
        #expect(at(now - 120 * minute).rest == " 2h ago")
        #expect(at(now - 25 * 60 * minute).word == "Finished")
        #expect(at(now - 25 * 60 * minute).rest == " 1d ago")
    }

    @Test("a failed last run lights the antenna red and a bot that never ran is idle")
    func failedAndIdle() {
        #expect(BotStatus.line(bot(), in: [home(.done, updated: 5, failed: true)], asking: [], now: 10).light == .failed)
        #expect(BotStatus.line(bot(), in: [session("other", .working)], asking: [], now: 10).word == "Idle")
    }

    @Test("a bot with no home chat yet has none to open")
    func noHome() {
        #expect(BotStatus.home(of: bot(terminal: nil), in: [home(.idle)]) == nil)
        #expect(BotStatus.home(of: bot(terminal: ""), in: [home(.idle)]) == nil)
        #expect(BotStatus.home(of: bot(), in: [home(.idle)])?.id == "home")
    }

    @Test("a bot nothing runs for, with a wake coming, says when it wakes next, once its finish is over an hour old")
    func quiet() {
        let now = 10_000 * minute
        let next = now + 3 * 60 * minute
        func line(_ list: [AgentSummary], next: Int? = next) -> BotStatus.Line { BotStatus.line(bot(), in: list, asking: [], nextWake: next, now: now) }
        let quiet = line([home(.done, updated: now - 61 * minute)])
        #expect(quiet.word == "Quiet" && quiet.tone == .quiet && quiet.light == .off)
        #expect(quiet.rest == " · next " + TimeText.when(ms: next, now: now))
        #expect(line([home(.done, updated: now - 9 * minute)]).word == "Finished", "a fresh finish stays news")
        #expect(line([home(.done, updated: now - 61 * minute)], next: nil).word == "Finished", "no wake coming, nothing to say")
        #expect(line([]).word == "Quiet", "a bot that never ran with a wake coming is quiet rather than idle")
        #expect(line([], next: nil).word == "Idle")
        #expect(line([home(.done, updated: now - 61 * minute, failed: true)]).word == "Failed", "a failure outranks quiet")
        #expect(line([home(.working)]).word == "Working")
    }

    @Test("the next wake is the soonest enabled one of the bot still to come")
    func nextWake() {
        func wake(_ id: String, bot: String?, on: Bool = true, next: Int?) -> Automation {
            Automation(id: id, name: id, prompt: "", provider: .claude, folder: "/w", schedule: .webhook, enabled: on, nextRunAt: next, botId: bot)
        }
        let autos = [
            wake("late", bot: "bot_ci", next: 900), wake("soon", bot: "bot_ci", next: 500), wake("past", bot: "bot_ci", next: 50),
            wake("off", bot: "bot_ci", on: false, next: 200), wake("other", bot: "bot_dep", next: 150), wake("none", bot: "bot_ci", next: nil),
            wake("plain", bot: nil, next: 120),
        ]
        #expect(BotStatus.nextWake(of: bot(), in: autos, now: 100) == 500)
        #expect(BotStatus.nextWake(of: bot(), in: [], now: 100) == nil)
    }
}
