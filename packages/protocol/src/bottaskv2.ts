import { Schema } from "effect";
import { BotProof } from "./bots.js";
import { CheckRun } from "./gh.js";
import { GitDiffBody, LogCommit } from "./git.js";
import { TurnUsage } from "./timeline.js";

/** Bot tasks: the bottask.* verbs, bot.starters and the bottask.changed push. */
export const CAP_BOT_TASKS_V2 = "bot.tasks.v2";

/** `error.code` when a change names a revision the task has moved past. */
export const CODE_STALE = "stale";

/** The states of a task. A client draws one it doesn't know as its plain text, as it does a reason or an action. */
export const WORK_STATES = ["planned", "working", "needs", "review", "approved", "closed"] as const;

/** A comment on one line of a task's diff. */
export const WorkNote = Schema.Struct({
  branchId: Schema.String,
  path: Schema.String,
  side: Schema.Literal("old", "new"),
  line: Schema.Int,
  head: Schema.String,
  snippet: Schema.String,
  text: Schema.String,
});
export type WorkNote = typeof WorkNote.Type;

/** A task in the list. `project` is its project as a bot's `projects` have it; `copy` says `host`, which is offline, last said it. */
export const WorkRow = Schema.Struct({
  botId: Schema.String,
  taskId: Schema.String,
  title: Schema.String,
  state: Schema.String,
  reason: Schema.String,
  reasonText: Schema.String,
  /** The branch a `branch_elsewhere` or `branch_gone` reason is about, else "". */
  reasonBranch: Schema.String,
  stateAt: Schema.Number,
  createdAt: Schema.Number,
  origin: Schema.String,
  originName: Schema.String,
  project: Schema.String,
  projectName: Schema.String,
  round: Schema.Int,
  preview: Schema.String,
  queue: Schema.optional(Schema.Struct({ position: Schema.Int, of: Schema.Int })),
  changedSince: Schema.Boolean,
  quiet: Schema.Boolean,
  host: Schema.String,
  copy: Schema.Boolean,
});
export type WorkRow = typeof WorkRow.Type;

export const WorkCounts = Schema.Struct({
  planned: Schema.Int,
  working: Schema.Int,
  needs: Schema.Int,
  review: Schema.Int,
  approved: Schema.Int,
  closed: Schema.Int,
});
export type WorkCounts = typeof WorkCounts.Type;

/** A linked host with bots; `state` is online, connecting, offline or outdated. */
export const WorkHost = Schema.Struct({ host: Schema.String, name: Schema.String, state: Schema.String, updatedAt: Schema.Number });
export type WorkHost = typeof WorkHost.Type;

export const WorkCheck = Schema.Struct({
  criterion: Schema.String,
  text: Schema.String,
  status: Schema.String,
  how: Schema.optional(Schema.String),
  command: Schema.optional(Schema.String),
  commit: Schema.optional(Schema.String),
  outdated: Schema.optional(Schema.Boolean),
  /** "seen" or "word"; "" for an unchecked one. */
  source: Schema.String,
  runId: Schema.optional(Schema.String),
  itemId: Schema.optional(Schema.String),
});
export type WorkCheck = typeof WorkCheck.Type;

export const WorkHandin = Schema.Struct({
  id: Schema.String,
  round: Schema.Int,
  at: Schema.Number,
  by: Schema.String,
  summary: Schema.String,
  decisions: Schema.Array(Schema.String),
  open: Schema.Array(Schema.String),
  claimedPr: Schema.Boolean,
  checks: Schema.Array(WorkCheck),
});
export type WorkHandin = typeof WorkHandin.Type;

/** `fileId` for an image or file, `url` for a link, `command` and `output` for output. */
export const WorkProof = Schema.Struct({
  id: Schema.String,
  round: Schema.Int,
  kind: Schema.String,
  caption: Schema.String,
  name: Schema.optional(Schema.String),
  size: Schema.optional(Schema.Number),
  fileId: Schema.optional(Schema.String),
  url: Schema.optional(Schema.String),
  command: Schema.optional(Schema.String),
  output: Schema.optional(Schema.String),
  by: Schema.String,
  at: Schema.Number,
});
export type WorkProof = typeof WorkProof.Type;

