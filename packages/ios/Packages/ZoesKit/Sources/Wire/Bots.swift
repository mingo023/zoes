/// A bot's rule for taking hand-offs: the bot `from` hands it work `about`, and wants an answer within `answerWithinHours`.
public struct BotWake: Codable, Hashable, Sendable {
    public var from: String
    public var about: String
    public var answerWithinHours: Int
    public var enabled: Bool

    public init(from: String, about: String, answerWithinHours: Int, enabled: Bool) {
        self.from = from
        self.about = about
        self.answerWithinHours = answerWithinHours
        self.enabled = enabled
    }
}

/// A bot: a named agent with its own soul, memory and mode. `project` is the project's path, nil for a bot of no
/// project. `access` is its mode (ask, edits, auto, full); `terminalId` its home chat; `avatar` an emoji, nil for its
/// initials; `firstRun` true until its first-run setup is done.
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
    public var avatar: String?
    public var firstRun: Bool?
    public var createdAt: Int
    /// The bot's MCP servers by name, in order; never their config or secrets.
    public var connectors: [String]?
    /// Where a ticket the bot files lands: never, todo or queued. `openAtOnce` caps its open tickets.
    public var codeWork: String?
    public var openAtOnce: Int?
    /// The changes to a ticket it filed that don't wake it: merged, failed, closed.
    public var ticketQuiet: [String]?
    /// The ticket wake keeps a run that found nothing out of the Home chat.
    public var ticketOnlyFound: Bool?
    /// The bots whose hand-offs it takes.
    public var botWakes: [BotWake]?

    public init(
        id: String, name: String, project: String? = nil, template: String? = nil, model: String? = nil,
        effort: String? = nil, access: String, githubIdentity: String? = nil, paused: Bool? = nil,
        terminalId: String? = nil, avatar: String? = nil, firstRun: Bool? = nil, createdAt: Int,
        connectors: [String]? = nil, codeWork: String? = nil, openAtOnce: Int? = nil,
        ticketQuiet: [String]? = nil, ticketOnlyFound: Bool? = nil, botWakes: [BotWake]? = nil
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
        self.avatar = avatar
        self.firstRun = firstRun
        self.createdAt = createdAt
        self.connectors = connectors
        self.codeWork = codeWork
        self.openAtOnce = openAtOnce
        self.ticketQuiet = ticketQuiet
        self.ticketOnlyFound = ticketOnlyFound
        self.botWakes = botWakes
    }
}

