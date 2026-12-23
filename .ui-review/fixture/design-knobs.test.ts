import { expect, test } from "bun:test";
import { delayOf, movedPage, refusalOf } from "./design-knobs";

test("each knob refuses only its own requests, in pocketd's words", () => {
  const code = (env: Record<string, string>, type: string) => refusalOf(env, type)?.code;
  expect(refusalOf({ FIXTURE_DESIGN_SAVE_REFUSE: "design_too_large" }, "design.save")).toEqual({ code: "design_too_large", message: "That page is over 512 KB" });
  expect(code({ FIXTURE_DESIGN_SAVE_REFUSE: "design_too_large" }, "design.get")).toBeUndefined();
  expect(code({ FIXTURE_DESIGN_REFUSE: "1" }, "design.folder.rename")).toBe("design_conflict");
  expect(code({ FIXTURE_DESIGN_REFUSE: "1" }, "design.move")).toBe("design_conflict");
  expect(code({ FIXTURE_DESIGN_REFUSE: "1" }, "design.save")).toBeUndefined();
  expect(code({ FIXTURE_DESIGN_BIND_REFUSE: "design_forbidden" }, "design.bind")).toBe("design_forbidden");
});

test("a failed list and a failed import carry pocketd's codeless error", () => {
  const broken = { message: "Something went wrong with that design; try again" };
  expect(refusalOf({ FIXTURE_DESIGN_LIST_FAIL: "1" }, "design.list")).toEqual(broken);
  expect(refusalOf({ FIXTURE_DESIGN_IMPORT_FAIL: "1" }, "design.import")).toEqual(broken);
  expect(refusalOf({}, "design.list")).toBeUndefined();
});

test("an answer waits as long as its own knob says", () => {
  const env = { FIXTURE_DESIGN_LIST_MS: "800", FIXTURE_DESIGN_SAVE_MS: "1200" };
  expect(["design.list", "design.save", "design.get", "design.move"].map((t) => delayOf(env, t))).toEqual([800, 1200, 0, 0]);
});

test("a page saved from another window differs from the one before", () => {
  expect(movedPage("<p>Temples, tea houses</p>")).toBe("<p>Shrines, tea houses</p>");
  expect(movedPage("<h1>Wave</h1>")).not.toBe("<h1>Wave</h1>");
});