/** A session's open question or permission, answered with permission.resolve. */
export const WorkOpenAsk = Schema.Struct({ requestId: Schema.String, agentId: Schema.String, actor: Schema.String, kind: Schema.String, at: Schema.Number });
export type WorkOpenAsk = typeof WorkOpenAsk.Type;

/** One session's part in a task. No `usage` means its agent reported none; `endedAt` is 0 while it runs. */
export const WorkRun = Schema.Struct({
  id: Schema.String,
  kind: Schema.String,
  actor: Schema.String,
  name: Schema.String,
  agent: Schema.String,
  state: Schema.String,
  round: Schema.Int,
  sessionId: Schema.String,
  sessionOpen: Schema.Boolean,
  tree: Schema.String,
  treeOpen: Schema.Boolean,
  branch: Schema.String,
  workerId: Schema.String,
  startedAt: Schema.Number,
  endedAt: Schema.Number,
  workedMs: Schema.Number,
  usage: Schema.optional(TurnUsage),
  report: Schema.String,
  error: Schema.String,
  continued: Schema.Boolean,
  logGone: Schema.Boolean,
});
export type WorkRun = typeof WorkRun.Type;

export const WorkFinding = Schema.Struct({
  id: Schema.String,
  runId: Schema.String,
  agent: Schema.String,
  branchId: Schema.String,
  path: Schema.String,
  line: Schema.Int,
  side: Schema.String,
  text: Schema.String,
  outdated: Schema.Boolean,
});
export type WorkFinding = typeof WorkFinding.Type;

export const WorkGet = Schema.Struct({
  type: Schema.Literal("bottask.get"),
  id: Schema.String,
  botId: Schema.String,
  taskId: Schema.String,
  row: WorkRow,
  request: Schema.Struct({
    text: Schema.String,
    criteria: Schema.Array(Schema.Struct({ id: Schema.String, text: Schema.String })),
    files: Schema.Array(Schema.Struct({ fileId: Schema.String, name: Schema.String, path: Schema.String })),
  }),
  revision: Schema.String,
  /** Changes with the active runs and each branch's unmerged commits; stop and close may name it. */
  runsRevision: Schema.String,
  rounds: Schema.Array(Schema.Struct({ round: Schema.Int, handinId: Schema.String, at: Schema.Number, by: Schema.String })),
  handin: Schema.optional(WorkHandin),
  proof: Schema.Array(WorkProof),
  asks: Schema.optional(Schema.Array(WorkOpenAsk)),
  runs: Schema.Array(WorkRun),
  totals: Schema.Struct({ workedMs: Schema.Number, usage: Schema.optional(TurnUsage), reported: Schema.Int, runs: Schema.Int }),
  findings: Schema.optional(Schema.Array(WorkFinding)),
  memory: Schema.optional(Schema.Array(Schema.Struct({ id: Schema.String, quote: Schema.String, text: Schema.String, project: Schema.String }))),
  latest: Schema.optional(Schema.Struct({ text: Schema.String, at: Schema.Number })),
  lastReply: Schema.String,
  skipped: Schema.Int,
  decision: Schema.optional(Schema.Struct({ kind: Schema.String, round: Schema.Int, at: Schema.Number })),
  commentCount: Schema.Int,
  unmerged: Schema.Int,
  unmergedBranches: Schema.Array(Schema.Struct({ branch: Schema.String, unmerged: Schema.Int })),
  /** What the task's state allows now. */
  actions: Schema.Array(Schema.String),
  copy: Schema.Boolean,
  updatedAt: Schema.Number,
});
export type WorkGet = typeof WorkGet.Type;

/** A branch's pull request; `problem` is as bot.proof's, or "". */
export const WorkPRState = Schema.Struct({
  repo: Schema.String,
  number: Schema.Int,
  url: Schema.String,
  state: Schema.String,
  draft: Schema.Boolean,
  runs: Schema.Array(CheckRun),
  problem: Schema.String,
});
export type WorkPRState = typeof WorkPRState.Type;

