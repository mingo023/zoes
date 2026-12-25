extension ClientMessage {
    /// `key` is the user's Instabox API key.
    public struct SandboxConnect: Codable, Hashable, Sendable {
        public var key: String
        public init(key: String) {
            self.key = key
        }
    }

    /// `provider` is claude or github.
    public struct SandboxSigninStart: Codable, Hashable, Sendable {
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

/// A size the account may make: `hourly` is dollars while it runs, `chosen` the one new sandboxes get.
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

/// `sandbox.account`: `claude` and `github` say whether new sandboxes sign in to each.
public struct SandboxAccount: Codable, Hashable, Sendable {
    public var connected: Bool
    public var name: String?
    public var free: Bool?
    public var claude: Bool?
    public var github: Bool?
    public var sizes: [SandboxSize]
    public init(connected: Bool, name: String? = nil, free: Bool? = nil, claude: Bool? = nil, github: Bool? = nil, sizes: [SandboxSize]) {
        self.connected = connected
        self.name = name
        self.free = free
        self.claude = claude
        self.github = github
        self.sizes = sizes
    }
}

/// `sandbox.signin`: the address to open in a browser, and for GitHub the code to type there.
public struct SandboxSignin: Codable, Hashable, Sendable {
    public var provider: String
    public var url: String
    public var code: String?
    public init(provider: String, url: String, code: String? = nil) {
        self.provider = provider
        self.url = url
        self.code = code
    }
}

/// What a sandbox holds that is on no remote.
public struct SandboxWork: Codable, Hashable, Sendable {
    public var files: Int
    public var commits: Int
    public init(files: Int, commits: Int) {
        self.files = files
        self.commits = commits
    }
}

/// One session's cloud machine.
public struct Sandbox: Codable, Hashable, Sendable {
    public var requestId: String
    /// starting, failed, started or deleted.
    public var state: String
    /// creating, signing_in, copying or launching, while starting or failed.
    public var step: String?
    public var reason: String?
    public var code: String?
    public var hostId: String?
    public var agentId: String?
    public var project: String
    public var branch: String?
    public var provider: String
    public var prompt: String?
    public var vcpus: Int
    public var memMiB: Int
    public var hourly: Double
    /// When it began to run, in milliseconds; missing while paused.
    public var since: Int64?
    /// Missing while nobody knows.
    public var work: SandboxWork?
    /// Idle for long enough to delete, but for its `work`.
    public var kept: Bool?
    public init(requestId: String, state: String, step: String? = nil, reason: String? = nil, code: String? = nil, hostId: String? = nil, agentId: String? = nil, project: String, branch: String? = nil, provider: String, prompt: String? = nil, vcpus: Int, memMiB: Int, hourly: Double, since: Int64? = nil, work: SandboxWork? = nil, kept: Bool? = nil) {
        self.requestId = requestId
        self.state = state
        self.step = step
        self.reason = reason
        self.code = code
        self.hostId = hostId
        self.agentId = agentId
        self.project = project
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
