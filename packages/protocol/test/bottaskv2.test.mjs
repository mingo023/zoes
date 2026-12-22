import assert from "node:assert/strict";
import { test } from "node:test";
import { Either, Schema } from "effect";
import * as protocol from "../dist/index.js";

const decode = (schema, raw) => Schema.decodeUnknownEither(schema)(raw, { onExcessProperty: "error" });

test("the task cap and the stale code are pocketd's strings", () => {
  assert.equal(protocol.CAP_BOT_TASKS_V2, "bot.tasks.v2");
  assert.equal(protocol.CODE_STALE, "stale");
});

test("a row in a state or reason this client doesn't know still decodes", () => {
  const row = { botId: "b", taskId: "t", title: "x", state: "parked", reason: "later", reasonText: "", reasonBranch: "", stateAt: 1, createdAt: 1, origin: "owner", originName: "", project: "", projectName: "", round: 1, preview: "", changedSince: false, quiet: false, host: "", copy: false };
  assert.ok(Either.isRight(decode(protocol.ServerMessage, { type: "bottask.done", id: "1", botId: "b", taskId: "t", row })));
});

test("a change carries the request id that makes its retry safe", () => {
  const start = { type: "bottask.start", id: "1", botId: "b", taskId: "t" };
  assert.ok(Either.isLeft(decode(protocol.ClientMessage, start)));
  assert.ok(Either.isRight(decode(protocol.ClientMessage, { ...start, requestId: "q" })));
});