/** One branch's changes; a commit's `at` is unix seconds, and `more` says `files` was cut. */
export const WorkBranch = Schema.Struct({
  id: Schema.String,
  branch: Schema.String,
  base: Schema.String,
  head: Schema.String,
  source: Schema.String,
  commits: Schema.Array(LogCommit),
  files: Schema.Array(Schema.Struct({ path: Schema.String, status: Schema.String, added: Schema.Int, removed: Schema.Int })),
  uncommitted: Schema.Array(Schema.Struct({ path: Schema.String, status: Schema.String })),
  pr: Schema.optional(WorkPRState),
  more: Schema.optional(Schema.Boolean),
});
export type WorkBranch = typeof WorkBranch.Type;

export const WorkEvent = Schema.Struct({
  id: Schema.String,
  at: Schema.Number,
  kind: Schema.String,
  actor: Schema.Struct({ kind: Schema.String, name: Schema.String }),
  runId: Schema.String,
  round: Schema.Int,
  text: Schema.String,
  file: Schema.String,
  result: Schema.String,
  requestId: Schema.String,
});
export type WorkEvent = typeof WorkEvent.Type;

/** `author` is "owner" or a bot's id. */
export const WorkComment = Schema.Struct({
  id: Schema.String,
  round: Schema.Int,
  kind: Schema.String,
  author: Schema.String,
  name: Schema.String,
  at: Schema.Number,
  text: Schema.String,
  notes: Schema.optional(Schema.Array(WorkNote)),
});
export type WorkComment = typeof WorkComment.Type;

export const BotStarter = Schema.Struct({ key: Schema.String, name: Schema.String, purpose: Schema.String, schedule: Schema.optional(Schema.String) });
export type BotStarter = typeof BotStarter.Type;

const Ref = { id: Schema.String, botId: Schema.String };
const TaskRef = { ...Ref, taskId: Schema.String };
/** `requestId` is kept across retries: the same one gets the first answer again. */
const Change = { ...TaskRef, requestId: Schema.String };
const Page = { cursor: Schema.optional(Schema.String), limit: Schema.optional(Schema.Int) };
const Scope = Schema.optional(Schema.Literal("all", "round"));
const Strings = Schema.optional(Schema.Array(Schema.String));

