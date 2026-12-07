import DesignSystem
import Domain
import Fixtures
import Foundation
import Stores
import SwiftUI
import Wire

/// The bots screens over fixture Macs: the list in each of its states, and a bot's Memory with a fact just removed.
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

    private static func ms(_ minutesAgo: Int) -> Int { Int(Date().timeIntervalSince1970 * 1000) - minutesAgo * 60_000 }

    private static func bot(_ id: String, _ name: String, face: BotFace, terminal: String? = nil) -> BotInfo {
        BotInfo(id: id, name: name, access: "ask", terminalId: terminal, avatar: face.avatar, createdAt: 0)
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
        let here = HostModel.offline(
            hello: Sample.hello,
            messages: (listed ? [.botList(BotList(bots: bots ?? [bot("ci", "CI Watch", face: BotFace(eyes: .mascot, tone: .sage), terminal: "t-ci")]))] : [])
                + [.agentList(AgentList(agents: [home("a-ci", terminal: "t-ci", .done, minutesAgo: 9)])), .botMemory(memory)],
            droppedFor: dropped ? 60 : nil)
        guard bots == nil, listed else { return [here] }
        let p1 = HostModel.offline(
            hello: hello("p1", "p1"),
            messages: [.botList(BotList(bots: [bot("dep", "Dep Review", face: BotFace(eyes: .dots, tone: .plum), terminal: "t-dep")])),
                       .agentList(AgentList(agents: [home("a-dep", terminal: "t-dep", .needsYou, minutesAgo: 2)]))])
        let mi = HostModel.offline(
            hello: hello("mi", "mi"),
            messages: [.botList(BotList(bots: [bot("rel", "Release Notes", face: BotFace(eyes: .sleepy, tone: .ochre), terminal: "t-rel")])),
                       .agentList(AgentList(agents: [home("a-rel", terminal: "t-rel", .done, minutesAgo: 26 * 60)]))])
        return [here, p1, mi]
    }
}
