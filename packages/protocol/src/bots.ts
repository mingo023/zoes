import { Schema } from "effect";
import { PhoneAccess } from "./launch.js";
import { LocalId } from "./locals.js";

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
  verb("bots.thread.done", { agentId: Schema.NonEmptyString, done: Schema.Boolean }),
  verb("bots.thread.delete", { agentId: Schema.NonEmptyString }),
] as const;

export const BotsServer = [
  /** Sent whole on hello and on each change. `done` are the threads marked done, by agent id. */
  Schema.Struct({ type: Schema.Literal("bots.list"), bots: Schema.Array(Bot), done: Schema.Array(Schema.String) }),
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
