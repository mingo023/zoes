import { Schema } from "effect";
import { PhoneAccess } from "./launch.js";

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
  /** An emoji; absent for the bot's initials on a colour tile. */
  avatar: Schema.optional(Schema.String),
  /** True until the bot's first-run setup is done. */
  firstRun: Schema.optional(Schema.Boolean),
  createdAt: Schema.Number,
  /** The bot's MCP servers by name, in order; never their config or secrets. */
  connectors: Schema.optional(Schema.Array(Schema.String)),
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

/** `error.code` when bot.create, bot.update or draft.accept names a bot the way another bot on the host is named. */
export const CODE_BOT_EXISTS = "bot_exists";
/** `error.code` when a verb names a bot that does not exist. */
export const CODE_UNKNOWN_BOT = "unknown_bot";
/** `error.code` when a verb names a group that does not exist. */
export const CODE_UNKNOWN_GROUP = "unknown_group";
/** `error.code` when bot.file.write's `baseRevision` is not the file's revision now; `detail` is the revision now. */
export const CODE_STALE_FILE = "stale_file";
/** `error.code` when draft.accept or draft.dismiss names a draft that is accepted, dismissed, expired or gone. */
export const CODE_DRAFT_GONE = "draft_gone";
/** `error.code` when `githubIdentity: "owner"` comes without `ackOwnLogin: true`. */
export const CODE_OWN_LOGIN_NOT_ACKNOWLEDGED = "own_login_not_acknowledged";

/** A group's GitHub identity: the bots' App or the owner's own login. */
export const GroupIdentity = Schema.Literal("app", "owner");
/** A bot's GitHub identity; "" inherits its group's. */
export const BotIdentity = Schema.Literal("", "app", "owner");

/** bot.update's change: an absent field stays as it is. `allTools` puts `tools` back to every tool. */
export const BotPatch = Schema.Struct({
  name: Schema.optional(Schema.String),
  project: Schema.optional(Schema.String),
  model: Schema.optional(Schema.String),
  effort: Schema.optional(Schema.String),
  access: Schema.optional(PhoneAccess),
  githubIdentity: Schema.optional(BotIdentity),
  avatar: Schema.optional(Schema.String),
  paused: Schema.optional(Schema.Boolean),
  askers: Schema.optional(Schema.Array(Schema.String)),
  tools: Schema.optional(Schema.Array(Schema.String)),
  allTools: Schema.optional(Schema.Boolean),
  disallowedTools: Schema.optional(Schema.Array(Schema.String)),
});
export type BotPatch = typeof BotPatch.Type;

/** group.update's change: `members` replaces the list in order; `leadBotId: ""` leaves the group with no lead. */
export const GroupPatch = Schema.Struct({
  name: Schema.optional(Schema.String),
  members: Schema.optional(Schema.Array(Schema.String)),
  leadBotId: Schema.optional(Schema.String),
  githubIdentity: Schema.optional(GroupIdentity),
});
export type GroupPatch = typeof GroupPatch.Type;

/** A skill a bot proposed: its folder name under `skills/` and its SKILL.md. */
export const SkillDraft = Schema.Struct({ name: Schema.String, body: Schema.String });
export type SkillDraft = typeof SkillDraft.Type;

/** A bot a bot proposed; `connectors` are server names only, never secrets. */
export const BotDraft = Schema.Struct({
  name: Schema.String,
  soul: Schema.String,
  skills: Schema.Array(SkillDraft),
  connectors: Schema.Array(Schema.String),
});
export type BotDraft = typeof BotDraft.Type;

/** A proposed group's member: an existing bot (`botId`) or a new one (`bot`). `key` names it inside the draft. */
export const DraftMember = Schema.Struct({
  key: Schema.String,
  botId: Schema.optional(Schema.String),
  bot: Schema.optional(BotDraft),
});
export type DraftMember = typeof DraftMember.Type;

/** A group a bot proposed; `lead` is a member's key. */
export const GroupDraft = Schema.Struct({
  name: Schema.String,
  members: Schema.Array(DraftMember),
  lead: Schema.optional(Schema.String),
});
export type GroupDraft = typeof GroupDraft.Type;

/** A draft's content, exactly one of `bot`, `group`, `skill`; draft.accept's `edits` replace it whole. */
export const DraftBody = Schema.Struct({
  bot: Schema.optional(BotDraft),
  group: Schema.optional(GroupDraft),
  skill: Schema.optional(SkillDraft),
});
export type DraftBody = typeof DraftBody.Type;

/** What draft.accept made; absent while the draft is open. */
export const DraftResult = Schema.Struct({ botIds: Schema.Array(Schema.String), groupId: Schema.optional(Schema.String) });
export type DraftResult = typeof DraftResult.Type;

/**
 * A draft as the owner sees it. `kind` (bot, group, skill) and `status` (open, accepted, dismissed, expired) are plain
 * strings so a later one never breaks a decode. `result` is what accept made: the new bots' ids (for a skill, the bot
 * that got it) and the new group's id.
 */
export const DraftInfo = Schema.Struct({
  id: Schema.String,
  kind: Schema.String,
  proposerBotId: Schema.String,
  status: Schema.String,
  why: Schema.optional(Schema.String),
  bot: Schema.optional(BotDraft),
  group: Schema.optional(GroupDraft),
  skill: Schema.optional(SkillDraft),
  result: Schema.optional(DraftResult),
  createdAt: Schema.Number,
  expiresAt: Schema.Number,
});
export type DraftInfo = typeof DraftInfo.Type;

/** A skill in a bot's `skills/`; `approved` is false for one never approved or changed since. */
export const SkillInfo = Schema.Struct({ name: Schema.String, sha: Schema.String, approved: Schema.Boolean });
export type SkillInfo = typeof SkillInfo.Type;

