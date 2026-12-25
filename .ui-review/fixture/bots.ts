// The bots of FIXTURE_BOTS: who they are, what their chats say, and what the bots.* messages answer.
import * as rich from "./bots-rich.ts";
import * as worst from "./bots-worst.ts";

const WORST = process.env.FIXTURE_BOTS === "worst";
const RICH = process.env.FIXTURE_BOTS === "rich";

const said = (id: string, kind: string, text: string) => ({ id, kind, text });
const done = (id: string) => ({ id, kind: "result", ok: true, durationMs: 42_000, usage: { inputTokens: 9000, outputTokens: 900 } });
const tool = (id: string, name: string, detail: object, call: object = { status: "ok", output: "ok", durationMs: 900 }) => ({ id, kind: "tool", call: { toolUseId: id, name, detail, ...call } });

const FOLD: [string, number, number][] = [["src/theme/colors.ts", 24, 6], ["src/theme/use-scheme.ts", 9, 14]];

export const BOT_AGENTS: any[] = RICH ? rich.AGENTS : WORST ? worst.AGENTS : [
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
    id: "stall", botId: "b1", title: "Uploads stall at 99% on slow networks", provider: "claude", model: "opus", repo: "app-android", branch: "fix/upload-stall", status: "idle", ago: 3, waiting: "question",
    diff: [["src/upload/queue.ts", 26, 11], ["src/upload/queue.test.ts", 48, 0]],
    items: [said("u1", "user", "Uploads stall at 99% on slow networks. Find where it starts, and fix it with a test."), said("u2", "assistant", "Reproduced.")],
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

const asks = (agentId: string, toolName: string, detail: object, rest = {}) => ({ requestId: `ask-${agentId}`, agentId, toolName, detail, ...rest });
const question = (question: string, options: [string, string][]) => ({ kind: "other", name: "AskUserQuestion", input: { questions: [{ question, header: "", options: options.map(([label, description]) => ({ label, description })), multiSelect: false }] } });

/** What a bot's thread waits for, by its session. */
export const BOT_ASKS: Record<string, any> = WORST ? worst.ASKS : {
  stall: asks("stall", "AskUserQuestion", question("Turn the fix on for everyone, or behind upload_ack_v2 first?", [["Behind the flag", "It can be turned off without a release"], ["For everyone", "One path to look after"]])),
  "login-btn": asks("login-btn", "Bash", { kind: "shell", command: "adb -s lab-tablet install app-debug.apk" }, { options: [{ id: "always", label: "Always allow adb" }], feedback: true }),
};

const MIN = 60_000;
/** What was said in each main chat and thread, oldest first, by the bot's or the thread's id. `ago` is minutes. */
const chats = (): Record<string, any[]> => RICH ? rich.CHATS : WORST ? worst.CHATS : ({
  b1: [
    { from: "automation", ago: 300, title: "Morning bug digest" },
    { from: "bot", ago: 298, steps: 5, text: "Morning! Three new reports overnight:\n\n- **Uploads stall at 99%** on slow networks\n- **Opening a note offline** crashes the app\n- A white flash in dark mode" },
    { from: "user", ago: 190, text: "Take all three" },
    { from: "user", ago: 190, text: "And the login button on tablets, please" },
    { from: "bot", ago: 189, text: "On it. A thread each, and I will write here when one needs you or is done." },
    { from: "bot", ago: 189, kind: "threads", threadIds: ["bt-stall", "bt-crash", "bt-dark", "bt-login"] },
    { from: "bot", ago: 54, steps: 1, text: "The dark mode flicker is fixed, and its pull request is open for you to look at." },
    { from: "user", ago: 40, text: "Nice. The crash happens on shared notes too" },
    { from: "bot", ago: 40, kind: "passed", threadIds: ["bt-crash"], text: "It happens on shared notes too." },
    { from: "bot", ago: 39, text: "Passed that on." },
    { from: "bot", ago: 30, kind: "threads", threadIds: ["bt-lost"] },
    { from: "bot", ago: 30, kind: "ended", threadIds: ["bt-lost"], threadId: "bt-lost", main: true, error: "git worktree add: no space left on device" },
    { from: "bot", ago: 28, kind: "ended", threadId: "bt-share", main: true },
  ],
  "bt-stall": [
    { from: "main", ago: 188, text: "Uploads stall at 99% on slow networks (reports 1182, 1190, 1203). Reproduce it, find where it starts, and fix it with a test that fails without the fix." },
    { from: "bot", ago: 170, steps: 12, text: "Reproduced. `UploadQueue` marks the last chunk as sent when the socket accepts it, not when the server has it." },
    { from: "user", ago: 60, text: "Does it lose the file?" },
    { from: "bot", ago: 59, text: "No. It waits for a reply that was already dropped." },
    { from: "thread", ago: 30, threadIds: ["bt-crash"], text: "I am changing `src/notes/open.ts`. Leave that file to me." },
    { from: "bot", ago: 4, steps: 7, text: "The fix waits for the server's reply. The new test fails without it and passes with it, **42 of 42**." },
    { from: "bot", ago: 3, kind: "ask", main: true, ask: BOT_ASKS.stall },
  ],
  "bt-crash": [
    { from: "main", ago: 188, text: "Opening a note offline crashes the app. Reproduce it, find the cause, fix it with a test." },
    { from: "bot", ago: 180, steps: 3, text: "With the network off, `openNote` awaits a fetch that never settles, then reads `note.body` of undefined." },
    { from: "main", ago: 40, text: "It happens on shared notes too." },
  ],
  "bt-login": [
    { from: "main", ago: 188, text: "The login button is off-center on tablets." },
    { from: "bot", ago: 15, text: "I need the lab tablet to check the fix." },
    { from: "bot", ago: 14, kind: "ask", main: true, ask: BOT_ASKS["login-btn"] },
  ],
  "bt-dark": [
    { from: "main", ago: 188, text: "Dark mode flickers at launch." },
    { from: "bot", ago: 120, kind: "ask", main: true, closed: true, ask: asks("dark-flicker", "AskUserQuestion", question("Keep the splash screen white in light mode?", [["Yes", ""], ["Match the theme", ""]])), answer: { decision: "allow", answers: { "Keep the splash screen white in light mode?": "Match the theme" } } },
    { from: "bot", ago: 55, steps: 4, told: true, main: true, text: "Fixed: the scheme is read before the first frame, in `src/theme/use-scheme.ts`.\n\n- The launch test fails without it\n- The pull request is open\n\nI did not check Android 8." },
  ],
  "bt-lost": [{ from: "main", ago: 30, text: "Measure a cold start on the lab tablet and cut what it doesn't need." }],
  "bt-share": [{ from: "main", ago: 1560, text: "Sharing a note loses its image." }, { from: "bot", ago: 1500, told: true, text: "Merged." }],
  // Long enough for three pages.
  b2: [...Array.from({ length: 150 }, (_, i) => ({ from: i % 2 ? "bot" : "user", ago: 4000 - i * 3, text: i % 2 ? `Answer ${i}. ${"The numbers for that week are in the sheet. ".repeat(1 + (i % 5))}` : `Question ${i}` })), { from: "user", ago: 191, text: "What did we ship last week?" }, { from: "bot", ago: 190, steps: 2, text: "Eleven pull requests: six fixes, three features, two docs." }],
  b3: [{ from: "user", ago: 3001, text: "Draft the launch post." }, { from: "bot", ago: 3000, text: "Here is a first draft." }],
});

const thread = (id: string, agentId: string, title: string, ago: number, rest = {}) => ({ id, botId: "b1", agentId, title, ago, ...rest });
const THREADS: any[] = RICH ? rich.THREADS : WORST ? worst.THREADS : [
  thread("bt-stall", "stall", "Uploads stall at 99% on slow networks", 189),
  thread("bt-crash", "crash-offline", "Crash opening a note offline", 189),
  thread("bt-dark", "dark-flicker", "Dark mode flickers at launch", 189),
  thread("bt-login", "login-btn", "Login button off-center on tablets", 189),
  thread("bt-lost", "", "Trim the app's start time", 30, { error: "git worktree add: no space left on device" }),
  thread("bt-share", "share-sheet", "Share sheet loses the image", 1560, { done: true }),
];

const pr = (number: number, title: string, branch: string, state: string, additions: number, deletions: number, hours: number) => ({
  number, title, url: `https://github.com/acme/app-android/pull/${number}`, state, isDraft: false, statusCheckRollup: [], reviewDecision: "", latestReviews: [], reviewRequests: [], mergeable: "MERGEABLE",
  mergeStateStatus: "CLEAN", headRefName: branch, headRefOid: "0", baseRefName: "main", body: "", author: { login: "me" }, createdAt: new Date(Date.now() - hours * 3_600_000).toISOString(), labels: [], additions, deletions, commits: [], comments: [], reviews: [],
});
/** What `gh pr view` prints in the worktree of the thread `id`. */
export const botPr = (id: string, branch: string) =>
  ({ "dark-flicker": pr(412, "Read the colour scheme before the first frame", branch, "OPEN", 33, 20, 1), "share-sheet": pr(398, "Keep the image when a note is shared", branch, "MERGED", 12, 3, 26) })[id];

const ISSUE = tool("d2", "Bash", { kind: "shell", command: "gh issue view 1020 --json title,body,state", description: "Read the title, body and status of issue 1020" }, { status: "running" });
/** What an agent does after "take your time", and how long after the message, in ms; nothing at the end. */
const WORK: [number, object | undefined][] = [
  [300, said("d1", "thinking", "The report says it stalls")],
  [700, said("d1", "thinking", "The report says it stalls at 99%, so the last chunk is the one to look at.")],
  [2000, ISSUE],
  [4000, said("d3", "thinking", "The reporter's trace shows the socket taking the last chunk while the server never answers, so the queue calls it sent too early and then waits for a reply that was already dropped on the way.")],
  [5000, said("d3", "thinking", "…the server never answers, so the queue calls it sent too early and then waits for a reply that was already dropped on the way. The fix is to mark it sent when the server has it, not the socket.")],
  [6000, undefined],
];

type Bot = { id: string; name: string; project?: string; provider: string; model?: string; effort?: string; access: string; agentId?: string; paused?: boolean; notifyNeeds?: boolean; notifyDone?: boolean };

export const botVerbs = (seeded: boolean, project: string, now: number) => {
  let bots: Bot[] = !seeded ? [] : RICH ? rich.BOTS : WORST ? worst.BOTS : [
    { id: "b1", name: "Scout", project, provider: "claude", model: "opus", access: "auto", agentId: "scout", notifyNeeds: true, notifyDone: true },
    { id: "b2", name: "Tally", provider: "codex", access: "ask", agentId: "tally", notifyNeeds: true },
    { id: "b3", name: "Pico", provider: "claude", access: "auto", agentId: "pico", paused: true, notifyNeeds: true },
  ];
  let threads: any[] = !seeded ? [] : THREADS.map(({ ago, ...t }) => ({ ...t, createdAt: now - ago * MIN }));
  let seq = 0;
  let refused = false;
  const messages: any[] = !seeded ? [] : Object.entries(chats())
    .flatMap(([chat, all]) => all.map((m, i) => ({ kind: "text", ...(/^[bw]t-/.test(chat) ? { threadId: chat, botId: "b1", ...(!i && { main: true }) } : { botId: chat }), ...m })))
    .sort((a, b) => b.ago - a.ago)
    .map(({ ago, ...m }) => ({ ...m, id: `bm${++seq}`, seq, at: now - ago * MIN }));
  const memory: Record<string, { soul: string; lines: { id: string; text: string; by?: string; agentId?: string; at?: number }[] }> = WORST ? worst.MEMORY : {
    b1: {
      soul: "You are Scout. You take bug reports for app-android.\n\nReproduce first. Then say where it starts, and only then propose a fix. Every fix comes with a test that fails without it.",
      lines: [
        { id: "m1", text: "Branch from main and squash on merge", by: "user", agentId: "scout", at: now - 3_600_000 },
        { id: "m2", text: "The lab tablet runs API 28 and needs a reboot before adb sees it", by: "bot", agentId: "login-btn", at: now - 26 * 3_600_000 },
        { id: "m3", text: "The theme is set in src/theme/use-scheme.ts, not in the activity" },
      ],
    },
  };
  let automations = !seeded ? [] : WORST ? worst.AUTOMATIONS : [
    { id: "ba1", botId: "b1", name: "Morning bug digest", prompt: "Read the new bug reports and tell me which ones matter", provider: "claude", folder: "", schedule: { kind: "days", days: [1, 2, 3, 4, 5], time: "09:00" }, enabled: true, nextRunAt: now + 3_600_000 },
    { id: "ba2", botId: "b1", name: "Stale threads", prompt: "Close what is merged", provider: "claude", folder: "", schedule: { kind: "interval", everyMin: 60 }, enabled: false, nextRunAt: 0 },
  ] as any[];
  const runs = !seeded ? [] : [
    { id: "br1", automationId: "ba1", startedAt: now - 5 * 3_600_000, status: "succeeded", trigger: "schedule", why: "", agentId: WORST ? "w-long" : "dark-flicker" },
    { id: "br2", automationId: "ba1", startedAt: now - 29 * 3_600_000, status: "failed", trigger: "schedule", why: "Claude Code was signed out", agentId: "" },
  ];
  const list = () => ({ type: "bots.list", bots, threads });
  /** What agents do as a client connects. */
  const doing = () => (!seeded || RICH || WORST ? [] : [{ type: "bots.doing", botId: "b1", threadId: "bt-crash", item: ISSUE }]);
  const told = () => ({ type: "automations", automations, runs });
  const wire = ({ botId, ...m }: any) => m;
  const say = (send: (msg: object) => void, botId: string, m: object) => {
    const message = { kind: "text", at: Date.now(), ...m, id: (m as any).id ?? `bm${++seq}`, seq: ++seq, botId };
    messages.push(message);
    send({ type: "bots.message", botId, message: wire(message) });
  };
  /** Answers `f` when it is a bots.* message, or one about a bot's automation. */
  const verb = (f: any, send: (msg: object) => void, create: (id: string, botId: string, title: string) => object, status: (agentId: string, status: string) => void) => {
    if (f.type === "automation.save" && f.automation?.botId) {
      const saved = { nextRunAt: now + 3_600_000, ...f.automation, id: f.automation.id || `ba${Date.now()}` };
      automations = [...automations.filter((a) => a.id !== saved.id), saved];
      send({ type: "ack", id: f.id });
      return send(told()), true;
    }
    if (f.type === "permission.resolve") {
      const { decision, option, message, answers } = f;
      for (const m of messages.filter((m) => m.ask?.requestId === f.requestId && !m.closed)) {
        Object.assign(m, { closed: true, answer: { decision, option, message, answers } });
        send({ type: "bots.message", botId: m.botId, message: wire(m) });
      }
      return false;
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
      case "bots.thread.done": return Object.assign(threads.find((t) => t.id === f.threadId), { done: f.done }), changed();
      case "bots.thread.rename": return Object.assign(threads.find((t) => t.id === f.threadId), { title: f.title }), changed();
      case "bots.thread.delete": return (threads = threads.filter((t) => t.id !== f.threadId)), changed();
      case "bots.chat.get": {
        const all = messages.filter((m) => m.botId === f.botId && (f.threadId ? m.threadId === f.threadId : !m.threadId || m.main) && (!f.before || m.seq < f.before));
        const page = all.slice(-(f.limit ?? 60));
        return send({ type: "bots.chat", id: f.id, botId: f.botId, threadId: f.threadId, messages: page.map(wire), older: all.length > page.length }), true;
      }
      case "bots.send":
        if (f.text === "refuse this" && !refused) return (refused = true), send({ type: "error", id: f.id, message: "Claude Code is signed out" }), true;
        send({ type: "ack", id: f.id });
        say(send, f.botId, { id: f.messageId, threadId: f.threadId, from: "user", text: f.text });
        const reply = () => say(send, f.botId, { threadId: f.threadId, from: "bot", text: "Got it." });
        if (!/take your time/i.test(f.text)) return setTimeout(reply, 600), true;
        const agent = f.threadId ? threads.find((t) => t.id === f.threadId).agentId : bot!.agentId;
        status(agent, "working");
        for (const [at, item] of WORK) setTimeout(() => send({ type: "bots.doing", botId: f.botId, threadId: f.threadId, item }), at);
        setTimeout(() => (reply(), status(agent, "idle")), WORK.at(-1)![0]);
        return true;
      case "bots.steps.get":
        return send({ type: "bots.steps", id: f.id, botId: f.botId, messageId: f.messageId, items: [tool("x1", "Read", { kind: "read", path: "src/upload/queue.ts" }), tool("x2", "Edit", { kind: "edit", path: "src/upload/queue.ts" }), tool("x3", "Bash", { kind: "shell", command: "pnpm test --filter upload" })].map((i, n) => ({ ...i, seq: n + 1, ts: now })) }), true;
      case "bots.memory.get": return send({ type: "bots.memory", id: f.id, botId: f.botId, ...mind }), true;
      case "bots.soul.set": return (mind.soul = f.text), remembered();
      case "bots.memory.set":
        mind.lines = f.lineId ? mind.lines.flatMap((l) => (l.id !== f.lineId ? [l] : f.text ? [{ ...l, text: f.text }] : [])) : [...mind.lines, { id: `m${Date.now()}`, text: f.text, by: "user", at: Date.now() }];
        return remembered();
    }
    return send({ type: "ack", id: f.id }), true;
  };
  return { list, doing, verb, automations: () => [automations, runs] };
};
