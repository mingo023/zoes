/// Bot tasks (`bot.tasks.v2`): the `bottask.*` verbs, `bot.starters` and the `bottask.changed` push. States, reasons,
/// kinds and actions are pocketd's words; show one this build doesn't know as it is. Times are unix ms.

/// A task's place in its bot's queue.
public struct WorkQueue: Codable, Hashable, Sendable {
    public var position: Int
    public var of: Int
}

/// A task in the list. `copy` says `host`, which is offline, last said it.
public struct WorkRow: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var title: String
    public var state: String
    public var reason: String
    public var reasonText: String
    public var reasonBranch: String
    public var stateAt: Int64
    public var createdAt: Int64
    public var origin: String
    public var originName: String
    public var project: String
    public var projectName: String
    public var round: Int
    public var preview: String
    public var queue: WorkQueue?
    public var changedSince: Bool
    public var quiet: Bool
    public var host: String
    public var copy: Bool
}

public struct WorkCounts: Codable, Hashable, Sendable {
    public var planned: Int
    public var working: Int
    public var needs: Int
    public var review: Int
    public var approved: Int
    public var closed: Int
}

/// A linked host with bots; `state` is online, connecting, offline or outdated.
public struct WorkHost: Codable, Hashable, Sendable {
    public var host: String
    public var name: String
    public var state: String
    public var updatedAt: Int64
}

/// The answer to `bottask.list`, rows in pocketd's order; `cursor` is "" on the last page.
public struct WorkList: Codable, Hashable, Sendable {
    public var rows: [WorkRow]
    public var counts: WorkCounts
    public var hosts: [WorkHost]
    public var cursor: String
}

public struct WorkCriterion: Codable, Hashable, Sendable {
    public var id: String
    public var text: String
}

public struct WorkFile: Codable, Hashable, Sendable {
    public var fileId: String
    public var name: String
    public var path: String
}

public struct WorkBrief: Codable, Hashable, Sendable {
    public var text: String
    public var criteria: [WorkCriterion]
    public var files: [WorkFile]
}

public struct WorkRound: Codable, Hashable, Sendable {
    public var round: Int
    public var handinId: String
    public var at: Int64
    public var by: String
}

/// A criterion's result. `source` is "seen", "word", or "" for an unchecked one.
public struct WorkCheck: Codable, Hashable, Sendable {
    public var criterion: String
    public var text: String
    public var status: String
    public var how: String?
    public var command: String?
    public var commit: String?
    public var outdated: Bool?
    public var source: String
    public var runId: String?
    public var itemId: String?
}

public struct WorkHandin: Codable, Hashable, Sendable {
    public var id: String
    public var round: Int
    public var at: Int64
    public var by: String
    public var summary: String
    public var decisions: [String]
    public var open: [String]
    public var claimedPr: Bool
    public var checks: [WorkCheck]
}

/// `fileId` for an image or file, `url` for a link, `command` and `output` for output.
public struct WorkProof: Codable, Hashable, Sendable {
    public var id: String
    public var round: Int
    public var kind: String
    public var caption: String
    public var name: String?
    public var size: Int64?
    public var fileId: String?
    public var url: String?
    public var command: String?
    public var output: String?
    public var by: String
    public var at: Int64
}

/// A session's open question or permission, answered with `permission.resolve`; or the last that expired, with what it asked in `text`.
public struct WorkOpenAsk: Codable, Hashable, Sendable {
    public var requestId: String
    public var agentId: String
    public var actor: String
    public var kind: String
    public var at: Int64
    public var expired: Bool?
    public var text: String?
}

/// One session's part in a task. No `usage` means its agent reported none; `endedAt` is 0 while it runs.
public struct WorkRun: Codable, Hashable, Sendable {
    public var id: String
    public var kind: String
    public var actor: String
    public var name: String
    public var agent: String
    public var state: String
    public var round: Int
    public var sessionId: String
    public var sessionOpen: Bool
    public var tree: String
    public var treeOpen: Bool
    public var branch: String
    public var workerId: String
    public var startedAt: Int64
    public var endedAt: Int64
    public var workedMs: Int64
    public var usage: TurnUsage?
    public var report: String
    public var error: String
    public var continued: Bool
    public var logGone: Bool
}

