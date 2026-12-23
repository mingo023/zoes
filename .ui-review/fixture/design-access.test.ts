import { expect, test } from "bun:test";
import { bindRefusal, projectAt } from "./design-access";

const projects: [string, string][] = [["/h/code/zoes", "p-zoes"], ["/h/code/zoes-site", "p-site"], ["/h/code/app", "p1"]];
const design = { projectId: "p-zoes", originHostId: "fixture" };

test("a chat belongs to the project whose folder or worktree it runs in", () => {
  expect(projectAt("/h/code/zoes", projects)).toBe("p-zoes");
  expect(projectAt("/h/code/app/src", projects)).toBe("p1");
  expect(projectAt("/h/code/app.worktrees/fix-x", projects)).toBe("p1");
  expect(projectAt("/h/code/zoes-site", projects)).toBe("p-site");
  expect(projectAt("/h/Downloads", projects)).toBeUndefined();
});

test("a chat of the design's own project binds it", () => {
  expect(bindRefusal(design, "p-zoes", "fixture")).toBeUndefined();
});

test("a design of another project, of none, or from another host is forbidden", () => {
  const forbidden = { code: "design_forbidden", message: "That design isn't in this chat's project" };
  expect(bindRefusal(design, "p1", "fixture")).toEqual(forbidden);
  expect(bindRefusal({ ...design, projectId: null }, "p-zoes", "fixture")).toEqual(forbidden);
  expect(bindRefusal({ ...design, originHostId: "studio" }, "p-zoes", "fixture")).toEqual(forbidden);
});

test("a chat outside every project is told so before the design is looked at", () => {
  expect(bindRefusal(undefined, undefined, "fixture")?.code).toBe("design_no_project");
  expect(bindRefusal(undefined, "p-zoes", "fixture")?.code).toBe("design_not_found");
});
