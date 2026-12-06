/// A bot: a named agent with its own soul, memory and mode. `project` is the project's path, nil for a bot of no
/// project. `access` is its mode (ask, edits, auto, full); `terminalId` its home chat.
public struct BotInfo: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var project: String?
    public var template: String?
    public var model: String?
    public var effort: String?
    public var access: String
    public var githubIdentity: String?
    public var paused: Bool?
    public var terminalId: String?
    public var createdAt: Int

    public init(
        id: String, name: String, project: String? = nil, template: String? = nil, model: String? = nil,
        effort: String? = nil, access: String, githubIdentity: String? = nil, paused: Bool? = nil,
        terminalId: String? = nil, createdAt: Int
    ) {
        self.id = id
        self.name = name
        self.project = project
        self.template = template
        self.model = model
        self.effort = effort
        self.access = access
        self.githubIdentity = githubIdentity
        self.paused = paused
        self.terminalId = terminalId
        self.createdAt = createdAt
    }
}

/// A group of bots working together. `members` are bot ids in order; `githubIdentity` is "" when it inherits.
public struct GroupInfo: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var project: String?
    public var template: String?
    public var leadBotId: String?
    public var githubIdentity: String
    public var members: [String]
    public var createdAt: Int

    public init(
        id: String, name: String, project: String? = nil, template: String? = nil, leadBotId: String? = nil,
        githubIdentity: String = "", members: [String] = [], createdAt: Int
    ) {
        self.id = id
        self.name = name
        self.project = project
        self.template = template
        self.leadBotId = leadBotId
        self.githubIdentity = githubIdentity
        self.members = members
        self.createdAt = createdAt
    }
}

/// Every bot in order, sent whole on hello and on each change to a connection with `bots.v2`.
public struct BotList: Codable, Hashable, Sendable {
    public var bots: [BotInfo]
    public init(bots: [BotInfo]) { self.bots = bots }
}

/// Every group in order, sent whole on hello and on each change to a connection with `bots.v2`.
public struct GroupList: Codable, Hashable, Sendable {
    public var groups: [GroupInfo]
    public init(groups: [GroupInfo]) { self.groups = groups }
}
