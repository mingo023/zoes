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
    public var threads: [BotThread]
}

/// One piece of a bot's work, with its own chat, session and worktree.
public struct BotThread: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var botId: String
    /// The session that runs it; nil until that has started.
    public var agentId: String?
    /// Why it never started; it has no session then.
    public var error: String?
    public var title: String
    public var done: Bool?
    /// Unix milliseconds.
    public var createdAt: Int
}

/// One message of a bot's main chat or of a thread. One that comes again with the same id changed.
public struct BotMessage: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var seq: Int
    /// The thread it was said in; nil in the main chat.
    public var threadId: String?
    /// A thread's message that the main chat shows too.
    public var main: Bool?
    public var from: String
    public var kind: String
    public var title: String?
    public var text: String?
    /// Unix milliseconds.
    public var at: Int
    /// The threads it is about.
    public var threadIds: [String]?
    /// How many tool calls came before it.
    public var steps: Int?
    /// A thread's answer the main chat was told of.
    public var told: Bool?
    /// A user's message the bot didn't get, for the reason in `error`.
    public var unsent: Bool?
    public var error: String?
    public var ask: PermissionRequest?
    public var closed: Bool?
    public var answer: BotAnswer?
}

public struct BotAnswer: Codable, Hashable, Sendable {
    public var decision: String
    public var option: String?
    public var message: String?
    public var answers: [String: String]?
}

public struct BotChat: Codable, Hashable, Sendable {
    public var botId: String
    public var threadId: String?
    public var messages: [BotMessage]
    public var older: Bool
}

public struct BotSaid: Codable, Hashable, Sendable {
    public var botId: String
    public var message: BotMessage
}

/// What a thread, or the main chat for nil, does now; no item is nothing that has a name.
public struct BotDoing: Codable, Hashable, Sendable {
    public var botId: String
    public var threadId: String?
    public var item: TimelineItem?
}

public struct BotSteps: Codable, Hashable, Sendable {
    public var botId: String
    public var messageId: String
    public var items: [TimelineItem]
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
        public var threadId: String
        public var done: Bool
    }

    public struct BotThreadRename: Codable, Hashable, Sendable {
        public var botId: String
        public var threadId: String
        public var title: String
    }

    public struct BotThreadRef: Codable, Hashable, Sendable {
        public var botId: String
        public var threadId: String
    }

    /// A nil `threadId` is the main chat.
    public struct BotChatGet: Codable, Hashable, Sendable {
        public var botId: String
        public var threadId: String?
        public var before: Int?
        public var limit: Int?
    }

    public struct BotSend: Codable, Hashable, Sendable {
        public var botId: String
        public var threadId: String?
        /// Picked here, so a retry says nothing twice.
        public var messageId: String
        public var text: String
    }

    public struct BotStop: Codable, Hashable, Sendable {
        public var botId: String
        public var threadId: String?
    }

    public struct BotStepsGet: Codable, Hashable, Sendable {
        public var botId: String
        public var messageId: String
    }
}