/** A member a template creates: its key, the bot's name and model, and the names of the skills it comes with. */
export const TemplateMemberInfo = Schema.Struct({
  key: Schema.String,
  name: Schema.String,
  model: Schema.optional(Schema.String),
  skills: Schema.Array(Schema.String),
});
export type TemplateMemberInfo = typeof TemplateMemberInfo.Type;

/**
 * A template as the gallery shows it; `source` is builtin or user, `lead` a member key, `connectors` the MCP servers
 * its members come with (by name), `automations` how many automations it defines.
 */
export const TemplateInfo = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  source: Schema.String,
  description: Schema.optional(Schema.String),
  lead: Schema.optional(Schema.String),
  githubIdentity: Schema.String,
  members: Schema.Array(TemplateMemberInfo),
  connectors: Schema.Array(Schema.String),
  automations: Schema.Number,
});
export type TemplateInfo = typeof TemplateInfo.Type;

const BotRef = { id: Schema.String, botId: Schema.String };
const GroupRef = { id: Schema.String, groupId: Schema.String };

/** The bots.v2 client verbs (Phase 1); pocketd takes them only from the owner. */
export const BotClient = [
  Schema.Struct({
    type: Schema.Literal("bot.create"),
    id: Schema.String,
    name: Schema.String,
    hostId: Schema.optional(Schema.String),
    project: Schema.optional(Schema.String),
    template: Schema.optional(Schema.String),
    job: Schema.optional(Schema.String),
    avatar: Schema.optional(Schema.String),
    githubIdentity: Schema.optional(BotIdentity),
    ackOwnLogin: Schema.optional(Schema.Boolean),
  }),
  Schema.Struct({ type: Schema.Literal("bot.update"), ...BotRef, patch: BotPatch, ackOwnLogin: Schema.optional(Schema.Boolean) }),
  Schema.Struct({ type: Schema.Literal("bot.delete"), ...BotRef }),
  Schema.Struct({ type: Schema.Literal("bot.open"), ...BotRef }),
  Schema.Struct({ type: Schema.Literal("bot.file.read"), ...BotRef, path: Schema.String }),
  Schema.Struct({ type: Schema.Literal("bot.file.write"), ...BotRef, path: Schema.String, content: Schema.String, baseRevision: Schema.String }),
  Schema.Struct({ type: Schema.Literal("bot.skill.approve"), ...BotRef, name: Schema.String, sha: Schema.String }),
  Schema.Struct({ type: Schema.Literal("bot.skill.reject"), ...BotRef, name: Schema.String }),
  Schema.Struct({
    type: Schema.Literal("bot.connector.set"),
    ...BotRef,
    name: Schema.String,
    config: Schema.Record({ key: Schema.String, value: Schema.Unknown }),
    secrets: Schema.optional(Schema.Record({ key: Schema.String, value: Schema.String })),
  }),
  Schema.Struct({ type: Schema.Literal("bot.connector.delete"), ...BotRef, name: Schema.String }),
  Schema.Struct({
    type: Schema.Literal("group.create"),
    id: Schema.String,
    name: Schema.String,
    template: Schema.optional(Schema.String),
    omit: Schema.optional(Schema.Array(Schema.String)),
    project: Schema.optional(Schema.String),
    members: Schema.optional(Schema.Array(Schema.String)),
    leadBotId: Schema.optional(Schema.String),
    githubIdentity: GroupIdentity,
    ackOwnLogin: Schema.optional(Schema.Boolean),
  }),
  Schema.Struct({ type: Schema.Literal("group.update"), ...GroupRef, patch: GroupPatch, ackOwnLogin: Schema.optional(Schema.Boolean) }),
  Schema.Struct({ type: Schema.Literal("group.delete"), ...GroupRef }),
  Schema.Struct({ type: Schema.Literal("group.open"), ...GroupRef }),
  Schema.Struct({ type: Schema.Literal("draft.accept"), id: Schema.String, draftId: Schema.String, edits: Schema.optional(DraftBody) }),
  Schema.Struct({ type: Schema.Literal("draft.dismiss"), id: Schema.String, draftId: Schema.String }),
  Schema.Struct({ type: Schema.Literal("template.list"), id: Schema.String }),
  Schema.Struct({ type: Schema.Literal("template.save"), ...GroupRef, name: Schema.String }),
  Schema.Struct({ type: Schema.Literal("template.delete"), id: Schema.String, templateId: Schema.String }),
] as const;

export const BotServer = [
  Schema.Struct({ type: Schema.Literal("bot.list"), bots: Schema.Array(BotInfo) }),
  Schema.Struct({ type: Schema.Literal("group.list"), groups: Schema.Array(GroupInfo) }),
  /** The answer to bot.file.read and to a bot.file.write that landed; `revision` "" = the file does not exist. */
  Schema.Struct({
    type: Schema.Literal("bot.file"),
    id: Schema.optional(Schema.String),
    botId: Schema.String,
    path: Schema.String,
    content: Schema.String,
    revision: Schema.String,
  }),
  /** One bot's skills, pushed on hello and on each change. */
  Schema.Struct({ type: Schema.Literal("bot.skills"), botId: Schema.String, skills: Schema.Array(SkillInfo) }),
  Schema.Struct({ type: Schema.Literal("draft.list"), drafts: Schema.Array(DraftInfo) }),
  /** The answer to template.list (with its `id`), and a push after a change (without). */
  Schema.Struct({ type: Schema.Literal("template.list"), id: Schema.optional(Schema.String), templates: Schema.Array(TemplateInfo) }),
] as const;
