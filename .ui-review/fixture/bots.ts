// The bots of FIXTURE_BOTS: who they are, what their chats say, and what the bots.* messages answer.

const said = (id: string, kind: string, text: string) => ({ id, kind, text });
const done = (id: string) => ({ id, kind: "result", ok: true, durationMs: 42_000, usage: { inputTokens: 9000, outputTokens: 900 } });
const tool = (id: string, name: string, detail: object) => ({ id, kind: "tool", call: { toolUseId: id, name, detail, status: "ok", output: "ok", durationMs: 900 } });

const FOLD: [string, number, number][] = [["src/theme/colors.ts", 24, 6], ["src/theme/use-scheme.ts", 9, 14]];

export const BOT_AGENTS = [
  {
    id: "scout", botId: "b1", title: "Scout", provider: "claude", model: "opus", repo: "", status: "idle", ago: 2,
    items: [
      said("s1", "user", "Two reports came in overnight: opening a note offline crashes, and the dark mode flickers at launch. Can you take both?"),
      said("s2", "assistant", "Both are on it, in a thread each.\n\n- **Crash opening a note offline**: I can reproduce it with the network off.\n- **Dark mode flickers at launch**: the theme is read after the first frame.\n\nI'll write here when either needs you or is done."),
      done("s3"),
      said("s4", "user", "Remember that we branch from main and squash on merge."),
      said("s5", "assistant", "Noted. Every thread reads that before it starts."),
      done("s6"),
    ],
  },
  {
    id: "crash-offline", botId: "b1", title: "Crash opening a note offline", provider: "claude", model: "opus", repo: "app-android", branch: "fix/offline-note", status: "running", ago: 1, activity: "Running pnpm test --filter notes",
    diff: [["src/notes/open.ts", 18, 4], ["src/notes/open.test.ts", 32, 0]],
    items: [said("c1", "user", "Opening a note offline crashes the app. Reproduce it, find the cause, fix it with a test."), said("c2", "assistant", "With the network off, `openNote` awaits a fetch that never settles, then reads `note.body` of undefined."), tool("c3", "Edit", { kind: "edit", path: "src/notes/open.ts" }), tool("c4", "Bash", { kind: "shell", command: "pnpm test --filter notes" })],
  },
  {
    id: "login-btn", botId: "b1", title: "Login button off-center on tablets", provider: "claude", repo: "app-android", branch: "fix/login-button", status: "idle", ago: 14, waiting: "adb -s lab-tablet install app-debug.apk",
    items: [said("l1", "user", "The login button is off-center on tablets."), said("l2", "assistant", "I need the lab tablet to check the fix.")],
  },
  {
    id: "dark-flicker", botId: "b1", title: "Dark mode flickers at launch", provider: "claude", repo: "app-android", branch: "fix/dark-flicker", status: "idle", ago: 55, diff: FOLD,
    items: [said("d1", "user", "Dark mode flickers at launch."), tool("d2", "Edit", { kind: "edit", path: "src/theme/colors.ts" }), said("d3", "assistant", "Fixed: the scheme is read before the first frame. The pull request is open."), done("d4")],
  },
  {
    id: "share-sheet", botId: "b1", title: "Share sheet loses the image", provider: "claude", repo: "app-android", branch: "fix/share-image", status: "idle", ago: 1500,
    items: [said("h1", "user", "Sharing a note loses its image."), said("h2", "assistant", "Merged."), done("h3")],
  },
  { id: "tally", botId: "b2", title: "Tally", provider: "codex", repo: "", status: "idle", ago: 190, items: [said("t1", "user", "What did we ship last week?"), said("t2", "assistant", "Eleven pull requests: six fixes, three features, two docs."), done("t3")] },
  { id: "pico", botId: "b3", title: "Pico", provider: "claude", repo: "", status: "idle", ago: 3000, items: [said("p1", "user", "Draft the launch post."), said("p2", "assistant", "Here is a first draft."), done("p3")] },
];

const pr = (number: number, title: string, branch: string, state: string, additions: number, deletions: number, hours: number) => ({
  number, title, url: `https://github.com/acme/app-android/pull/${number}`, state, isDraft: false, statusCheckRollup: [], reviewDecision: "", latestReviews: [], reviewRequests: [], mergeable: "MERGEABLE",
  mergeStateStatus: "CLEAN", headRefName: branch, headRefOid: "0", baseRefName: "main", body: "", author: { login: "me" }, createdAt: new Date(Date.now() - hours * 3_600_000).toISOString(), labels: [], additions, deletions, commits: [], comments: [], reviews: [],
});
/** What `gh pr view` prints in the worktree of the thread `id`. */
export const botPr = (id: string, branch: string) =>
  ({ "dark-flicker": pr(412, "Read the colour scheme before the first frame", branch, "OPEN", 33, 20, 1), "share-sheet": pr(398, "Keep the image when a note is shared", branch, "MERGED", 12, 3, 26) })[id];

type Bot = { id: string; name: string; project?: string; provider: string; model?: string; effort?: string; access: string; agentId?: string; paused?: boolean; notifyNeeds?: boolean; notifyDone?: boolean };