/// A group of bots working together. `members` are bot ids in order; `githubIdentity` is "" when it inherits.
public struct GroupInfo: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var project: String?
    public var template: String?
    public var githubIdentity: String
    public var members: [String]
    public var createdAt: Int

    public init(
        id: String, name: String, project: String? = nil, template: String? = nil, githubIdentity: String = "",
        members: [String] = [], createdAt: Int
    ) {
        self.id = id
        self.name = name
        self.project = project
        self.template = template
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

/// bot.update's change: a nil field stays as it is. `project` "" is no project, `model` "" the host default,
/// `githubIdentity` "" the group's; `allTools` puts `tools` back to every tool.
public struct BotPatch: Codable, Hashable, Sendable {
    public var name: String?
    public var project: String?
    public var model: String?
    public var effort: String?
    public var access: String?
    public var githubIdentity: String?
    public var avatar: String?
    public var paused: Bool?
    public var askers: [String]?
    public var tools: [String]?
    public var allTools: Bool?
    public var disallowedTools: [String]?
    public var codeWork: String?
    public var openAtOnce: Int?
    public var ticketQuiet: [String]?
    public var ticketOnlyFound: Bool?
    /// Replaces the whole list of hand-off rules.
    public var botWakes: [BotWake]?

    public init(
        name: String? = nil, project: String? = nil, model: String? = nil, effort: String? = nil, access: String? = nil,
        githubIdentity: String? = nil, avatar: String? = nil, paused: Bool? = nil, askers: [String]? = nil,
        tools: [String]? = nil, allTools: Bool? = nil, disallowedTools: [String]? = nil,
        codeWork: String? = nil, openAtOnce: Int? = nil, ticketQuiet: [String]? = nil, ticketOnlyFound: Bool? = nil,
        botWakes: [BotWake]? = nil
    ) {
        self.name = name
        self.project = project
        self.model = model
        self.effort = effort
        self.access = access
        self.githubIdentity = githubIdentity
        self.avatar = avatar
        self.paused = paused
        self.askers = askers
        self.tools = tools
        self.allTools = allTools
        self.disallowedTools = disallowedTools
        self.codeWork = codeWork
        self.openAtOnce = openAtOnce
        self.ticketQuiet = ticketQuiet
        self.ticketOnlyFound = ticketOnlyFound
        self.botWakes = botWakes
    }
}

/// group.update's change: `members` replaces the list in order.
public struct GroupPatch: Codable, Hashable, Sendable {
    public var name: String?
    public var members: [String]?
    public var githubIdentity: String?

    public init(name: String? = nil, members: [String]? = nil, githubIdentity: String? = nil) {
        self.name = name
        self.members = members
        self.githubIdentity = githubIdentity
    }
}

/// A skill a bot proposed: its folder name under `skills/` and its SKILL.md.
public struct SkillDraft: Codable, Hashable, Sendable {
    public var name: String
    public var body: String
    public init(name: String, body: String) {
        self.name = name
        self.body = body
    }
}

/// A bot a bot proposed; `connectors` are server names only, never secrets.
public struct BotDraft: Codable, Hashable, Sendable {
    public var name: String
    public var soul: String
    public var skills: [SkillDraft]
    public var connectors: [String]
    public init(name: String, soul: String = "", skills: [SkillDraft] = [], connectors: [String] = []) {
        self.name = name
        self.soul = soul
        self.skills = skills
        self.connectors = connectors
    }
}

/// A draft's content, exactly one of `bot`, `skill`; draft.accept's `edits` replace it whole.
public struct DraftBody: Codable, Hashable, Sendable {
    public var bot: BotDraft?
    public var skill: SkillDraft?
    public init(bot: BotDraft? = nil, skill: SkillDraft? = nil) {
        self.bot = bot
        self.skill = skill
    }
}

/// A draft as the owner sees it. `kind` is bot or skill; `status` open, accepted, dismissed or expired;
/// `result` what accept made, nil while it is open.
public struct DraftInfo: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var kind: String
    public var proposerBotId: String
    public var status: String
    public var why: String?
    public var bot: BotDraft?
    public var skill: SkillDraft?
    public var result: DraftResult?
    public var createdAt: Int
    public var expiresAt: Int

    public init(
        id: String, kind: String, proposerBotId: String, status: String, why: String? = nil, bot: BotDraft? = nil,
        skill: SkillDraft? = nil, result: DraftResult? = nil, createdAt: Int, expiresAt: Int
    ) {
        self.id = id
        self.kind = kind
        self.proposerBotId = proposerBotId
        self.status = status
        self.why = why
        self.bot = bot
        self.skill = skill
        self.result = result
        self.createdAt = createdAt
        self.expiresAt = expiresAt
    }
}

/// What draft.accept made: the new bot's id (for a skill, the bot that got it).
public struct DraftResult: Codable, Hashable, Sendable {
    public var botIds: [String]
    public init(botIds: [String]) {
        self.botIds = botIds
    }
}

/// Every draft the owner can still see, sent whole on hello and on each change to a connection with `bots.v2`.
public struct DraftList: Codable, Hashable, Sendable {
    public var drafts: [DraftInfo]
    public init(drafts: [DraftInfo]) { self.drafts = drafts }
}

/// A skill in a bot's `skills/`; `approved` is false for one never approved or changed since.
public struct SkillInfo: Codable, Hashable, Sendable {
    public var name: String
    public var sha: String
    public var approved: Bool
    public init(name: String, sha: String, approved: Bool) {
        self.name = name
        self.sha = sha
        self.approved = approved
    }
}

/// One bot's skills, pushed on hello and on each change.
public struct BotSkills: Codable, Hashable, Sendable {
    public var botId: String
    public var skills: [SkillInfo]
    public init(botId: String, skills: [SkillInfo]) {
        self.botId = botId
        self.skills = skills
    }
}

