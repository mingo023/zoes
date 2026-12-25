// `gh` for FIXTURE_GH_PRS: a dozen pull requests two accounts see, which reviews, merges, comments and resolves change as GitHub would.
// Run by the stub in fixture.ts as `bun gh-prs.ts <gh's arguments>`; what changed is kept in $HOME/gh-prs.json.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

type Check = [name: string, outcome: "SUCCESS" | "FAILURE" | "SKIPPED" | "RUNNING"];
type Said = { id: string; author: string; body: string; ago: number };
type Thread = { id: string; path: string; line: number; hunk: string; resolved: boolean; comments: Said[] };
type Pr = {
  repo: string; number: number; title: string; author: string; branch: string; ago: number; add: number; del: number;
  bot?: boolean; state?: "OPEN" | "MERGED" | "CLOSED"; draft?: boolean; asked?: string[]; review?: string; approvedBy?: string[]; mergeable?: string;
  blocked?: boolean; labels?: string[]; checks: Check[]; body: string; threads?: Thread[]; notes?: Said[]; sees: string[];
};

// No GitHub login has an underscore, so no stranger's picture is fetched for these, the accounts signed in included.
const HOUR = 3_600_000;
const passed = (...names: string[]): Check[] => names.map((n) => [n, "SUCCESS"]);
const seed: Pr[] = [
  {
    repo: "acme/app-android", number: 128, title: "fix(terminal): keep the last reveal after a restored session comes back", author: "sam_s", branch: "fix/restore-handoff",
    ago: 2, add: 84, del: 19, labels: ["bug", "terminal"], review: "CHANGES_REQUESTED", blocked: true, sees: ["sam_s"],
    checks: [["test", "FAILURE"], ["lint", "FAILURE"], ...passed("build", "typecheck"), ["e2e", "SKIPPED"]],
    body: "A restored session cleared its reveal before the terminal had drawn, so the pane flashed empty.\n\n- Hold the last frame until the new one lands\n- Drop the reveal when the session is gone\n\nCloses #119.",
    threads: [
      { id: "T1", path: "src/restore.ts", line: 12, hunk: "@@ -8,5 +8,8 @@\n export function restore(id: string) {\n+  const held = frames.get(id);\n+  if (held) show(held);", resolved: false, comments: [{ id: "C1", author: "rina_s", body: "`held` can be stale when the pane was resized while away. Can we compare sizes first?", ago: 5 }] },
      { id: "T2", path: "src/reveal.ts", line: 4, hunk: "@@ -1,3 +1,4 @@\n+const HOLD_MS = 400;", resolved: false, comments: [{ id: "C2", author: "tuan_s", body: "Why 400? A comment would help.", ago: 4 }] },
    ],
    notes: [{ id: "N1", author: "rina_s", body: "Tried it on a Pixel 8. The flash is gone.", ago: 6 }],
  },
  {
    repo: "acme/app-android", number: 131, title: "feat: haptics on the approval sheet", author: "rina_s", branch: "feat/haptics", ago: 5, add: 46, del: 3,
    asked: ["sam_s"], review: "REVIEW_REQUIRED", blocked: true, labels: ["feature"], checks: passed("test", "lint", "build"), sees: ["sam_s"],
    body: "Plays a light tap when the sheet opens and a firm one on Approve.",
  },
  {
    repo: "acme/app-ios", number: 77, title: "Sessions reopen where they were scrolled to", author: "sam_s", branch: "scroll-restore", ago: 9, add: 120, del: 34,
    review: "APPROVED", approvedBy: ["lena_s"], checks: passed("swift test", "build"), sees: ["sam_s"], body: "Keeps each session's scroll offset with its draft.",
  },
  {
    repo: "acme/app-hook", number: 9, title: "refactor: one queue for every webhook", author: "sam_s", branch: "one-queue", ago: 26, add: 310, del: 288,
    mergeable: "CONFLICTING", checks: passed("test"), sees: ["sam_s"], body: "Three queues did the same thing with different retry rules.",
  },
  {
    repo: "acme/marketing", number: 40, title: "Pricing page copy, and a table that fits a phone", author: "lena_s", branch: "pricing", ago: 30, add: 212, del: 95,
    asked: ["sam_s"], review: "REVIEW_REQUIRED", blocked: true, labels: ["copy"], checks: [["preview", "FAILURE"], ["links", "SUCCESS"]], sees: ["sam_s"], body: "New copy from the workshop.",
  },
  {
    repo: "northwind/warehouse-inventory-sync", number: 512, title: "Retry a sync that the warehouse dropped halfway, and say which shelf it stopped at so nobody has to count from the start again", author: "sam_work",
    branch: "retry-sync", ago: 3, add: 64, del: 8, checks: [["integration", "RUNNING"], ["unit", "SUCCESS"]], sees: ["sam_work"], body: "The warehouse closes the socket after 30 seconds.",
  },
  {
    repo: "northwind/warehouse-inventory-sync", number: 509, title: "docs: how a shelf gets its number", author: "omar_s", branch: "shelf-docs", ago: 50, add: 40, del: 0,
    asked: ["sam_work"], review: "REVIEW_REQUIRED", blocked: true, checks: [], sees: ["sam_work"], body: "",
  },
  { repo: "acme/app-ios", number: 81, title: "Widgets, first pass", author: "sam_s", branch: "widgets", ago: 72, add: 540, del: 12, draft: true, checks: passed("build"), sees: ["sam_s"], body: "Not ready." },
  {
    repo: "acme/app-android", number: 125, title: "build(deps): bump okhttp from 4.12.0 to 5.0.0", author: "deps_bot", bot: true, branch: "dependabot/okhttp", ago: 100, add: 2, del: 2,
    asked: ["sam_s"], review: "REVIEW_REQUIRED", blocked: true, labels: ["dependencies"], checks: passed("test", "build"), sees: ["sam_s"], body: "Bumps okhttp.",
  },
  { repo: "acme/app-android", number: 120, title: "Bigger tap targets in the sidebar", author: "tuan_s", branch: "tap-targets", ago: 130, add: 31, del: 31, review: "APPROVED", checks: passed("test"), sees: ["sam_s"], body: "44pt everywhere." },
  { repo: "acme/app-ios", number: 70, title: "Fix the keyboard covering the last line", author: "sam_s", branch: "keyboard", ago: 200, add: 18, del: 4, state: "MERGED", checks: passed("swift test"), sees: ["sam_s"], body: "Done." },
  { repo: "acme/app-hook", number: 7, title: "Try a broker", author: "sam_s", branch: "broker", ago: 400, add: 900, del: 1, state: "CLOSED", checks: [], sees: ["sam_s"], body: "Too much for what we need." },
];

