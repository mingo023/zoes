import { Schema } from "effect";
import { PhoneAccess } from "./launch.js";
import { LocalId } from "./locals.js";
import { PermissionRequest, TimelineItem } from "./timeline.js";

export const CAP_BOTS = "bots.v3";

/** A teammate with one lasting main chat. */
export const Bot = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  /** The path of the project it works on; absent for none. */
  project: Schema.optional(Schema.String),
  provider: Schema.String,
  model: Schema.optional(Schema.String),
  effort: Schema.optional(Schema.String),
  access: PhoneAccess,
  /** Its main chat; absent until that has started. */
  agentId: Schema.optional(Schema.String),
  /** A paused bot takes no message and skips its automations. */
  paused: Schema.optional(Schema.Boolean),
  /** Tell the user when one of its threads needs them, and when one is done. */
  notifyNeeds: Schema.optional(Schema.Boolean),
  notifyDone: Schema.optional(Schema.Boolean),
});
export type Bot = typeof Bot.Type;

/** One thing a bot remembers. The id is its text's. */
export const MemoryLine = Schema.Struct({
  id: Schema.String,
  text: Schema.String,
  /** Who wrote it; absent when the file was edited by hand. */
  by: Schema.optional(Schema.Literal("user", "bot")),
  /** The session it was written in. */
  agentId: Schema.optional(Schema.String),
  at: Schema.optional(Schema.Number),
});
export type MemoryLine = typeof MemoryLine.Type;

/** One piece of a bot's work, with its own chat, session and worktree. */
export const BotThread = Schema.Struct({
  id: Schema.String,
  botId: Schema.String,
  /** The session that runs it; absent until that has started. */
  agentId: Schema.optional(Schema.String),
  /** Why it never started; it has no session then. */
  error: Schema.optional(Schema.String),
  /** Empty for the session's own. */
  title: Schema.String,
  done: Schema.optional(Schema.Boolean),
  createdAt: Schema.Number,
});
export type BotThread = typeof BotThread.Type;

/** How the user answered an ask. */
export const BotAnswer = Schema.Struct({
  decision: Schema.String,
  option: Schema.optional(Schema.String),
  message: Schema.optional(Schema.String),
  answers: Schema.optional(Schema.Record({ key: Schema.String, value: Schema.String })),
});
export type BotAnswer = typeof BotAnswer.Type;

/** One message of a bot's main chat or of a thread. One that comes again with the same id changed. */
export const BotMessage = Schema.Struct({
  id: Schema.String,
  seq: Schema.Number,
  /** The thread it was said in; absent in the main chat. */
  threadId: Schema.optional(Schema.String),
  /** A thread's message that the main chat shows too: its brief, on its card, its answers, asks and end. */
  main: Schema.optional(Schema.Boolean),
  /** `bot` is the agent of the chat it is in; `main` the main chat and `thread` another thread, writing in this one. */
  from: Schema.Literal("user", "bot", "main", "thread", "automation"),
  /** `threads` shows the threads a turn started, `passed` the `text` given on to one, `ended` one that ended without an answer. */
  kind: Schema.Literal("text", "threads", "passed", "ask", "ended"),
  /** The automation's name. */
  title: Schema.optional(Schema.String),
  text: Schema.optional(Schema.String),
  at: Schema.Number,
  /** The threads it is about. */
  threadIds: Schema.optional(Schema.Array(Schema.String)),
  /** How many tool calls came before it; bots.steps.get returns them. */
  steps: Schema.optional(Schema.Number),
  /** A thread's answer the main chat was told of. */
  told: Schema.optional(Schema.Boolean),
  /** A user's message the bot didn't get, for the reason in `error`. */
  unsent: Schema.optional(Schema.Boolean),
  error: Schema.optional(Schema.String),
  /** Open until `closed`; closed without an answer it went away. */
  ask: Schema.optional(PermissionRequest),
  closed: Schema.optional(Schema.Boolean),
  answer: Schema.optional(BotAnswer),
});
export type BotMessage = typeof BotMessage.Type;

const verb = <T extends string, F extends Schema.Struct.Fields>(type: T, fields: F) =>
  Schema.Struct({ type: Schema.Literal(type), id: Schema.String, botId: LocalId, ...fields });

