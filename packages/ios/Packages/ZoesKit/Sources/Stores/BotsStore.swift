import Client
import Observation
import Wire

/// One Mac's bots, the memory of those the phone opened, and which bot filed the ticket a session works on. pocketd
/// sends the list only to its owner and only to a connection that offers `bots.v2`.
@MainActor
@Observable
public final class BotsStore: HostStore {
    public private(set) var bots: [BotInfo] = []
    /// The list has arrived since this host was made, so an empty `bots` means none rather than not yet.
    public private(set) var listed = false
    public private(set) var memory: [String: BotMemory] = [:]
    /// The name of the bot that filed the ticket each agent works on, by agent id.
    public private(set) var filedBy: [String: String] = [:]

    @ObservationIgnored let connection: DaemonConnection?
    /// Bots whose memory a screen asked for: pocketd pushes their changes to this connection only until it drops.
    @ObservationIgnored private var watching: Set<String> = []

    public init(connection: DaemonConnection? = nil) {
        self.connection = connection
    }

    public func bot(_ id: String) -> BotInfo? { bots.first { $0.id == id } }

    /// The bot whose home chat runs on `terminalId`.
    public func bot(terminal terminalId: String) -> BotInfo? {
        bots.first { $0.terminalId == terminalId && !terminalId.isEmpty }
    }

    public func apply(_ message: ServerMessage) -> Bool {
        switch message {
        case .botList(let list):
            guard !listed || bots != list.bots else { return false }
            bots = list.bots
            listed = true
            return true
        case .botMemory(let m):
            guard memory[m.botId] != m else { return false }
            memory[m.botId] = m
            return true
        case .board(let board):
            let filed = Dictionary(
                board.tickets.compactMap { t in t.agentId.flatMap { id in t.filedByName.map { (id, $0) } } }, uniquingKeysWith: { $1 })
            guard filed != filedBy else { return false }
            filedBy = filed
            return true
        default:
            return false
        }
    }

    public func connected(_ hello: HelloOk) {
        for id in watching { Task { try? await loadMemory(id) } }
    }

    /// Asks for the bot's memory and for its pushes after each change.
    public func loadMemory(_ botId: String) async throws {
        watching.insert(botId)
        _ = apply(try await request(.botMemory(.init(botId: botId))))
    }

    /// Takes back change `entryId`, which must be the latest to its fact; the memory comes again on its own.
    public func undo(_ botId: String, entryId: String) async throws {
        _ = try await request(.botMemoryUndo(.init(botId: botId, entryId: entryId)))
    }

    /// Has pocketd open the bot's home chat on its Mac.
    public func open(_ botId: String) async throws {
        _ = try await request(.botOpen(.init(botId: botId)))
    }

    private func request(_ message: ClientMessage) async throws -> ServerMessage {
        guard let connection else { throw DaemonError.offline }
        return try await connection.request(message)
    }
}