const args = process.argv.slice(2);
const kept = join(process.env.HOME!, "gh-prs.json");
const prs: Pr[] = existsSync(kept) ? JSON.parse(readFileSync(kept, "utf8")) : seed;
const me = process.env.GH_TOKEN?.replace("stub-", "") || "sam_s";
const urlOf = (p: Pr) => `https://github.com/${p.repo}/pull/${p.number}`;
const at = (ago: number) => new Date(Date.now() - ago * HOUR).toISOString();
const print = (v: unknown) => console.log(typeof v === "string" ? v : JSON.stringify(v));
const refuse = (why: string): never => { console.error(why); process.exit(1); };
const change = (f: () => void) => { f(); writeFileSync(kept, JSON.stringify(prs)); };
const flag = (name: string) => args.flatMap((a, i) => (a === "-f" || a === "-F") && args[i + 1]?.startsWith(`${name}=`) ? [args[i + 1].slice(name.length + 1)] : [])[0] ?? "";
const runUrl = (p: Pr, i: number) => `https://github.com/${p.repo}/actions/runs/${p.number}${i}/job/1`;
const check = (p: Pr) => ([name, o]: Check, i: number) => ({ __typename: "CheckRun", name, status: o === "RUNNING" ? "IN_PROGRESS" : "COMPLETED", conclusion: o === "RUNNING" ? null : o, detailsUrl: runUrl(p, i) });
const state = (p: Pr) => ({ state: p.state ?? "OPEN", isDraft: !!p.draft, mergeable: p.mergeable ?? "MERGEABLE", mergeStateStatus: p.blocked ? "BLOCKED" : "CLEAN", reviewDecision: p.review ?? "" });

const view = (p: Pr) => ({
  ...state(p), number: p.number, title: p.title, url: urlOf(p), body: p.body, headRefOid: `${p.number}`.padEnd(40, "a"), baseRefName: "main", author: { login: p.author }, createdAt: at(p.ago + 20),
  statusCheckRollup: p.checks.map(check(p)), labels: (p.labels ?? []).map((name) => ({ name, color: "8e4ec6" })), additions: p.add, deletions: p.del,
  latestReviews: [...(p.approvedBy ?? []).map((login) => ({ author: { login }, state: "APPROVED" })), ...(p.review === "CHANGES_REQUESTED" ? [{ author: { login: "rina_s" }, state: "CHANGES_REQUESTED" }] : [])],
  reviewRequests: (p.asked ?? []).map((login) => ({ login })), reviews: [],
  commits: [{ oid: `${p.number}`.padEnd(40, "b"), messageHeadline: p.title, authoredDate: at(p.ago + 20), authors: [{ login: p.author }] }],
  comments: (p.notes ?? []).map((n) => ({ id: n.id, url: `${urlOf(p)}#${n.id}`, author: { login: n.author }, body: n.body, createdAt: at(n.ago) })),
});