public struct WorkTotals: Codable, Hashable, Sendable {
    public var workedMs: Int64
    public var usage: TurnUsage?
    public var reported: Int
    public var runs: Int
}

public struct WorkFinding: Codable, Hashable, Sendable {
    public var id: String
    public var runId: String
    public var agent: String
    public var branchId: String
    public var path: String
    public var line: Int
    public var side: String
    public var text: String
    public var outdated: Bool
}

public struct WorkMemory: Codable, Hashable, Sendable {
    public var id: String
    public var quote: String
    public var text: String
    public var project: String
}

public struct WorkLatest: Codable, Hashable, Sendable {
    public var text: String
    public var at: Int64
}

public struct WorkDecision: Codable, Hashable, Sendable {
    public var kind: String
    public var round: Int
    public var at: Int64
}

/// The answer to `bottask.get`. An approve, send back or merge names `revision`; `actions` is what the state allows now.
public struct WorkTask: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var row: WorkRow
    public var request: WorkBrief
    public var revision: String
    public var runsRevision: String
    public var rounds: [WorkRound]
    public var handin: WorkHandin?
    public var proof: [WorkProof]
    public var asks: [WorkOpenAsk]?
    public var runs: [WorkRun]
    public var totals: WorkTotals
    public var findings: [WorkFinding]?
    public var memory: [WorkMemory]?
    public var latest: WorkLatest?
    public var lastReply: String
    public var skipped: Int
    public var decision: WorkDecision?
    public var commentCount: Int
    public var unmerged: Int
    public var unmergedBranches: [WorkUnmerged]
    public var actions: [String]
    public var copy: Bool
    public var updatedAt: Int64
}

public struct WorkUnmerged: Codable, Hashable, Sendable {
    public var branch: String
    public var unmerged: Int
}

public struct WorkFileChange: Codable, Hashable, Sendable {
    public var path: String
    public var status: String
    public var added: Int
    public var removed: Int
}

public struct WorkDirtyFile: Codable, Hashable, Sendable {
    public var path: String
    public var status: String
}

/// A branch's pull request; `problem` is as `bot.proof`'s, or "".
public struct WorkPRState: Codable, Hashable, Sendable {
    public var repo: String
    public var number: Int
    public var url: String
    public var state: String
    public var draft: Bool
    public var runs: [CheckRun]
    public var problem: String
}

/// One branch's changes. `source` "saved" has names and counts only; `more` says `files` was cut.
public struct WorkBranch: Codable, Hashable, Sendable {
    public var id: String
    public var branch: String
    public var base: String
    public var head: String
    public var source: String
    public var commits: [LogCommit]
    public var files: [WorkFileChange]
    public var uncommitted: [WorkDirtyFile]
    public var pr: WorkPRState?
    public var more: Bool?
}

/// The answer to `bottask.changes`.
public struct WorkChanges: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var scope: String
    public var rewritten: Bool
    public var added: Int
    public var removed: Int
    public var branches: [WorkBranch]
    public var noPr: Bool
    public var copy: Bool
}

/// The answer to `bottask.diff`; `diff` is a whole `git.diff` reply.
public struct WorkPatch: Codable, Hashable, Sendable {
    public struct Diff: Codable, Hashable, Sendable {
        public var type: String
        public var id: String
        public var body: GitDiff

        private enum Keys: String, CodingKey { case type, id }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: Keys.self)
            type = try c.decode(String.self, forKey: .type)
            id = try c.decode(String.self, forKey: .id)
            body = try GitDiff(from: decoder)
        }

        public func encode(to encoder: any Encoder) throws {
            try body.encode(to: encoder)
            var c = encoder.container(keyedBy: Keys.self)
            try c.encode(type, forKey: .type)
            try c.encode(id, forKey: .id)
        }
    }

    public var botId: String
    public var taskId: String
    public var branchId: String
    public var diff: Diff
}

public struct WorkActor: Codable, Hashable, Sendable {
    public var kind: String
    public var name: String
}

public struct WorkEvent: Codable, Hashable, Sendable {
    public var id: String
    public var at: Int64
    public var kind: String
    public var actor: WorkActor
    public var runId: String
    public var round: Int
    public var text: String
    public var file: String
    public var result: String
    public var requestId: String
}