export const botVerbs = (seeded: boolean, project: string, now: number) => {
  let bots: Bot[] = !seeded ? [] : [
    { id: "b1", name: "Scout", project, provider: "claude", model: "opus", access: "auto", agentId: "scout", notifyNeeds: true, notifyDone: true },
    { id: "b2", name: "Tally", provider: "codex", access: "ask", agentId: "tally", notifyNeeds: true },
    { id: "b3", name: "Pico", provider: "claude", access: "auto", agentId: "pico", paused: true, notifyNeeds: true },
  ];
  let doneThreads = seeded ? ["share-sheet"] : [];
  const memory: Record<string, { soul: string; lines: { id: string; text: string; by?: string; agentId?: string; at?: number }[] }> = {
    b1: {
      soul: "You are Scout. You take bug reports for app-android.\n\nReproduce first. Then say where it starts, and only then propose a fix. Every fix comes with a test that fails without it.",
      lines: [
        { id: "m1", text: "Branch from main and squash on merge", by: "user", agentId: "scout", at: now - 3_600_000 },
        { id: "m2", text: "The lab tablet runs API 28 and needs a reboot before adb sees it", by: "bot", agentId: "login-btn", at: now - 26 * 3_600_000 },
        { id: "m3", text: "The theme is set in src/theme/use-scheme.ts, not in the activity" },
      ],
    },
  };
  let automations = !seeded ? [] : [
    { id: "ba1", botId: "b1", name: "Morning bug digest", prompt: "Read the new bug reports and tell me which ones matter", provider: "claude", folder: "", schedule: { kind: "days", days: [1, 2, 3, 4, 5], time: "09:00" }, enabled: true, nextRunAt: now + 3_600_000 },
    { id: "ba2", botId: "b1", name: "Stale threads", prompt: "Close what is merged", provider: "claude", folder: "", schedule: { kind: "interval", everyMin: 60 }, enabled: false, nextRunAt: 0 },
  ] as any[];
  const runs = !seeded ? [] : [
    { id: "br1", automationId: "ba1", startedAt: now - 5 * 3_600_000, status: "succeeded", trigger: "schedule", why: "", agentId: "dark-flicker" },
    { id: "br2", automationId: "ba1", startedAt: now - 29 * 3_600_000, status: "failed", trigger: "schedule", why: "Claude Code was signed out", agentId: "" },
  ];
  const list = () => ({ type: "bots.list", bots, done: doneThreads });
  const told = () => ({ type: "automations", automations, runs });
  /** Answers `f` when it is a bots.* message, or one about a bot's automation. */
  const verb = (f: any, send: (msg: object) => void, create: (id: string, botId: string, title: string) => object) => {
    if (f.type === "automation.save" && f.automation?.botId) {
      const saved = { nextRunAt: now + 3_600_000, ...f.automation, id: f.automation.id || `ba${Date.now()}` };
      automations = [...automations.filter((a) => a.id !== saved.id), saved];
      send({ type: "ack", id: f.id });
      return send(told()), true;
    }
    if (!f.type.startsWith("bots.")) return false;
    const bot = bots.find((b) => b.id === f.botId);
    const mind = (memory[f.botId] ??= { soul: "", lines: [] });
    const changed = () => (send({ type: "ack", id: f.id }), send(list()), true);
    const remembered = () => (send({ type: "ack", id: f.id }), send({ type: "bots.memory.changed", botId: f.botId }), true);
    switch (f.type) {
      case "bots.create": {
        const agentId = `chat-${f.botId}`;
        bots.push({ id: f.botId, name: f.name, project: f.project, provider: f.provider, access: f.access, agentId, notifyNeeds: true, notifyDone: true });
        mind.soul = f.purpose ?? "";
        send(list());
        send(create(agentId, f.botId, f.name));
        return send({ type: "bots.created", id: f.id, botId: f.botId, agentId }), true;
      }
      case "bots.update": {
        const { type, id, botId, ...edit } = f;
        return Object.assign(bot!, edit), changed();
      }
      case "bots.pause": return (bot!.paused = f.paused), changed();
      case "bots.delete": return (bots = bots.filter((b) => b !== bot)), changed();
      case "bots.thread.done": return (doneThreads = [...doneThreads.filter((t) => t !== f.agentId), ...(f.done ? [f.agentId] : [])]), changed();
      case "bots.memory.get": return send({ type: "bots.memory", id: f.id, botId: f.botId, ...mind }), true;
      case "bots.soul.set": return (mind.soul = f.text), remembered();
      case "bots.memory.set":
        mind.lines = f.lineId ? mind.lines.flatMap((l) => (l.id !== f.lineId ? [l] : f.text ? [{ ...l, text: f.text }] : [])) : [...mind.lines, { id: `m${Date.now()}`, text: f.text, by: "user", at: Date.now() }];
        return remembered();
    }
    return send({ type: "ack", id: f.id }), true;
  };
  return { list, verb, automations: () => [automations, runs] };
};