const diff = (p: Pr) => `diff --git a/src/restore.ts b/src/restore.ts
index 1111111..2222222 100644
--- a/src/restore.ts
+++ b/src/restore.ts
@@ -8,6 +8,9 @@ import { frames } from "./frames";
 export function restore(id: string) {
-  clear(id);
+  const held = frames.get(id);
+  if (held) show(held);
+  // PR ${p.number}
   return attach(id);
 }
 
diff --git a/src/reveal.ts b/src/reveal.ts
new file mode 100644
--- /dev/null
+++ b/src/reveal.ts
@@ -0,0 +1,3 @@
+const HOLD_MS = 400;
+
+export const hold = (show: () => void) => setTimeout(show, HOLD_MS);
diff --git a/docs/reveal.png b/docs/reveal.png
new file mode 100644
index 0000000..3333333
Binary files /dev/null and b/docs/reveal.png differ
`;

function graphql() {
  const query = flag("query");
  if (query.includes("search(")) {
    const q = flag("q");
    const mine = prs.filter((p) => p.sees.includes(me) && q.includes("is:open") === ((p.state ?? "OPEN") === "OPEN") && (!q.includes("review-requested") || p.asked?.includes(me)));
    const nodes = mine.sort((a, b) => a.ago - b.ago).map((p) => ({
      ...state(p), url: urlOf(p), number: p.number, title: p.title, createdAt: at(p.ago + 20), updatedAt: at(p.ago), additions: p.add, deletions: p.del, changedFiles: 3, baseRefName: "main",
      headRefName: p.branch, author: { __typename: p.bot ? "Bot" : "User", login: p.author }, repository: { nameWithOwner: p.repo }, labels: { nodes: (p.labels ?? []).map((name) => ({ name })) },
      commits: { nodes: [{ commit: { statusCheckRollup: { contexts: { nodes: p.checks.map(check(p)) } } } }] },
    }));
    return print({ data: { search: { issueCount: nodes.length, nodes } } });
  }
  const thread = prs.flatMap((p) => p.threads ?? []).find((t) => t.id === flag("id"));
  if (query.includes("reviewThreads(")) {
    const p = prs.find((p) => p.repo === `${flag("owner")}/${flag("name")}` && `${p.number}` === flag("number")) ?? refuse("no such pull request");
    const comments = (t: Thread) => ({ nodes: t.comments.map((c) => ({ id: c.id, url: `${urlOf(p)}#${c.id}`, author: { login: c.author }, body: c.body, createdAt: at(c.ago), diffHunk: t.hunk, pullRequestReview: null })) });
    const nodes = (p.threads ?? []).map((t) => ({ id: t.id, isResolved: t.resolved, isOutdated: false, path: t.path, line: t.line, originalLine: t.line, startLine: null, diffSide: "RIGHT", comments: comments(t) }));
    return print({ data: { repository: { pullRequest: { reviewThreads: { nodes } } } } });
  }
  if (!thread) return refuse("no such thread");
  if (query.includes("addPullRequestReviewThreadReply")) change(() => thread.comments.push({ id: `R${Date.now()}`, author: me, body: flag("body"), ago: 0 }));
  else change(() => { thread.resolved = query.includes("{resolveReviewThread") || query.includes(" resolveReviewThread"); });
  print({ data: {} });
}

function pull(verb: string, target: string) {
  // No target: the PR of the branch checked out where `gh` runs, as pocketd's worktrees ask.
  const branch = () => Bun.spawnSync(["git", "branch", "--show-current"]).stdout.toString().trim();
  const p = target.startsWith("https://") ? prs.find((p) => urlOf(p) === target) : /^\d+$/.test(target) ? prs.find((p) => `${p.number}` === target) : prs.find((p) => p.branch === branch() && p.repo.startsWith("acme/"));
  if (!p) return refuse(`no pull requests found for branch "${branch()}"`);
  switch (verb) {
    case "view": return print(view(p));
    case "diff": return process.env.FIXTURE_GH_NO_DIFF ? refuse("HTTP 406: diff exceeded the maximum number of lines (20000)") : print(diff(p));
    case "ready": return change(() => { p.draft = false; });
    case "merge": return change(() => { p.state = "MERGED"; });
    case "comment": return readBody().then((body) => { change(() => (p.notes ??= []).push({ id: `N${Date.now()}`, author: me, body, ago: 0 })); print(`${urlOf(p)}#issuecomment-9`); });
    case "review":
      return readBody().then(() => change(() => {
        p.asked = p.asked?.filter((a) => a !== me);
        p.review = args.includes("--approve") ? "APPROVED" : "CHANGES_REQUESTED";
        if (args.includes("--approve")) { p.blocked = false; (p.approvedBy ??= []).push(me); }
      }));
    default: return refuse(`stub: gh pr ${verb}`);
  }
}
const readBody = async () => (args.includes("--body-file") ? await Bun.stdin.text() : "");

const [group, verb, target = ""] = args;
if (group === "auth" && verb === "token") print(`stub-${args[args.indexOf("--user") + 1]}`);
else if (group === "auth") print(["sam_s", "sam_work"].map((a, i) => `github.com\n  ✓ Logged in to github.com account ${a} (keyring)\n  - Active account: ${i === 0}`).join("\n"));
else if (group === "api") graphql();
else if (group === "pr") await pull(verb, target);
else if (group === "run" && verb === "rerun") print("");
else refuse(`stub: gh ${args.join(" ")}`);
