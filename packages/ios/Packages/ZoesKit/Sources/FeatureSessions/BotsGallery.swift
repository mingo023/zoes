import DesignSystem
import Domain
import Fixtures
import Foundation
import Stores
import SwiftUI
import Wire

/// The bots screens over fixture Macs: the list in each of its states, and a bot's Memory with a fact just removed, its
/// Activity, Wakes and Soul.
public enum BotsGallery {
    @MainActor public static var scenes: [GalleryScene] {
        var scenes = [false, true].map { dark in
            GalleryScene(dark ? "bots-list-dark" : "bots-list", dark: dark) { list(Self.macs) }
        }
        scenes += [
            GalleryScene("bots-empty") { list(Self.macs(bots: [])) },
            GalleryScene("bots-loading") { list(Self.macs(listed: false)) },
            GalleryScene("bots-error") { list(Self.macs(listed: false, dropped: true)) },
        ]
        scenes += [false, true].map { dark in
            GalleryScene(dark ? "bots-memory-dark" : "bots-memory", dark: dark) { memory(Self.macs) }
        }
        scenes += [false, true].map { dark in
            GalleryScene(dark ? "bots-activity-dark" : "bots-activity", dark: dark) { activity(Self.macs) }
        }
        scenes += [
            GalleryScene("bots-wakes") { wakes(Self.macs) },
            GalleryScene("bots-soul") { soulScene(Self.macs) },
        ]
        return scenes
    }

    @MainActor
    private static func list(_ macs: [HostModel]) -> AnyView {
        AnyView(NavigationStack { BotsView(host: macs[0], mac: Sample.mac) }.environment(\.pairedHosts, macs).screenBackground())
    }

    @MainActor
    private static func memory(_ macs: [HostModel]) -> AnyView {
        let host = macs[0]
        let sections = BotMemoryRows.sections(host.bots.memory["ci"]!, now: ms(0))
        let undos = MemoryUndos(grace: .seconds(3600)) { _ in }
        if let row = sections.new.last { undos.remove(row) }
        let removed = BotMemoryRows.removedNote("login.spec.ts is flaky: about 1 run in 6 on main")
        return AnyView(
            NavigationStack { BotMemoryView(host: host, botId: "ci", undos: undos, toast: Toast(removed, lasts: nil, actionTitle: "Undo") {}) }
                .environment(\.pairedHosts, macs).screenBackground())
    }

    @MainActor
    private static func activity(_ macs: [HostModel]) -> AnyView {
        AnyView(NavigationStack { BotActivityView(host: macs[0], mac: Sample.mac, botId: "ci") }.environment(\.pairedHosts, macs).screenBackground())
    }

    @MainActor
    private static func wakes(_ macs: [HostModel]) -> AnyView {
        AnyView(NavigationStack { BotWakesView(host: macs[0], botId: "ci") }.environment(\.pairedHosts, macs).screenBackground())
    }

    @MainActor
    private static func soulScene(_ macs: [HostModel]) -> AnyView {
        AnyView(NavigationStack { BotSoulView(host: macs[0], botId: "ci", soul: soul) }.environment(\.pairedHosts, macs).screenBackground())
    }

    private static let soul = """
        # CI Watch

        ## Job
        Check failed CI on main in zoes every weekday at 9:00. Sort each failure: flaky or broken.

        ## Do
        - Flaky: one ticket per test, or add to the open one.
        - Broken: tell me which PR broke it; tag the owner.

        ## Never
        Write to a project yourself. Merge. Skip tests.

        ## When a ticket I filed merges
        Check main is green, and remember the fix.
        """

    private static func ms(_ minutesAgo: Int) -> Int { Int(Date().timeIntervalSince1970 * 1000) - minutesAgo * 60_000 }

    private static func nextAt(hour: Int, weekday: Int? = nil) -> Int {
        let parts = DateComponents(hour: hour, minute: 0, weekday: weekday)
        let next = Calendar.current.nextDate(after: Date(), matching: parts, matchingPolicy: .nextTime) ?? Date()
        return Int(next.timeIntervalSince1970 * 1000)
    }

    private static func wake(_ id: String, bot: String, _ name: String, _ schedule: Schedule, on: Bool = true, next: Int? = nil) -> Automation {
        Automation(id: id, name: name, prompt: "", provider: .claude, folder: "/Users/mingo/zoes", schedule: schedule, enabled: on, nextRunAt: next, botId: bot)
    }

    private static func entry(_ kind: String, _ id: String, _ title: String, _ state: String, minutesAgo: Int, detail: String? = nil,
                              number: Int64? = nil, status: String? = nil, trigger: String? = nil, seconds: Int64? = nil, agentId: String? = nil,
                              undo: String? = nil) -> ActivityEntry {
        let at = Int64(ms(minutesAgo))
        return ActivityEntry(id: "\(kind):\(id)", kind: kind, at: at, title: title, state: state, detail: detail, number: number, status: status,
                             trigger: trigger, agentId: agentId, endedAt: seconds.map { at + $0 * 1000 }, undo: undo)
    }

    private static func bot(_ id: String, _ name: String, face: BotFace, terminal: String? = nil, codeWork: String? = nil) -> BotInfo {
        BotInfo(id: id, name: name, project: codeWork == nil ? nil : "/Users/mingo/zoes", access: "ask", terminalId: terminal, avatar: face.avatar, createdAt: 0,
                codeWork: codeWork, openAtOnce: codeWork == nil ? nil : 3)
    }