/// The answer to bot.file.read and to a bot.file.write that landed (the request id is the frame's); `revision` ""
/// is a file that does not exist yet.
public struct BotFile: Codable, Hashable, Sendable {
    public var botId: String
    public var path: String
    public var content: String
    public var revision: String
    public init(botId: String, path: String, content: String, revision: String) {
        self.botId = botId
        self.path = path
        self.content = content
        self.revision = revision
    }
}

/// Where a memory fact came from: `kind` is chat, run, ticket, bot (another bot) or owner; `label` names it.
public struct MemorySource: Codable, Hashable, Sendable {
    public var kind: String
    public var label: String
    public init(kind: String, label: String) {
        self.kind = kind
        self.label = label
    }
}

/// One fact of a bot's memory, a line of its MEMORY.md unless archived. `state` is new, kept or archived.
public struct MemoryFact: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var text: String
    public var state: String
    public var source: MemorySource
    public var createdAt: Int64
    public var changedAt: Int64
    public init(id: String, text: String, state: String, source: MemorySource, createdAt: Int64, changedAt: Int64) {
        self.id = id
        self.text = text
        self.state = state
        self.source = source
        self.createdAt = createdAt
        self.changedAt = changedAt
    }
}

/// Lines of a memory a tidy-up made one: the texts it took in and the text it made.
public struct MemoryMerge: Codable, Hashable, Sendable {
    public var from: [String]
    public var into: String
    public init(from: [String], into: String) {
        self.from = from
        self.into = into
    }
}

/// One change to a fact: `change` is added, kept, archived, edited or forgotten, `actor` bot or owner, `text` the
/// fact after it (before it, for a forget). `undoable` is true for the latest change to its fact.
/// The nightly tidy-up is one entry: `change` tidied, `actor` tidy, an empty `factId`, `text` what it did ("Tidied 12
/// lines: 3 merged, 9 moved to archive"), `merged` and `archived` which lines. `undoable` is true while each of them
/// is still the latest change to its fact, and Undo takes all of it back.
public struct MemoryEntry: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var factId: String
    public var change: String
    public var actor: String
    public var text: String
    public var at: Int64
    public var undoable: Bool
    public var merged: [MemoryMerge]?
    public var archived: [String]?
    public init(id: String, factId: String, change: String, actor: String, text: String, at: Int64, undoable: Bool,
                merged: [MemoryMerge]? = nil, archived: [String]? = nil) {
        self.id = id
        self.factId = factId
        self.change = change
        self.actor = actor
        self.text = text
        self.at = at
        self.undoable = undoable
        self.merged = merged
        self.archived = archived
    }
}

/// A bot's facts and its latest changes, newest first: the answer to bot.memory (with the frame's id) and a push after
/// a change.
public struct BotMemory: Codable, Hashable, Sendable {
    public var botId: String
    public var facts: [MemoryFact]
    public var history: [MemoryEntry]
    public init(botId: String, facts: [MemoryFact], history: [MemoryEntry]) {
        self.botId = botId
        self.facts = facts
        self.history = history
    }
}

/// One line of a bot's activity. `id` is "<kind>:<source id>", `kind` ticket, run, handoff or memory, `at` when it last
/// changed (unix ms). `state` is a ticket's Board state (todo, queued, live, closed, with `status` and `closedWhy`), a
/// run's (working, done, quiet, failed), a hand-off's (sent, answered, noanswer) or a memory change. A run says what woke
/// it in `trigger` (schedule, webhook, manual, ticket), the wake to run again in `automationId`, its session in
/// `agentId` and when it ended in `endedAt`. `undo` is the memory history entry bot.memory.undo takes.
public struct ActivityEntry: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var kind: String
    public var at: Int64
    public var title: String
    public var state: String
    public var detail: String?
    public var ticketId: String?
    public var number: Int64?
    public var status: String?
    public var closedWhy: String?
    public var trigger: String?
    public var automationId: String?
    public var agentId: String?
    public var endedAt: Int64?
    public var undo: String?
    public init(
        id: String, kind: String, at: Int64, title: String, state: String, detail: String? = nil, ticketId: String? = nil,
        number: Int64? = nil, status: String? = nil, closedWhy: String? = nil, trigger: String? = nil, automationId: String? = nil,
        agentId: String? = nil, endedAt: Int64? = nil, undo: String? = nil
    ) {
        self.id = id
        self.kind = kind
        self.at = at
        self.title = title
        self.state = state
        self.detail = detail
        self.ticketId = ticketId
        self.number = number
        self.status = status
        self.closedWhy = closedWhy
        self.trigger = trigger
        self.automationId = automationId
        self.agentId = agentId
        self.endedAt = endedAt
        self.undo = undo
    }
}