export const BotTaskClient = [
  Schema.Struct({ type: Schema.Literal("bot.starters"), id: Schema.String }),
  /** A page of tasks; any one without `unwatch` starts this connection's watch. */
  Schema.Struct({
    type: Schema.Literal("bottask.list"),
    id: Schema.String,
    botIds: Strings,
    taskIds: Strings,
    projects: Strings,
    states: Schema.optional(Schema.Array(Schema.Literal(...WORK_STATES))),
    query: Schema.optional(Schema.String),
    countOnly: Schema.optional(Schema.Boolean),
    unwatch: Schema.optional(Schema.Boolean),
    ...Page,
  }),
  Schema.Struct({ type: Schema.Literal("bottask.get"), ...TaskRef, round: Schema.optional(Schema.Int) }),
  Schema.Struct({ type: Schema.Literal("bottask.changes"), ...TaskRef, round: Schema.optional(Schema.Int), scope: Scope }),
  Schema.Struct({
    type: Schema.Literal("bottask.diff"),
    ...TaskRef,
    branchId: Schema.String,
    path: Schema.String,
    scope: Scope,
    uncommitted: Schema.optional(Schema.Boolean),
  }),
  Schema.Struct({ type: Schema.Literal("bottask.activity"), ...TaskRef, ...Page }),
  Schema.Struct({ type: Schema.Literal("bottask.comments"), ...TaskRef, ...Page }),
  Schema.Struct({ type: Schema.Literal("bottask.file"), ...TaskRef, fileId: Schema.String }),
  Schema.Struct({ type: Schema.Literal("bottask.pr"), ...TaskRef, branchId: Schema.String }),
  Schema.Struct({
    type: Schema.Literal("bottask.create"),
    ...Ref,
    requestId: Schema.String,
    project: Schema.optional(Schema.String),
    text: Schema.String,
    criteria: Strings,
    fileIds: Strings,
    /** The suggestion this accepts. */
    suggestionId: Schema.optional(Schema.String),
  }),
  Schema.Struct({ type: Schema.Literal("bottask.start"), ...Change }),
  /** `before` is a planned task of the bot, or "" for last. */
  Schema.Struct({ type: Schema.Literal("bottask.move"), ...Change, before: Schema.String }),
  Schema.Struct({ type: Schema.Literal("bottask.approve"), ...Change, revision: Schema.String }),
  Schema.Struct({
    type: Schema.Literal("bottask.sendback"),
    ...Change,
    revision: Schema.String,
    text: Schema.optional(Schema.String),
    notes: Schema.optional(Schema.Array(WorkNote)),
  }),
  Schema.Struct({ type: Schema.Literal("bottask.comment"), ...Change, text: Schema.String }),
  Schema.Struct({ type: Schema.Literal("bottask.stop"), ...Change, revision: Schema.optional(Schema.String), runsRevision: Schema.optional(Schema.String) }),
  Schema.Struct({ type: Schema.Literal("bottask.close"), ...Change, revision: Schema.optional(Schema.String), runsRevision: Schema.optional(Schema.String) }),
  Schema.Struct({ type: Schema.Literal("bottask.reopen"), ...Change }),
  Schema.Struct({ type: Schema.Literal("bottask.retry"), ...Change }),
  Schema.Struct({ type: Schema.Literal("bottask.delete"), ...Change }),
  Schema.Struct({ type: Schema.Literal("bottask.review"), ...Change, branchId: Schema.String, agent: Schema.String }),
  Schema.Struct({
    type: Schema.Literal("bottask.merge"),
    ...Change,
    revision: Schema.String,
    branchId: Schema.String,
    number: Schema.Int,
    proofRevision: Schema.String,
  }),
] as const;

export const BotTaskServer = [
  Schema.Struct({ type: Schema.Literal("bot.starters"), id: Schema.String, starters: Schema.Array(BotStarter) }),
  Schema.Struct({
    type: Schema.Literal("bottask.list"),
    id: Schema.String,
    rows: Schema.Array(WorkRow),
    counts: WorkCounts,
    hosts: Schema.Array(WorkHost),
    cursor: Schema.String,
  }),
  WorkGet,
  Schema.Struct({
    type: Schema.Literal("bottask.changes"),
    ...TaskRef,
    scope: Schema.String,
    rewritten: Schema.Boolean,
    added: Schema.Int,
    removed: Schema.Int,
    branches: Schema.Array(WorkBranch),
    noPr: Schema.Boolean,
    copy: Schema.Boolean,
  }),
  Schema.Struct({ type: Schema.Literal("bottask.diff"), ...TaskRef, branchId: Schema.String, diff: GitDiffBody }),
  Schema.Struct({ type: Schema.Literal("bottask.activity"), ...TaskRef, cursor: Schema.String, events: Schema.Array(WorkEvent) }),
  Schema.Struct({ type: Schema.Literal("bottask.comments"), ...TaskRef, cursor: Schema.String, comments: Schema.Array(WorkComment) }),
  /** `data` is base64. */
  Schema.Struct({ type: Schema.Literal("bottask.file"), ...TaskRef, fileId: Schema.String, name: Schema.String, data: Schema.String }),
  Schema.Struct({ type: Schema.Literal("bottask.pr"), ...TaskRef, branchId: Schema.String, proof: BotProof }),
  /** The answer to every change; no `row` after a delete. */
  Schema.Struct({ type: Schema.Literal("bottask.done"), ...TaskRef, row: Schema.optional(WorkRow) }),
  /** What to read again; an empty `botId` or `taskId` means everything. */
  Schema.Struct({ type: Schema.Literal("bottask.changed"), botId: Schema.String, taskId: Schema.String, sections: Schema.Array(Schema.String) }),
] as const;