    private static func home(_ id: String, terminal: String, _ status: AgentStatus, minutesAgo: Int) -> AgentSummary {
        AgentSummary(id: id, terminalId: terminal, title: "Home chat", cwd: "/Users/mingo/.zoes/bots", provider: "claude", status: status, attached: true,
                     epoch: 1, maxSeq: 0, createdAt: ms(minutesAgo + 60), updatedAt: ms(minutesAgo))
    }

    /// This Mac, with the two others the design lists.
    @MainActor
    static var macs: [HostModel] { macs() }

    @MainActor
    static func macs(bots: [BotInfo]? = nil, listed: Bool = true, dropped: Bool = false) -> [HostModel] {
        func hello(_ id: String, _ name: String) -> HelloOk { HelloOk(serverId: id, hostname: name, protocolVersion: 3, caps: Caps.phone, protocol: .phone, scopes: Sample.hello.scopes) }
        func fact(_ id: String, _ text: String, _ state: String, _ kind: String, _ label: String, minutesAgo: Int, days: Int = 0) -> MemoryFact {
            let at = Int64(ms(minutesAgo) - days * 86_400_000)
            return MemoryFact(id: id, text: text, state: state, source: MemorySource(kind: kind, label: label), createdAt: at, changedAt: at)
        }
        let memory = BotMemory(
            botId: "ci",
            facts: [
                fact("f1", "login.spec.ts was fixed by PR #418 — flag it if it fails again", "new", "ticket", "#42 merged", minutesAgo: 3),
                fact("f2", "login.spec.ts is flaky: about 1 run in 6 on main", "new", "run", "run today 9:00", minutesAgo: 9),
                fact("f3", "Never merge without asking", "kept", "chat", "home chat", minutesAgo: 10, days: 9),
                fact("f4", "Flaky test list lives in docs/flaky.md", "kept", "run", "run Nov 27 9:00", minutesAgo: 10, days: 10),
                fact("f5", "Times in Vietnam time (UTC+7)", "kept", "chat", "home chat", minutesAgo: 10, days: 17),
            ],
            history: ["f1", "f2"].map { MemoryEntry(id: "m-\($0)", factId: $0, change: "added", actor: "bot", text: "", at: 0, undoable: true) })
        let activity = BotActivity(botId: "ci", entries: [
            entry("memory", "m-f1", "Remembered “login.spec.ts was fixed by PR #418 — flag it if it fails again”", "added", minutesAgo: 3,
                  detail: "from #42 merged", undo: "m-f1"),
            entry("run", "r2", "Woke because #42 merged: main is green again", "done", minutesAgo: 5, trigger: "ticket", seconds: 48, agentId: "a-ci"),
            entry("ticket", "t42", "Fix flaky login test", "live", minutesAgo: 14, number: 42, status: "idle"),
            entry("handoff", "h1", "Asked Dep Review whether Renovate PR #417 touched login", "answered", minutesAgo: 25, detail: "only devDependencies changed"),
            entry("run", "r1", "Main was green, nothing to file", "quiet", minutesAgo: 60 * 26, trigger: "schedule", seconds: 31),
            entry("run", "r0", "Couldn’t read CI: gh isn’t signed in on This Mac", "failed", minutesAgo: 60 * 27, trigger: "schedule", seconds: 4),
        ])
        let here = HostModel.offline(
            hello: Sample.hello,
            messages: (listed ? [.botList(BotList(bots: bots ?? [bot("ci", "CI Watch", face: BotFace(eyes: .mascot, tone: .sage), terminal: "t-ci", codeWork: "queued")]))] : [])
                + [.agentList(AgentList(agents: [home("a-ci", terminal: "t-ci", .done, minutesAgo: 9)])), .botMemory(memory), .botActivity(activity),
                   .automations(Automations(
                       automations: [
                           wake("w1", bot: "ci", "Weekdays at 09:00", .days([1, 2, 3, 4, 5], time: "09:00"), next: nextAt(hour: 9)),
                           wake("w2", bot: "ci", "Webhook", .webhook, on: false),
                       ],
                       runs: [Run(id: "r1", automationId: "w1", status: .succeeded, trigger: "schedule", startedAt: ms(60 * 26))]))],
            droppedFor: dropped ? 60 : nil)
        guard bots == nil, listed else { return [here] }
        let p1 = HostModel.offline(
            hello: hello("p1", "p1"),
            messages: [.botList(BotList(bots: [bot("dep", "Dep Review", face: BotFace(eyes: .dots, tone: .plum), terminal: "t-dep")])),
                       .agentList(AgentList(agents: [home("a-dep", terminal: "t-dep", .needsYou, minutesAgo: 2)]))])
        let mi = HostModel.offline(
            hello: hello("mi", "mi"),
            messages: [.botList(BotList(bots: [bot("rel", "Release Notes", face: BotFace(eyes: .sleepy, tone: .ochre), terminal: "t-rel")])),
                       .agentList(AgentList(agents: [home("a-rel", terminal: "t-rel", .done, minutesAgo: 26 * 60)])),
                       .automations(Automations(automations: [wake("w3", bot: "rel", "Fridays at 16:00", .days([5], time: "16:00"), next: nextAt(hour: 16, weekday: 6))], runs: []))])
        return [here, p1, mi]
    }
}
