import Observation
import Wire

/// The Undos of one bot's Memory screen. pocketd's `bot.memory.undo` is final: it drops the change and, for a fact the
/// bot just saved, the fact, and nothing puts either back. So Undo holds back for `grace` while the row reads
/// "Removed just now" with a toast, and only then sends; the toast's own Undo cancels it.
@MainActor
@Observable
public final class MemoryUndos {
    public struct Pending: Hashable, Sendable {
        public var factId: String
        public var entryId: String
        public var text: String
    }

    /// Fact ids taken back and not yet gone from the memory, with what they were.
    public private(set) var removed: [String: Pending] = [:]
    /// The last Undo pocketd refused, as a sentence; its row is back.
    public private(set) var failure: String?

    @ObservationIgnored private let send: @MainActor (String) async throws -> Void
    @ObservationIgnored private let grace: Duration
    @ObservationIgnored private var timers: [String: Task<Void, Never>] = [:]

    public init(grace: Duration = .seconds(5), send: @escaping @MainActor (String) async throws -> Void) {
        self.grace = grace
        self.send = send
    }

    public var ids: Set<String> { Set(removed.keys) }

    /// Takes back `row`'s change once the toast has had its time.
    public func remove(_ row: BotMemoryRows.Row) {
        guard let entry = row.undo, removed[row.id] == nil else { return }
        let pending = Pending(factId: row.id, entryId: entry.id, text: row.fact.text)
        removed[row.id] = pending
        failure = nil
        timers[row.id] = Task { [weak self, grace] in
            try? await Task.sleep(for: grace)
            guard !Task.isCancelled else { return }
            await self?.commit(pending)
        }
    }

    /// The toast's Undo: the fact stays as it was and nothing is sent.
    public func restore(_ factId: String) {
        timers.removeValue(forKey: factId)?.cancel()
        removed[factId] = nil
    }

    /// Sends every Undo still waiting, as the screen closes.
    public func flush() {
        for pending in removed.values {
            guard let timer = timers.removeValue(forKey: pending.factId) else { continue }
            timer.cancel()
            Task { await commit(pending) }
        }
    }

    private func commit(_ pending: Pending) async {
        timers[pending.factId] = nil
        do {
            try await send(pending.entryId)
        } catch {
            removed[pending.factId] = nil
            failure = "Couldn't undo “\(pending.text)”. It's still saved."
        }
    }
}