/// The answer to `bottask.activity`, newest first.
public struct WorkActivity: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var cursor: String
    public var events: [WorkEvent]
}

/// A comment on one line of a task's diff; `side` is old or new.
public struct WorkNote: Codable, Hashable, Sendable {
    public var branchId: String
    public var path: String
    public var side: String
    public var line: Int
    public var head: String
    public var snippet: String
    public var text: String
    public init(branchId: String, path: String, side: String, line: Int, head: String, snippet: String, text: String) {
        self.branchId = branchId
        self.path = path
        self.side = side
        self.line = line
        self.head = head
        self.snippet = snippet
        self.text = text
    }
}

/// `author` is "owner" or a bot's id.
public struct WorkComment: Codable, Hashable, Sendable {
    public var id: String
    public var round: Int
    public var kind: String
    public var author: String
    public var name: String
    public var at: Int64
    public var text: String
    public var notes: [WorkNote]?
}

/// The answer to `bottask.comments`, newest first.
public struct WorkComments: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var cursor: String
    public var comments: [WorkComment]
}

/// The answer to `bottask.file`; `data` is base64.
public struct WorkBlob: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var fileId: String
    public var name: String
    public var data: String
}

/// The answer to `bottask.pr`: what to check before merging a branch's pull request, as a whole `bot.proof` reply.
public struct WorkMergeProof: Codable, Hashable, Sendable {
    public struct Proof: Codable, Hashable, Sendable {
        public var type: String
        public var id: String
        public var commit: String?
        public var revision: String?
        public var body: BotProof

        private enum Keys: String, CodingKey { case type, id, commit, revision }

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: Keys.self)
            type = try c.decode(String.self, forKey: .type)
            id = try c.decode(String.self, forKey: .id)
            commit = try c.decodeIfPresent(String.self, forKey: .commit)
            revision = try c.decodeIfPresent(String.self, forKey: .revision)
            body = try BotProof(from: decoder)
        }

        public func encode(to encoder: any Encoder) throws {
            try body.encode(to: encoder)
            var c = encoder.container(keyedBy: Keys.self)
            try c.encode(type, forKey: .type)
            try c.encode(id, forKey: .id)
            try c.encodeIfPresent(commit, forKey: .commit)
            try c.encodeIfPresent(revision, forKey: .revision)
        }
    }

    public var botId: String
    public var taskId: String
    public var branchId: String
    public var proof: Proof
}

public struct BotStarter: Codable, Hashable, Sendable {
    public var key: String
    public var name: String
    public var purpose: String
    public var schedule: String?
}

/// The answer to `bot.starters`.
public struct BotStarters: Codable, Hashable, Sendable {
    public var starters: [BotStarter]
}

/// The answer to every change; no `row` after a delete.
public struct WorkDone: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var row: WorkRow?
}

/// What to read again; an empty `botId` or `taskId` means everything.
public struct WorkChanged: Codable, Hashable, Sendable {
    public var botId: String
    public var taskId: String
    public var sections: [String]
}

extension ClientMessage {
    /// A page of tasks; any one without `unwatch` starts this connection's watch.
    public struct WorkQuery: Codable, Hashable, Sendable {
        public var botIds: [String]?
        public var taskIds: [String]?
        public var projects: [String]?
        public var states: [String]?
        public var query: String?
        public var cursor: String?
        public var limit: Int?
        public var countOnly: Bool?
        public var unwatch: Bool?
        public init(
            botIds: [String]? = nil, taskIds: [String]? = nil, projects: [String]? = nil, states: [String]? = nil,
            query: String? = nil, cursor: String? = nil, limit: Int? = nil, countOnly: Bool? = nil, unwatch: Bool? = nil
        ) {
            self.botIds = botIds
            self.taskIds = taskIds
            self.projects = projects
            self.states = states
            self.query = query
            self.cursor = cursor
            self.limit = limit
            self.countOnly = countOnly
            self.unwatch = unwatch
        }
    }