export const BotsClient = [
  /** The client picks botId, so a retry makes no second bot. */
  verb("bots.create", {
    name: Schema.NonEmptyString,
    /** Becomes the bot's first soul. */
    purpose: Schema.optional(Schema.String),
    project: Schema.optional(Schema.String),
    provider: Schema.NonEmptyString,
    model: Schema.optional(Schema.String),
    effort: Schema.optional(Schema.String),
    access: PhoneAccess,
  }),
  /** Absent fields stay as they are; an empty project is none. */
  verb("bots.update", {
    name: Schema.optional(Schema.NonEmptyString),
    project: Schema.optional(Schema.String),
    provider: Schema.optional(Schema.String),
    model: Schema.optional(Schema.String),
    effort: Schema.optional(Schema.String),
    access: Schema.optional(PhoneAccess),
    notifyNeeds: Schema.optional(Schema.Boolean),
    notifyDone: Schema.optional(Schema.Boolean),
  }),
  verb("bots.pause", { paused: Schema.Boolean }),
  verb("bots.delete", {}),
  verb("bots.memory.get", {}),
  verb("bots.soul.set", { text: Schema.String }),
  /** Without lineId it adds a line; with it, it replaces that line, or forgets it when text is empty. */
  verb("bots.memory.set", { lineId: Schema.optional(Schema.String), text: Schema.String }),
  verb("bots.memory.undo", { lineId: Schema.NonEmptyString }),
  verb("bots.thread.done", { threadId: Schema.NonEmptyString, done: Schema.Boolean }),
  verb("bots.thread.rename", { threadId: Schema.NonEmptyString, title: Schema.NonEmptyString }),
  verb("bots.thread.delete", { threadId: Schema.NonEmptyString }),
  /** The newest messages of the thread, or of the main chat without one; `before` is the seq of the oldest one held. */
  verb("bots.chat.get", {
    threadId: Schema.optional(Schema.String),
    before: Schema.optional(Schema.Number),
    limit: Schema.optional(Schema.Int.pipe(Schema.between(1, 200))),
  }),
  /** The client picks messageId, so a retry says nothing twice. */
  verb("bots.send", { threadId: Schema.optional(Schema.String), messageId: LocalId, text: Schema.NonEmptyString }),
  verb("bots.stop", { threadId: Schema.optional(Schema.String) }),
  verb("bots.steps.get", { messageId: Schema.NonEmptyString }),
] as const;

export const BotsServer = [
  /** Sent whole on hello and on each change. */
  Schema.Struct({ type: Schema.Literal("bots.list"), bots: Schema.Array(Bot), threads: Schema.Array(BotThread) }),
  /** Oldest message first; `older` says there are more before them. */
  Schema.Struct({
    type: Schema.Literal("bots.chat"),
    id: Schema.String,
    botId: Schema.String,
    threadId: Schema.optional(Schema.String),
    messages: Schema.Array(BotMessage),
    older: Schema.Boolean,
  }),
  /** A message added or changed. */
  Schema.Struct({ type: Schema.Literal("bots.message"), botId: Schema.String, message: BotMessage }),
  /** What the thread, or the main chat without one, does now: its latest thought, or the tool call it runs. No item is
   * nothing that has a name. Sent on hello for each at work, and on each change. */
  Schema.Struct({
    type: Schema.Literal("bots.doing"),
    botId: Schema.String,
    threadId: Schema.optional(Schema.String),
    item: Schema.optional(TimelineItem),
  }),
  Schema.Struct({
    type: Schema.Literal("bots.steps"),
    id: Schema.String,
    botId: Schema.String,
    messageId: Schema.String,
    items: Schema.Array(TimelineItem),
  }),
  Schema.Struct({ type: Schema.Literal("bots.created"), id: Schema.String, botId: Schema.String, agentId: Schema.String }),
  Schema.Struct({
    type: Schema.Literal("bots.memory"),
    id: Schema.String,
    botId: Schema.String,
    soul: Schema.String,
    lines: Schema.Array(MemoryLine),
  }),
  Schema.Struct({ type: Schema.Literal("bots.memory.changed"), botId: Schema.String }),
] as const;