/// A bot's activity, newest first (at most 200): the answer to bot.activity (with the frame's id) and a push after a
/// change.
public struct BotActivity: Codable, Hashable, Sendable {
    public var botId: String
    public var entries: [ActivityEntry]
    public init(botId: String, entries: [ActivityEntry]) {
        self.botId = botId
        self.entries = entries
    }
}

/// A member a template creates: its key, the bot's name and model, and the names of the skills it comes with.
public struct TemplateMemberInfo: Codable, Hashable, Sendable {
    public var key: String
    public var name: String
    public var model: String?
    public var skills: [String]
    public init(key: String, name: String, model: String? = nil, skills: [String] = []) {
        self.key = key
        self.name = name
        self.model = model
        self.skills = skills
    }
}

/// A template as the gallery shows it; `source` is builtin or user, `connectors` the MCP servers its members come
/// with (by name), `automations` how many automations it defines.
public struct TemplateInfo: Codable, Hashable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var source: String
    public var description: String?
    public var githubIdentity: String
    public var members: [TemplateMemberInfo]
    public var connectors: [String]
    public var automations: Int
    public init(
        id: String, name: String, source: String, description: String? = nil, githubIdentity: String,
        members: [TemplateMemberInfo] = [], connectors: [String] = [], automations: Int = 0
    ) {
        self.id = id
        self.name = name
        self.source = source
        self.description = description
        self.githubIdentity = githubIdentity
        self.members = members
        self.connectors = connectors
        self.automations = automations
    }
}

/// Every template, built-ins first: the answer to template.list (with the frame's id) and a push after a change.
public struct TemplateList: Codable, Hashable, Sendable {
    public var templates: [TemplateInfo]
    public init(templates: [TemplateInfo]) { self.templates = templates }
}

extension ClientMessage {
    /// `githubIdentity` "" inherits the group's; "owner" needs `ackOwnLogin`.
    public struct BotCreate: Codable, Hashable, Sendable {
        public var name: String
        public var hostId: String?
        public var project: String?
        public var template: String?
        public var job: String?
        public var avatar: String?
        public var githubIdentity: String?
        public var ackOwnLogin: Bool?
        /// The automation the bot is made from: it becomes the bot's wake.
        public var automationId: String?
        public init(
            name: String, hostId: String? = nil, project: String? = nil, template: String? = nil, job: String? = nil,
            avatar: String? = nil, githubIdentity: String? = nil, ackOwnLogin: Bool? = nil, automationId: String? = nil
        ) {
            self.name = name
            self.hostId = hostId
            self.project = project
            self.template = template
            self.job = job
            self.avatar = avatar
            self.githubIdentity = githubIdentity
            self.ackOwnLogin = ackOwnLogin
            self.automationId = automationId
        }
    }

    public struct BotUpdate: Codable, Hashable, Sendable {
        public var botId: String
        public var patch: BotPatch
        public var ackOwnLogin: Bool?
        public init(botId: String, patch: BotPatch, ackOwnLogin: Bool? = nil) {
            self.botId = botId
            self.patch = patch
            self.ackOwnLogin = ackOwnLogin
        }
    }

    public struct BotRef: Codable, Hashable, Sendable {
        public var botId: String
        public init(botId: String) { self.botId = botId }
    }

    public struct BotFileRef: Codable, Hashable, Sendable {
        public var botId: String
        public var path: String
        public init(botId: String, path: String) {
            self.botId = botId
            self.path = path
        }
    }

    /// `baseRevision` is the revision the edit started from, "" for a new file; a mismatch is `stale_file`.
    public struct BotFileWrite: Codable, Hashable, Sendable {
        public var botId: String
        public var path: String
        public var content: String
        public var baseRevision: String
        public init(botId: String, path: String, content: String, baseRevision: String) {
            self.botId = botId
            self.path = path
            self.content = content
            self.baseRevision = baseRevision
        }
    }

