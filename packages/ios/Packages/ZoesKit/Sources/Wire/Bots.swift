/// A teammate with one lasting main chat.
public struct Bot: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var name: String
    /// The path of the project it works on; nil for none.
    public var project: String?
    public var provider: String
    public var model: String?
    public var effort: String?
    public var access: String
    /// Its main chat; nil until that has started.
    public var agentId: String?
    /// A paused bot takes no message and skips its automations.
    public var paused: Bool?
    public var notifyNeeds: Bool?
    public var notifyDone: Bool?
}

/// Every bot in creation order, sent whole on hello and on each change.
public struct BotList: Codable, Hashable, Sendable {
    public var bots: [Bot]
    /// The threads marked done, by agent id.
    public var done: [String]
}

public struct BotCreated: Codable, Hashable, Sendable {
    public var botId: String
    public var agentId: String
}

public struct BotMemoryLine: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var text: String
    /// "user" or "bot"; nil when the file was edited by hand.
    public var by: String?
    public var agentId: String?
    /// Unix milliseconds.
    public var at: Int?
}

public struct BotMemory: Codable, Hashable, Sendable {
    public var botId: String
    public var soul: String
    public var lines: [BotMemoryLine]
}

public struct BotRef: Codable, Hashable, Sendable {
    public var botId: String
}

extension ClientMessage {
    public struct BotCreate: Codable, Hashable, Sendable {
        public var botId: String
        public var name: String
        /// Becomes the bot's first soul.
        public var purpose: String?
        public var project: String?
        public var provider: String
        public var model: String?
        public var effort: String?
        public var access: String
    }

    public struct BotUpdate: Codable, Hashable, Sendable {
        public var botId: String
        public var name: String?
        public var project: String?
        public var provider: String?
        public var model: String?
        public var effort: String?
        public var access: String?
        public var notifyNeeds: Bool?
        public var notifyDone: Bool?
    }

    public struct BotPause: Codable, Hashable, Sendable {
        public var botId: String
        public var paused: Bool
    }

    public struct BotSoulSet: Codable, Hashable, Sendable {
        public var botId: String
        public var text: String
    }

    public struct BotMemorySet: Codable, Hashable, Sendable {
        public var botId: String
        /// Nil adds a line; an empty `text` forgets this one.
        public var lineId: String?
        public var text: String
    }

    public struct BotMemoryUndo: Codable, Hashable, Sendable {
        public var botId: String
        public var lineId: String
    }

    public struct BotThreadDone: Codable, Hashable, Sendable {
        public var botId: String
        public var agentId: String
        public var done: Bool
    }

    public struct BotThreadRef: Codable, Hashable, Sendable {
        public var botId: String
        public var agentId: String
    }
}
