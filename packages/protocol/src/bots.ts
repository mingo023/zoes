import { Schema } from "effect";

/**
 * Generic bots, read side: `bot.list` and `group.list`, sent whole on hello and on each change, only to a
 * connection that offers this cap. `bots.v1` (the team verbs and `team.list`) keeps working beside it.
 */
export const CAP_BOTS_V2 = "bots.v2";

/** `error.code` when a bot hands work to a bot outside every group it shares. */
export const CODE_NOT_A_MEMBER = "not_a_member";
/** `error.code` when a hand-off would make the chain deeper than the limit. */
export const CODE_CHAIN_TOO_DEEP = "chain_too_deep";
/** `error.code` when a hand-off would reach a bot already in the chain. */
export const CODE_CHAIN_LOOP = "chain_loop";

/**
 * A bot: a named agent with its own soul, memory and mode. `project` is the project's path, absent for a bot of no
 * project. `access` is its mode (ask, edits, auto, full), a plain string so a mode added later never breaks a decode.
 * `terminalId` is its home chat.
 */
export const BotInfo = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  project: Schema.optional(Schema.String),
  template: Schema.optional(Schema.String),
  model: Schema.optional(Schema.String),
  effort: Schema.optional(Schema.String),
  access: Schema.String,
  githubIdentity: Schema.optional(Schema.String),
  paused: Schema.optional(Schema.Boolean),
  terminalId: Schema.optional(Schema.String),
  createdAt: Schema.Number,
});
export type BotInfo = typeof BotInfo.Type;

/** A group of bots working together; `members` are bot ids in order, `githubIdentity` "" when it inherits. */
export const GroupInfo = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  project: Schema.optional(Schema.String),
  template: Schema.optional(Schema.String),
  leadBotId: Schema.optional(Schema.String),
  githubIdentity: Schema.String,
  members: Schema.Array(Schema.String),
  createdAt: Schema.Number,
});
export type GroupInfo = typeof GroupInfo.Type;

export const BotServer = [
  Schema.Struct({ type: Schema.Literal("bot.list"), bots: Schema.Array(BotInfo) }),
  Schema.Struct({ type: Schema.Literal("group.list"), groups: Schema.Array(GroupInfo) }),
] as const;
