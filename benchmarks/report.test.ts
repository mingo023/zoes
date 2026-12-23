import { expect, test } from "bun:test";
import { type Report, type Result, busy, changeOf, medianOfRounds, previousOf, render } from "./report";

const frame = (p50: number, more: Partial<Result> = {}): Result => ({ scenario: "chat", title: "A chat", hash: "abc", measure: "at its end", kind: "frame", frames: 60, p50, p90: p50, max: p50, ...more }) as Result;
const cpu = (process: number): Result => ({ scenario: "idle", title: "Idle", hash: "def", measure: "left alone", kind: "cpu", ms: 10000, process, main: process / 2, rssMb: 250 });
const report = (at: string, results: Result[], more: Partial<Report> = {}): Report => ({
  version: 1,
  at,
  commit: "f17a6c9f",
  dirty: false,
  mode: "cached",
  rounds: 3,
  load: { start: 0.5, end: 0.75 },
  machine: { os: "linux", arch: "x64", cpu: "Some CPU", threads: 12, memoryGb: 16, window: "1280x720" },
  results,
  ...more,
});

test("a measure's rounds come down to the median of each number", () => {
  const rounds = [
    { frames: 300, p50: 1.5, p90: 9, max: 2, over: 0 },
    { frames: 300, p50: 1.1, p90: 2, max: 30, over: 7 },
    { frames: 300, p50: 1.3, p90: 3, max: 4, over: 1 },
  ];
  expect(medianOfRounds(rounds)).toEqual({ frames: 300, p50: 1.3, p90: 3, max: 4, over: 1 });
});

test("a run is compared with the latest earlier one on the same machine in the same mode", () => {
  const now = report("2026-12-23T10:00:00.000Z", []);
  const earlier = report("2026-12-21T10:00:00.000Z", []);
  const latest = report("2026-12-22T10:00:00.000Z", []);
  const later = report("2026-12-24T10:00:00.000Z", []);
  const refreshed = report("2026-12-22T11:00:00.000Z", [], { mode: "refresh" });
  const elsewhere = report("2026-12-22T12:00:00.000Z", [], { machine: { ...now.machine, cpu: "Another CPU" } });
  const resized = report("2026-12-22T13:00:00.000Z", [], { machine: { ...now.machine, window: "1440x900" } });
  expect(previousOf(now, [earlier, later, refreshed, latest, elsewhere, resized])).toBe(latest);
  expect(previousOf(now, [later, refreshed, elsewhere])).toBeUndefined();
});

test("a frame's p50 within 7% of the last run's is noise, and 7% is not", () => {
  const before = report("2026-12-22T10:00:00.000Z", [frame(100)]);
  expect(changeOf(frame(106.9), before)).toEqual({ by: 6.9, unit: "%", verdict: "noise" });
  expect(changeOf(frame(107), before)).toEqual({ by: 7, unit: "%", verdict: "worse" });
  expect(changeOf(frame(93.1), before)).toEqual({ by: -6.9, unit: "%", verdict: "noise" });
  expect(changeOf(frame(93), before)).toEqual({ by: -7, unit: "%", verdict: "better" });
});

test("live CPU within a point of the last run's is noise, and a point is not", () => {
  const before = report("2026-12-22T10:00:00.000Z", [cpu(10)]);
  expect(changeOf(cpu(10.9), before)).toEqual({ by: 0.9, unit: "pt", verdict: "noise" });
  expect(changeOf(cpu(11), before)).toEqual({ by: 1, unit: "pt", verdict: "worse" });
  expect(changeOf(cpu(9), before)).toEqual({ by: -1, unit: "pt", verdict: "better" });
});

test("a measure whose script changed, or that the last run didn't take, has nothing to compare with", () => {
  const before = report("2026-12-22T10:00:00.000Z", [frame(100)]);
  expect(changeOf(frame(200, { hash: "new" }), before)).toBeUndefined();
  expect(changeOf(frame(200, { measure: "scrolling back" }), before)).toBeUndefined();
  expect(changeOf(frame(200), undefined)).toBeUndefined();
});

test("the report says where each number moved, and what failed", () => {
  const before = report("2026-12-22T10:00:00.000Z", [frame(1), frame(2, { measure: "scrolling back", kind: "scroll", frames: 300, over: 0 }), cpu(10)]);
  const now = report("2026-12-23T10:00:00.000Z", [frame(1.02), frame(2.5, { measure: "scrolling back", kind: "scroll", frames: 300, over: 3 }), cpu(8.5)], { dirty: true });
  const text = render(now, before, [{ scenario: "diff", error: "the app quit" }]);
  expect(text).toContain("# Zoes benchmarks, 2026-12-23 10:00 UTC");
  expect(text).toContain("- Commit: `f17a6c9f`, with uncommitted changes");
  expect(text).toContain("- Machine: linux x64, Some CPU, 12 threads, 16 GB, a 1280x720 window");
  expect(text).toContain("load average 0.50 at the start and 0.75 at the end");
  expect(text).toContain("- Compared with: 2026-12-22 10:00 UTC at `f17a6c9f`");
  expect(text).toContain("| A chat | at its end | 1.02 | 1.02 | 1.02 |  | +2.0% (noise) |");
  expect(text).toContain("|  | scrolling back | 2.50 | 2.50 | 2.50 | 3 of 300 | **+25.0%, slower** |");
  expect(text).toContain("| Idle | left alone | 10 s | 8.5% | 4.3% | 250 MB | -1.5 pt, less |");
  expect(text).toContain("## Failed\n\n- `diff`: the app quit");
});

const loaded = (at: string, start: number, end: number) => report(at, [], { load: { start, end } });

test("a run is busy once the load average passes 1.5 at either end", () => {
  const at = "2026-12-23T10:00:00.000Z";
  expect(busy(loaded(at, 1.5, 1.5))).toBe(false);
  expect(busy(loaded(at, 1.51, 1))).toBe(true);
  expect(busy(loaded(at, 1, 1.51))).toBe(true);
  expect(render(loaded(at, 1, 4.5), undefined)).toContain("load average 1.00 at the start and 4.50 at the end, **a busy machine: not a run to compare with**");
  expect(render(loaded(at, 1, 1.2), undefined)).not.toContain("busy");
});

test("a quiet run is compared with the last quiet one, and a busy run with the last of any kind", () => {
  const quiet = loaded("2026-12-21T10:00:00.000Z", 0.5, 0.8);
  const busyOne = loaded("2026-12-22T10:00:00.000Z", 0.5, 4);
  expect(previousOf(loaded("2026-12-23T10:00:00.000Z", 0.5, 0.8), [quiet, busyOne])).toBe(quiet);
  expect(previousOf(loaded("2026-12-23T10:00:00.000Z", 3, 0.8), [quiet, busyOne])).toBe(busyOne);
  expect(previousOf(loaded("2026-12-23T10:00:00.000Z", 0.5, 0.8), [busyOne])).toBeUndefined();
});

test("a first run's numbers are all new", () => {
  const text = render(report("2026-12-23T10:00:00.000Z", [frame(1)]), undefined);
  expect(text).toContain("- Compared with: nothing, no earlier run on this machine in this mode to compare with");
  expect(text).toContain("| A chat | at its end | 1.00 | 1.00 | 1.00 |  | new |");
  expect(text).not.toContain("## Live");
  expect(text).not.toContain("## Failed");
});