    /// The owner's change to a fact: exactly one of `state` (kept or archived), `text` or `forget` true.
    public struct MemorySet: Codable, Hashable, Sendable {
        public var botId: String
        public var factId: String
        public var state: String?
        public var text: String?
        public var forget: Bool?
        public init(botId: String, factId: String, state: String? = nil, text: String? = nil, forget: Bool? = nil) {
            self.botId = botId
            self.factId = factId
            self.state = state
            self.text = text
            self.forget = forget
        }
    }

    /// Takes back a change, which must be the latest to its fact.
    public struct MemoryUndo: Codable, Hashable, Sendable {
        public var botId: String
        public var entryId: String
        public init(botId: String, entryId: String) {
            self.botId = botId
            self.entryId = entryId
        }
    }

    /// Hands a To do or Queued ticket to a bot, which is told in its Home chat and may start it.
    public struct TicketHand: Codable, Hashable, Sendable {
        public var botId: String
        public var ticketId: String
        public init(botId: String, ticketId: String) {
            self.botId = botId
            self.ticketId = ticketId
        }
    }

    public struct SkillApprove: Codable, Hashable, Sendable {
        public var botId: String
        public var name: String
        public var sha: String
        public init(botId: String, name: String, sha: String) {
            self.botId = botId
            self.name = name
            self.sha = sha
        }
    }

    /// `config` is one MCP server entry with `{{secret:KEY}}` where a secret goes; `secrets` are those values by KEY.
    public struct ConnectorSet: Codable, Hashable, Sendable {
        public var botId: String
        public var name: String
        public var config: JSONValue
        public var secrets: [String: String]?
        public init(botId: String, name: String, config: JSONValue, secrets: [String: String]? = nil) {
            self.botId = botId
            self.name = name
            self.config = config
            self.secrets = secrets
        }
    }

    public struct ConnectorRef: Codable, Hashable, Sendable {
        public var botId: String
        public var name: String
        public init(botId: String, name: String) {
            self.botId = botId
            self.name = name
        }
    }

    public struct SkillRef: Codable, Hashable, Sendable {
        public var botId: String
        public var name: String
        public init(botId: String, name: String) {
            self.botId = botId
            self.name = name
        }
    }

    /// From a template, `omit` lists the member keys not to create; otherwise `members` are bot ids in order.
    public struct GroupCreate: Codable, Hashable, Sendable {
        public var name: String
        public var template: String?
        public var omit: [String]?
        public var project: String?
        public var members: [String]?
        public var githubIdentity: String
        public var ackOwnLogin: Bool?
        public init(
            name: String, template: String? = nil, omit: [String]? = nil, project: String? = nil,
            members: [String]? = nil, githubIdentity: String, ackOwnLogin: Bool? = nil
        ) {
            self.name = name
            self.template = template
            self.omit = omit
            self.project = project
            self.members = members
            self.githubIdentity = githubIdentity
            self.ackOwnLogin = ackOwnLogin
        }
    }

    public struct GroupUpdate: Codable, Hashable, Sendable {
        public var groupId: String
        public var patch: GroupPatch
        public var ackOwnLogin: Bool?
        public init(groupId: String, patch: GroupPatch, ackOwnLogin: Bool? = nil) {
            self.groupId = groupId
            self.patch = patch
            self.ackOwnLogin = ackOwnLogin
        }
    }

    public struct GroupRef: Codable, Hashable, Sendable {
        public var groupId: String
        public init(groupId: String) { self.groupId = groupId }
    }

    /// `edits` nil accepts the draft as it stands.
    public struct DraftAccept: Codable, Hashable, Sendable {
        public var draftId: String
        public var edits: DraftBody?
        public init(draftId: String, edits: DraftBody? = nil) {
            self.draftId = draftId
            self.edits = edits
        }
    }

    public struct DraftRef: Codable, Hashable, Sendable {
        public var draftId: String
        public init(draftId: String) { self.draftId = draftId }
    }

    public struct TemplateSave: Codable, Hashable, Sendable {
        public var groupId: String
        public var name: String
        public init(groupId: String, name: String) {
            self.groupId = groupId
            self.name = name
        }
    }

    public struct TemplateRef: Codable, Hashable, Sendable {
        public var templateId: String
        public init(templateId: String) { self.templateId = templateId }
    }
}
