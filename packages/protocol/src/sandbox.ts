import { Schema } from "effect";
import { LaunchSpec } from "./launch.js";

/** Sandboxes, for owner conns only: a cloud machine made for one session and deleted with it. */
export const CAP_SANDBOX = "sandbox.v1";

/** An error code: the verb needs a provider connected first, or its key no longer works. */
export const CODE_NO_SANDBOX_ACCOUNT = "sandbox_not_connected";
/** An error code: a sign-in for new sandboxes that didn't finish, or can't start. */
export const CODE_SANDBOX_SIGNIN = "sandbox_signin";
/** An error code: a vendor login on a host that couldn't start, or a sandbox whose start waits for one. */
export const CODE_AGENT_LOGIN = "agent_login";

/** The agents whose own login can run on a host. */
export const AgentLoginProvider = Schema.Literal("claude", "codex");
/** The logins new sandboxes share. */
export const SandboxLogin = Schema.Literal("claude", "github");

/** `hourly` is dollars while it runs; `chosen` is the size new sandboxes get. */
export const SandboxSize = Schema.Struct({ vcpus: Schema.Int, memMiB: Schema.Int, hourly: Schema.Number, chosen: Schema.Boolean });

/** What a sandbox holds that is on no remote. */
export const SandboxWork = Schema.Struct({ files: Schema.Int, commits: Schema.Int });

/** One session's machine; `requestId` is the `sandbox.start` that made it, `hostId` the linked host it is. */
export const Sandbox = Schema.Struct({
  requestId: Schema.String,
  /** `deleted` is one Zoes deleted, until the user has heard and `sandbox.delete` forgets it. */
  state: Schema.Literal("starting", "failed", "started", "deleted"),
  /** Set while it starts, or where that failed. */
  step: Schema.optional(Schema.Literal("creating", "signing_in", "copying", "launching")),
  reason: Schema.optional(Schema.String),
  code: Schema.optional(Schema.String),
  hostId: Schema.optional(Schema.String),
  agentId: Schema.optional(Schema.String),
  project: Schema.String,
  branch: Schema.optional(Schema.String),
  provider: Schema.String,
  prompt: Schema.optional(Schema.String),
  vcpus: Schema.Int,
  memMiB: Schema.Int,
  hourly: Schema.Number,
  /** When it began to run, in milliseconds; missing while it is paused. */
  since: Schema.optional(Schema.Int),
  /** Missing while nobody knows. */
  work: Schema.optional(SandboxWork),
  /** Idle for long enough to delete, but for its `work`. */
  kept: Schema.optional(Schema.Boolean),
});
export type Sandbox = typeof Sandbox.Type;

const ref = { id: Schema.String, requestId: Schema.NonEmptyString };

export const SandboxClient = [
  /** Answered with `sandbox.account`, as connect, disconnect and size are. */
  Schema.Struct({ type: Schema.Literal("sandbox.status"), id: Schema.String }),
  /** `key` is the user's Instabox API key. */
  Schema.Struct({ type: Schema.Literal("sandbox.connect"), id: Schema.String, key: Schema.NonEmptyString }),
  Schema.Struct({ type: Schema.Literal("sandbox.disconnect"), id: Schema.String }),
  /** Answered with `sandbox.signin`; ends in a `sandbox.account` push, or an error with this id. A new one replaces the old. */
  Schema.Struct({ type: Schema.Literal("sandbox.signin"), id: Schema.String, provider: SandboxLogin }),
  Schema.Struct({ type: Schema.Literal("sandbox.signin.cancel"), id: Schema.String }),
  Schema.Struct({ type: Schema.Literal("sandbox.size"), id: Schema.String, vcpus: Schema.Int, memMiB: Schema.Int }),
  /** Answered with an ack; `sandbox.update` pushes follow it. `spec`'s project is a folder on this machine, and its checkout a new worktree. */
  Schema.Struct({ type: Schema.Literal("sandbox.start"), ...ref, spec: LaunchSpec, archiveDir: Schema.optional(Schema.String) }),
  /** Goes on with a failed start from the step that failed. */
  Schema.Struct({ type: Schema.Literal("sandbox.retry"), ...ref }),
  /** Answered with `sandbox.update`, its `work` looked at afresh when the sandbox is up. */
  Schema.Struct({ type: Schema.Literal("sandbox.check"), ...ref }),
  /** Deletes the machine and everything on it, or forgets one already deleted. */
  Schema.Struct({ type: Schema.Literal("sandbox.delete"), ...ref }),
  Schema.Struct({ type: Schema.Literal("host.wake"), id: Schema.String, hostId: Schema.NonEmptyString }),
  Schema.Struct({ type: Schema.Literal("host.sleep"), id: Schema.String, hostId: Schema.NonEmptyString }),
  /** Answered with `host.agent_login` and its address; ends in a `host.agent_login.done` push. One per host; a new one replaces the old. */
  Schema.Struct({ type: Schema.Literal("host.agent_login"), id: Schema.String, hostId: Schema.NonEmptyString, provider: AgentLoginProvider }),
  /** Answered with an ack; the login's `host.agent_login.done` says it was cancelled. */
  Schema.Struct({ type: Schema.Literal("host.agent_login.cancel"), id: Schema.String, hostId: Schema.NonEmptyString }),
] as const;

export const SandboxServer = [
  /** `claude` and `github` say whether new sandboxes sign in to each. A `free` account pays nothing and has room for one sandbox. Also pushed, without an id, when the account changes. */
  Schema.Struct({
    type: Schema.Literal("sandbox.account"),
    id: Schema.optional(Schema.String),
    connected: Schema.Boolean,
    name: Schema.optional(Schema.String),
    free: Schema.optional(Schema.Boolean),
    claude: Schema.optional(Schema.Boolean),
    github: Schema.optional(Schema.Boolean),
    sizes: Schema.Array(SandboxSize),
  }),
  /** The address to open in a browser, and for GitHub the code to type there. */
  Schema.Struct({ type: Schema.Literal("sandbox.signin"), id: Schema.String, provider: SandboxLogin, url: Schema.String, code: Schema.optional(Schema.String) }),
  /** Every sandbox: after hello, and when one goes. */
  Schema.Struct({ type: Schema.Literal("sandbox.list"), sandboxes: Schema.Array(Sandbox) }),
  Schema.Struct({ type: Schema.Literal("sandbox.update"), id: Schema.optional(Schema.String), sandbox: Sandbox }),
  /** The address that signs the provider in on the host, once opened in a browser on this machine. */
  Schema.Struct({ type: Schema.Literal("host.agent_login"), id: Schema.String, hostId: Schema.String, provider: AgentLoginProvider, url: Schema.String }),
  /** The login on a host ended; `message` says why when it didn't work. */
  Schema.Struct({
    type: Schema.Literal("host.agent_login.done"),
    hostId: Schema.String,
    provider: AgentLoginProvider,
    ok: Schema.Boolean,
    message: Schema.optional(Schema.String),
  }),
] as const;
