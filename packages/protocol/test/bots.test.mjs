import assert from "node:assert/strict";
import { test } from "node:test";
import { Either, Schema } from "effect";
import * as protocol from "../dist/index.js";

const decode = (raw) => Schema.decodeUnknownEither(protocol.ServerMessage)(raw, { onExcessProperty: "error" });
const ok = (raw) => {
  const decoded = decode(raw);
  assert.ok(Either.isRight(decoded), Either.isLeft(decoded) ? String(decoded.left) : "");
  return decoded.right;
};

// The cap and the hand-off error codes are the strings pocketd sends.
test("the bots.v2 cap and the hand-off error codes are pocketd's strings", () => {
  assert.equal(protocol.CAP_BOTS_V2, "bots.v2");
  assert.equal(protocol.CODE_NOT_A_MEMBER, "not_a_member");
  assert.equal(protocol.CODE_CHAIN_TOO_DEEP, "chain_too_deep");
  assert.equal(protocol.CODE_CHAIN_LOOP, "chain_loop");
});

// A bot with every field set decodes, and one with only the required fields does too.
test("a bot list decodes a full bot and a bare one", () => {
  const msg = ok({
    type: "bot.list",
    bots: [
      {
        id: "bot-1",
        name: "Tech Lead",
        project: "/Users/me/dev/pocket",
        template: "software-house",
        model: "opus",
        effort: "high",
        access: "full",
        githubIdentity: "app",
        paused: true,
        terminalId: "t1",
        createdAt: 1,
      },
      { id: "bot-2", name: "Scout", access: "ask", createdAt: 2 },
    ],
  });
  assert.equal(msg.type, "bot.list");
  assert.deepEqual(
    msg.bots.map((b) => b.name),
    ["Tech Lead", "Scout"],
  );
});

// A group lists its members in order; a group without githubIdentity or members is refused.
test("a group list decodes its members, and a group missing its required fields is refused", () => {
  const msg = ok({
    type: "group.list",
    groups: [
      {
        id: "team-a1b2c3",
        name: "Software house",
        project: "/Users/me/dev/pocket",
        template: "software-house",
        leadBotId: "bot-1",
        githubIdentity: "",
        members: ["bot-1", "bot-2"],
        createdAt: 1,
      },
    ],
  });
  assert.deepEqual(msg.groups[0].members, ["bot-1", "bot-2"]);
  assert.ok(Either.isLeft(decode({ type: "group.list", groups: [{ id: "g", name: "G", createdAt: 1 }] })));
});

// A request a member asked, shown on its chain root, says which session and bot asked.
test("a permission request shown on the chain root carries the member that asked", () => {
  const msg = ok({
    type: "permission.request",
    request: {
      requestId: "r1",
      agentId: "a1",
      toolName: "Bash",
      detail: { kind: "shell", command: "rm x", description: "remove" },
      feedback: true,
      fromAgentId: "a2",
      fromBot: "Tech Lead",
    },
  });
  assert.equal(msg.request.fromAgentId, "a2");
  assert.equal(msg.request.fromBot, "Tech Lead");
});