    public struct WorkRead: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var round: Int?
        public init(botId: String, taskId: String, round: Int? = nil) {
            self.botId = botId
            self.taskId = taskId
            self.round = round
        }
    }

    /// `scope` is all or round (since the last send back).
    public struct WorkChangesRead: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var round: Int?
        public var scope: String?
        public init(botId: String, taskId: String, round: Int? = nil, scope: String? = nil) {
            self.botId = botId
            self.taskId = taskId
            self.round = round
            self.scope = scope
        }
    }

    public struct WorkDiffRead: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var branchId: String
        public var path: String
        public var scope: String?
        public var uncommitted: Bool?
        public init(botId: String, taskId: String, branchId: String, path: String, scope: String? = nil, uncommitted: Bool? = nil) {
            self.botId = botId
            self.taskId = taskId
            self.branchId = branchId
            self.path = path
            self.scope = scope
            self.uncommitted = uncommitted
        }
    }

    public struct WorkFileRead: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var fileId: String
        public init(botId: String, taskId: String, fileId: String) {
            self.botId = botId
            self.taskId = taskId
            self.fileId = fileId
        }
    }

    public struct WorkBranchRef: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var branchId: String
        public init(botId: String, taskId: String, branchId: String) {
            self.botId = botId
            self.taskId = taskId
            self.branchId = branchId
        }
    }

    public struct WorkCreate: Codable, Hashable, Sendable {
        public var botId: String
        public var requestId: String
        public var project: String?
        public var text: String
        public var criteria: [String]?
        public var fileIds: [String]?
        /// The suggestion this accepts.
        public var suggestionId: String?
        public init(
            botId: String, requestId: String, project: String? = nil, text: String, criteria: [String]? = nil,
            fileIds: [String]? = nil, suggestionId: String? = nil
        ) {
            self.botId = botId
            self.requestId = requestId
            self.project = project
            self.text = text
            self.criteria = criteria
            self.fileIds = fileIds
            self.suggestionId = suggestionId
        }
    }

    /// A change with no more to say. `requestId` is kept across retries: the same one gets the first answer again.
    public struct WorkChange: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var requestId: String
        /// For stop and close: what the owner was looking at, refused as stale once the task moved past it.
        public var revision: String?
        public var runsRevision: String?
        public init(botId: String, taskId: String, requestId: String, revision: String? = nil, runsRevision: String? = nil) {
            self.botId = botId
            self.taskId = taskId
            self.requestId = requestId
            self.revision = revision
            self.runsRevision = runsRevision
        }
    }

    /// `before` is a planned task of the bot, or "" for last.
    public struct WorkMove: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var requestId: String
        public var before: String
        public init(botId: String, taskId: String, requestId: String, before: String) {
            self.botId = botId
            self.taskId = taskId
            self.requestId = requestId
            self.before = before
        }
    }

    public struct WorkApprove: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var requestId: String
        public var revision: String
        public init(botId: String, taskId: String, requestId: String, revision: String) {
            self.botId = botId
            self.taskId = taskId
            self.requestId = requestId
            self.revision = revision
        }
    }

    public struct WorkSendBack: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var requestId: String
        public var revision: String
        public var text: String?
        public var notes: [WorkNote]?
        public init(botId: String, taskId: String, requestId: String, revision: String, text: String? = nil, notes: [WorkNote]? = nil) {
            self.botId = botId
            self.taskId = taskId
            self.requestId = requestId
            self.revision = revision
            self.text = text
            self.notes = notes
        }
    }

    /// `requestId` is the comment's id.
    public struct WorkCommentSend: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var requestId: String
        public var text: String
        public init(botId: String, taskId: String, requestId: String, text: String) {
            self.botId = botId
            self.taskId = taskId
            self.requestId = requestId
            self.text = text
        }
    }

    public struct WorkReview: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var requestId: String
        public var branchId: String
        public var agent: String
        public init(botId: String, taskId: String, requestId: String, branchId: String, agent: String) {
            self.botId = botId
            self.taskId = taskId
            self.requestId = requestId
            self.branchId = branchId
            self.agent = agent
        }
    }

    public struct WorkMerge: Codable, Hashable, Sendable {
        public var botId: String
        public var taskId: String
        public var requestId: String
        public var revision: String
        public var branchId: String
        public var number: Int
        public var proofRevision: String
        public init(botId: String, taskId: String, requestId: String, revision: String, branchId: String, number: Int, proofRevision: String) {
            self.botId = botId
            self.taskId = taskId
            self.requestId = requestId
            self.revision = revision
            self.branchId = branchId
            self.number = number
            self.proofRevision = proofRevision
        }
    }
}
