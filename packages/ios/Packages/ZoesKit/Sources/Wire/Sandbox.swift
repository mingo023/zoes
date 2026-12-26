extension ClientMessage {
    /// `key` is the user's Instabox API key.
    public struct SandboxConnect: Codable, Hashable, Sendable {
        public var key: String
        public init(key: String) {
            self.key = key
        }
    }

    /// The code Claude's page gave.
    public struct SandboxClaudeCode: Codable, Hashable, Sendable {
        public var code: String
        public init(code: String) {
            self.code = code
        }
    }

    public struct SandboxGitHubToken: Codable, Hashable, Sendable {
        public var token: String
        public init(token: String) {
            self.token = token
        }
    }

    /// `provider` is claude or github.
    public struct SandboxSignOut: Codable, Hashable, Sendable {
        public var provider: String
        public init(provider: String) {
            self.provider = provider
        }
    }

    public struct SandboxSizeSet: Codable, Hashable, Sendable {
        public var vcpus: Int
        public var memMiB: Int
        public init(vcpus: Int, memMiB: Int) {
            self.vcpus = vcpus
            self.memMiB = memMiB
        }
    }

    /// `spec`'s project is a folder on the machine asked, and its checkout a new worktree.
    public struct SandboxStart: Codable, Hashable, Sendable {
        public var requestId: String
        public var spec: LaunchSpec
        public var archiveDir: String?
        public init(requestId: String, spec: LaunchSpec, archiveDir: String? = nil) {
            self.requestId = requestId
            self.spec = spec
            self.archiveDir = archiveDir
        }
    }

    public struct SandboxRef: Codable, Hashable, Sendable {
        public var requestId: String
        public init(requestId: String) {
            self.requestId = requestId
        }
    }
}

/// A size the account may make: `hourly` is dollars while it runs, `chosen` the one new machines get.
public struct SandboxSize: Codable, Hashable, Sendable {
    public var vcpus: Int
    public var memMiB: Int
    public var hourly: Double
    public var chosen: Bool
    public init(vcpus: Int, memMiB: Int, hourly: Double, chosen: Bool) {
        self.vcpus = vcpus
        self.memMiB = memMiB
        self.hourly = hourly
        self.chosen = chosen
    }
}

/// Whose token machines are sent. `expires` is in milliseconds, missing for never.
public struct SandboxGitHub: Codable, Hashable, Sendable {
    public var login: String
    public var name: String?
    public var avatar: String?
    public var expires: Int64?
    public init(login: String, name: String? = nil, avatar: String? = nil, expires: Int64? = nil) {
        self.login = login
        self.name = name
        self.avatar = avatar
        self.expires = expires
    }
}

/// `sandbox.account`: `claude` says whether machines are signed in to it, and `github` to whose account.
public struct SandboxAccount: Codable, Hashable, Sendable {
    public var connected: Bool
    public var name: String?
    public var free: Bool?
    public var claude: Bool?
    public var github: SandboxGitHub?
    public var sizes: [SandboxSize]
    public init(connected: Bool, name: String? = nil, free: Bool? = nil, claude: Bool? = nil, github: SandboxGitHub? = nil, sizes: [SandboxSize]) {
        self.connected = connected
        self.name = name
        self.free = free
        self.claude = claude
        self.github = github
        self.sizes = sizes
    }
}

/// `sandbox.claude`: the page to open in a browser, whose code goes back in `sandbox.claude.code`.
public struct SandboxClaude: Codable, Hashable, Sendable {
    public var url: String
    public init(url: String) {
        self.url = url
    }
}

/// What a machine or a session's worktree holds that is on no remote.
public struct SandboxWork: Codable, Hashable, Sendable {
    public var files: Int
    public var commits: Int
    public init(files: Int, commits: Int) {
        self.files = files
        self.commits = commits
    }
}

/// One session on a cloud machine, which others may share.
public struct Sandbox: Codable, Hashable, Sendable {
    public var requestId: String
    /// starting, failed, started or deleted.
    public var state: String
    /// creating, signing_in, copying or launching, while starting or failed.
    public var step: String?
    public var reason: String?
    public var code: String?
    public var hostId: String?
    /// The machine's name.
    public var machine: String?
    public var agentId: String?
    public var project: String
    /// The project's copy on the machine.
    public var folder: String?
    /// Where the session works on the machine.
    public var worktree: String?
    public var branch: String?
    public var provider: String
    public var prompt: String?
    public var vcpus: Int
    public var memMiB: Int
    public var hourly: Double
    /// When the machine began to run, in milliseconds; missing while paused.
    public var since: Int64?
    /// What closing the session would lose; missing while nobody knows.
    public var work: SandboxWork?
    /// Its machine was idle for long enough to delete, but for this `work`.
    public var kept: Bool?
    public init(requestId: String, state: String, step: String? = nil, reason: String? = nil, code: String? = nil, hostId: String? = nil, machine: String? = nil, agentId: String? = nil, project: String, folder: String? = nil, worktree: String? = nil, branch: String? = nil, provider: String, prompt: String? = nil, vcpus: Int, memMiB: Int, hourly: Double, since: Int64? = nil, work: SandboxWork? = nil, kept: Bool? = nil) {
        self.requestId = requestId
        self.state = state
        self.step = step
        self.reason = reason
        self.code = code
        self.hostId = hostId
        self.machine = machine
        self.agentId = agentId
        self.project = project
        self.folder = folder
        self.worktree = worktree
        self.branch = branch
        self.provider = provider
        self.prompt = prompt
        self.vcpus = vcpus
        self.memMiB = memMiB
        self.hourly = hourly
        self.since = since
        self.work = work
        self.kept = kept
    }
}

/// `sandbox.list`: every sandbox.
public struct SandboxList: Codable, Hashable, Sendable {
    public var sandboxes: [Sandbox]
    public init(sandboxes: [Sandbox]) {
        self.sandboxes = sandboxes
    }
}

/// `sandbox.update`: one sandbox after it changed.
public struct SandboxUpdate: Codable, Hashable, Sendable {
    public var sandbox: Sandbox
    public init(sandbox: Sandbox) {
        self.sandbox = sandbox
    }
}

/// A machine sessions share. `hostId` is missing while it is made; `seats` is how many agents may work on it at once.
public struct SandboxMachine: Codable, Hashable, Sendable {
    public var hostId: String?
    public var name: String
    public var vcpus: Int
    public var memMiB: Int
    public var hourly: Double
    public var seats: Int
    public var working: Int
    public var paused: Bool?
    public init(hostId: String? = nil, name: String, vcpus: Int, memMiB: Int, hourly: Double, seats: Int, working: Int, paused: Bool? = nil) {
        self.hostId = hostId
        self.name = name
        self.vcpus = vcpus
        self.memMiB = memMiB
        self.hourly = hourly
        self.seats = seats
        self.working = working
        self.paused = paused
    }
}

/// Where the next session goes: `action` is join, wake, make or full.
public struct SandboxNext: Codable, Hashable, Sendable {
    public var action: String
    public var name: String
    public init(action: String, name: String) {
        self.action = action
        self.name = name
    }
}

/// `sandbox.machines`: every machine, and where the next session goes.
public struct SandboxMachines: Codable, Hashable, Sendable {
    public var machines: [SandboxMachine]
    public var next: SandboxNext
    public init(machines: [SandboxMachine], next: SandboxNext) {
        self.machines = machines
        self.next = next
    }
}
