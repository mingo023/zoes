// The fake pocketd of bot tasks (bot.tasks.v2): stateful tasks behind every bottask.* verb, bot.starters and the
// bottask.changed push. fixture.ts documents the FIXTURE_BOT_TASKS env flags.
import { deflateSync } from "node:zlib";

type Ws = { send(s: string): unknown };
type Json = Record<string, any>;
export type BotTasksHost = {
  now: number;
  repos: { path: string; id: string; name: string }[];
  bots(): Json[];
  setBots(bots: Json[]): void;
  botLists(ws: Ws): void;
  /** A session the desktop can open. `home` gives it a terminal too, as a bot's Home chat has. */
  session(s: Json, home: boolean): void;
  timeline(agentId: string, items: Json[]): void;
  delegations(agentId: string, tasks: Json[]): void;
};

const env = process.env;
const MODE = env.FIXTURE_BOT_TASKS ?? "";
const SLOW = Number(env.FIXTURE_BOT_TASKS_SLOW ?? 0);
const FAIL = (env.FIXTURE_BOT_TASKS_FAIL ?? "").split(",").filter(Boolean);
const STARTERS_MS = Number(env.FIXTURE_BOT_TASKS_STARTERS_MS ?? 0);
const MANY = Number(env.FIXTURE_BOT_TASKS_MANY ?? 0);
const EVENTS = Number(env.FIXTURE_BOT_TASKS_EVENTS ?? 0);
const GONE = env.FIXTURE_BOT_TASKS_GONE ?? "";
const LIVE = Number(env.FIXTURE_BOT_TASKS_LIVE ?? 0);
const HANDIN = Number(env.FIXTURE_BOT_TASKS_HANDIN ?? 0);
const REFUSE = env.FIXTURE_BOT_TASKS_REFUSE ?? "";
const PUSH = (env.FIXTURE_BOT_TASKS_PUSH ?? "").split(",").filter(Boolean).map((x) => x.split(":"));
let uploadRefused = false;

/** Answers one bot.attachment.put, as FIXTURE_BOT_UPLOAD_MS and FIXTURE_BOT_UPLOAD_FAIL say. False when it refused it. */
export const uploadReply = (ws: Ws, f: Json): boolean => {
  if (!f.last) return ws.send(JSON.stringify({ type: "ack", id: f.id })), true;
  if (f.name === env.FIXTURE_BOT_UPLOAD_FAIL && !uploadRefused) {
    uploadRefused = true;
    ws.send(JSON.stringify({ type: "error", id: f.id, code: "unavailable", message: "The upload didn’t arrive." }));
    return false;
  }
  const done = () => ws.send(JSON.stringify({ type: "bot.attachment.done", id: f.id, botId: f.botId, fileId: f.fileId }));
  const wait = Number(env.FIXTURE_BOT_UPLOAD_MS ?? 0);
  if (wait) setTimeout(done, wait);
  else done();
  return true;
};

const MIN = 60_000;
const STATES = ["needs", "review", "working", "planned", "approved", "closed"];
const READS = ["list", "get", "changes", "diff", "activity", "comments", "file", "pr"];

// A PNG drawn from rectangles, so a proof image is a real picture without a binary in the repo.
const png = (width: number, height: number, rects: [number, number, number, number, number][]) => {
  const raw = Buffer.alloc((width * 3 + 1) * height);
  for (const [x, y, w, h, rgb] of [[0, 0, width, height, 0xf4f2ee] as const, ...rects])
    for (let row = y; row < y + h; row++)
      for (let col = x; col < x + w; col++) raw.writeUIntBE(rgb, row * (width * 3 + 1) + 1 + col * 3, 3);
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(Bun.hash.crc32(body), body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), chunk("IHDR", head), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]).toString("base64");
};
const CART_PNG = png(640, 360, [
  [0, 0, 640, 56, 0x2b2a33],
  [24, 20, 120, 16, 0xf4f2ee],
  ...[0, 1, 2].flatMap((i): [number, number, number, number, number][] => [
    [24, 80 + i * 72, 592, 60, 0xffffff],
    [40, 92 + i * 72, 36, 36, [0x8f7ee8, 0xe8a05a, 0x63b89a][i]],
    [92, 98 + i * 72, 220 - i * 40, 10, 0x2b2a33],
    [92, 116 + i * 72, 120, 8, 0xb9b6ae],
    [548, 104 + i * 72, 48, 12, 0x2b2a33],
  ]),
  [456, 304, 160, 36, 0x4b7d5a],
]);

const line = (k: string, t: string, o?: number, n?: number) => ({ k, ...(o && { o }), ...(n && { n }), t });
// Unified rows of a hunk written with "+", "-" and " " prefixes.
const hunk = (at: number, header: string, body: string[]) => {
  let o = at;
  let n = at;
  return [
    line("h", `@@ -${at} +${at} @@ ${header}`),
    ...body.map((s) => (s[0] === "+" ? line("a", s.slice(1), undefined, n++) : s[0] === "-" ? line("d", s.slice(1), o++) : line("c", s.slice(1), o++, n++))),
  ];
};
const CART_DIFF = hunk(12, "export async function signIn(user: User) {", [
  " export async function signIn(user: User) {",
  "-  return loadCart(user.id)",
  "+  const saved = await loadCart(user.id)",
  "+  const cart = merge(saved, guest.items)",
  "+  await saveCart(user.id, cart)",
  "+  guest.clear()",
  "+  return cart",
  " }",
]);
const long = (rows: number) => hunk(1, "describe('cart')", Array.from({ length: rows }, (_, i) => `+  it('keeps item ${i + 1} across sign-in', () => expect(cart.items[${i}]).toBeDefined())`));
const file = (path: string, lines: Json[], extra: Json = {}) => ({
  path,
  status: extra.oldPath ? "R" : "M",
  added: lines.filter((l) => l.k === "a").length,
  removed: lines.filter((l) => l.k === "d").length,
  lines,
  ...extra,
});

export function botTasks(host: BotTasksHost) {
  const now = host.now;
  const ago = (min: number) => now - min * MIN;
  const [store, studio] = host.repos;
  let serial = 0;
  const next = (prefix: string) => `${prefix}_${++serial}`;
  const tasks = new Map<string, Json>();
  const watchers = new Set<Ws>();
  const requests = new Map<string, { hash: string; reply: Json }>();
  const uploads = new Map<string, { name: string; data: string }>();
  const goneAt = new Set<string>();
  const staled = new Set<string>();
  let cardRefused = false;
  const botOf = (id: string) => host.bots().find((b) => b.id === id);
  const botName = (id: string) => botOf(id)?.name ?? id;

  const run = (t: Json, over: Json = {}) => {
    const id = next("br");
    const r = {
      id, kind: "worker", actor: "", name: t.title, agent: "claude", state: "working", round: t.round, sessionId: `${t.taskId}-${id}`, sessionOpen: true,
      tree: `${store.path}.worktrees/${t.taskId}`, treeOpen: true, branch: "", workerId: `w-${id}`, startedAt: ago(30), endedAt: 0, workedMs: 0, report: "", error: "", continued: false, logGone: false, ...over,
    };
    t.runs.push(r);
    if (r.sessionOpen && !t.host) {
      host.session({ id: r.sessionId, title: r.name, provider: r.agent, status: r.state === "working" ? "working" : "idle", parent: `${t.botId}-home`, tree: r.tree }, false);
      host.timeline(r.sessionId, [
        { id: `${r.sessionId}-u`, kind: "user", text: t.request.text },
        { id: `${r.sessionId}-a`, kind: "assistant", text: r.report || `Working on “${t.title}”.` },
      ]);
    }
    return r;
  };
  const event = (t: Json, kind: string, text: string, over: Json = {}) => {
    t.events.push({ id: next("be"), at: Date.now(), kind, actor: { kind: "zoes", name: "Zoes" }, runId: "", round: t.round, text, file: "", result: "", requestId: "", ...over });
  };
  const by = (kind: string, name: string, over: Json = {}) => ({ actor: { kind, name }, ...over });
  const task = (botId: string, taskId: string, title: string, state: string, reason: string, minutes: number, over: Json = {}) => {
    const bot = botOf(botId);
    const repo = bot?.project === studio.path ? studio : store;
    const t: Json = {
      botId, taskId, title, state, reason, reasonText: "", stateAt: ago(minutes), createdAt: ago(minutes + 40), origin: "owner", originName: "", project: repo.id, projectName: repo.name,
      round: 1, changedSince: false, host: "", copy: false, request: { text: title, criteria: [], files: [] }, handins: [], proof: [], runs: [], comments: [], events: [], branches: [], asks: [],
      lastReply: "", skipped: 0, order: ++serial, ...over,
    };
    tasks.set(taskId, t);
    event(t, "opened", "Opened task", { ...by(t.origin === "owner" ? "owner" : "bot", t.origin === "owner" ? "You" : botName(botId)), at: t.createdAt, round: 1 });
    return t;
  };
  const step = (t: Json, r: Json, text: string, minutes: number) => {
    t.latest = { text, at: ago(minutes) };
    event(t, "step", text, { ...by("worker", r.name), runId: r.id, at: ago(minutes) });
  };
  const criteria = (...texts: string[]) => texts.map((text, i) => ({ id: `c${i + 1}`, text }));
  const branch = (t: Json, name: string, source: string, files: Json[], over: Json = {}) => {
    const b = {
      id: next("bb"), branch: name, base: "11aa22b", head: "bd20a4f", source, files, uncommitted: [] as Json[],
      commits: [{ sha: "bd20a4f", parents: ["9c1e0f7"], author: botName(t.botId), at: Math.floor(ago(34) / 1000), subject: t.title }], ...over,
    };
    t.branches.push(b);
    return b;
  };
  const pr = (number: number, over: Json = {}) => ({
    repo: "acme/store", number, url: `https://github.com/acme/store/pull/${number}`, state: "OPEN", draft: false, problem: "",
    runs: [{ name: "test", outcome: "passed", url: "https://github.com/acme/store/actions/runs/1" }], ...over,
  });
  const handin = (t: Json, round: number, minutes: number, summary: string, over: Json = {}) => {
    const h = {
      id: next("bh"), round, at: ago(minutes), by: botName(t.botId), summary, decisions: [], open: [], claimedPr: false,
      checks: t.request.criteria.map((c: Json) => ({ criterion: c.id, text: c.text, status: "unchecked", source: "" })), ...over,
    };
    t.handins.push(h);
    event(t, "handed_in", summary, { ...by("bot", h.by), at: h.at, round });
    return h;
  };
  const askFor = (t: Json, r: Json, kind: "question" | "permission", detail: Json, minutes: number) => {
    const requestId = `ask-${t.taskId}-${t.asks.length + 1}`;
    const toolName = kind === "question" ? "AskUserQuestion" : "Bash";
    t.asks.push({ requestId, agentId: r.sessionId, actor: r.name, kind, at: ago(minutes), request: { requestId, agentId: r.sessionId, toolName, detail, ...(kind === "permission" && { options: [{ id: "bot-always", label: `Always allow for ${botName(t.botId)}` }], feedback: true }) } });
    r.state = "asking";
    event(t, kind, detail.command ?? detail.input.questions[0].question, { ...by("worker", r.name), runId: r.id, requestId, at: ago(minutes) });
    host.session({ id: r.sessionId, status: "needsYou" }, false);
  };
  const question = (q: string, header: string, ...options: string[]) => ({ kind: "other", name: "AskUserQuestion", input: { questions: [{ question: q, header, options: options.map((label) => ({ label, description: "" })), multiSelect: false }] } });

  const seed = () => {
    const guest = task("bot_pip", "bt_guest", "Link guest orders to accounts", "needs", "question", 46, { reasonText: "Which orders should I link?", request: { text: "Let buyers see orders placed before they signed up. Keep other people’s orders private.", criteria: criteria("A buyer sees their guest orders after sign-up", "Nobody sees another buyer’s order"), files: [] } });
    const g1 = run(guest, { name: "Link past orders", branch: "fix/guest-orders" });
    const g2 = run(guest, { name: "Backfill emails", branch: "fix/guest-backfill", agent: "codex" });
    step(guest, g1, "Linking past orders", 47);
    askFor(guest, g1, "question", question("Which orders should I link? Two past orders share this email, but only one has a verified address.", "Orders", "Only verified orders", "Ask the buyer to confirm each order"), 46);
    askFor(guest, g2, "permission", { kind: "shell", command: "bun run db:backfill --dry-run", description: "Count the orders the backfill would link" }, 44);
    branch(guest, "fix/guest-orders", "tree", [file("src/orders.ts", CART_DIFF)]);

    const cart = task("bot_mira", "bt_cart", "Keep the cart after sign-in", "review", "", 32, {
      round: 2,
      request: { text: "Keep items added as a guest when the buyer signs in. Test the change and show me the cart.", criteria: criteria("Guest items survive sign-in", "Quantities add up when both carts hold an item", "No new network requests", "Sign-in works with two tabs open"), files: [{ fileId: "f_flow", name: "flow.png", path: "/home/dev/.zoes/bot-files/bot_mira/f_flow" }] },
      decision: { kind: "sendback", round: 1, at: ago(95) },
    });
    const c1 = run(cart, { name: "Merge the carts", round: 1, state: "done", branch: "fix/cart", startedAt: ago(130), endedAt: ago(100), workedMs: 1_240_000, usage: { inputTokens: 48_200, outputTokens: 6_100, cacheReadTokens: 210_000 }, report: "Merged the guest cart into the saved one." });
    const c2 = run(cart, { name: "Keep coupons too", state: "done", branch: "fix/cart", startedAt: ago(90), endedAt: ago(34), workedMs: 1_910_000, usage: { inputTokens: 61_000, outputTokens: 8_400 }, report: "Coupons now survive the merge. `npm test -- cart` passes." });
    const c3 = run(cart, { name: "Cart API", state: "done", branch: "fix/cart-api", agent: "codex", startedAt: ago(70), endedAt: ago(40), workedMs: 640_000, sessionOpen: false, treeOpen: false, logGone: true, report: "Added the merge endpoint." });
    handin(cart, 1, 100, "Signing in now keeps the guest cart.", { claimedPr: true, checks: [{ criterion: "c1", text: "Guest items survive sign-in", status: "passed", how: "npm test -- cart", command: "npm test -- cart", commit: "7a01c3e", source: "word", runId: c1.id }, { criterion: "c2", text: "Quantities add up when both carts hold an item", status: "failed", how: "Added one item twice", source: "word", runId: c1.id }, { criterion: "c3", text: "No new network requests", status: "unchecked", source: "" }, { criterion: "c4", text: "Sign-in works with two tabs open", status: "unchecked", source: "" }] });
    handin(cart, 2, 32, "Signing in used to replace the guest cart with the saved one. I now combine both carts and clear the guest copy after the save succeeds.", {
      claimedPr: true,
      decisions: ["I added the quantities when both carts contain the same item.", "Coupons on the guest cart win over saved ones."],
      open: ["I tested one browser tab. A second tab might still show the old quantity."],
      checks: [
        { criterion: "c1", text: "Guest items survive sign-in", status: "passed", how: "npm test -- cart", command: "npm test -- cart", commit: "bd20a4f", source: "seen", runId: c2.id, itemId: "t-test" },
        { criterion: "c2", text: "Quantities add up when both carts hold an item", status: "passed", how: "Added one item twice and counted", commit: "7a01c3e", outdated: true, source: "word", runId: c1.id },
        { criterion: "c3", text: "No new network requests", status: "failed", how: "npm run e2e -- network", command: "npm run e2e -- network", commit: "bd20a4f", source: "seen", runId: c2.id, itemId: "t-e2e" },
        { criterion: "c4", text: "Sign-in works with two tabs open", status: "unchecked", source: "" },
      ],
    });
    cart.proof = [
      { id: "bp_1", round: 1, kind: "output", caption: "Cart tests", command: "npm test -- cart", output: "3 passed · 1 failed", by: c1.name, at: ago(101) },
      { id: "bp_2", round: 2, kind: "image", caption: "Cart after sign-in", name: "cart.png", size: Buffer.from(CART_PNG, "base64").length, fileId: "f_cart", by: c2.name, at: ago(36) },
      { id: "bp_3", round: 2, kind: "output", caption: "", command: "npm test -- cart", output: "✓ keeps guest items\n✓ adds quantities\n✓ keeps the coupon\n✓ clears the guest cart\n\n4 passed · 0 failed", by: c2.name, at: ago(35) },
      { id: "bp_4", round: 2, kind: "link", caption: "Preview deploy", url: "https://preview.acme.example/cart", by: botName("bot_mira"), at: ago(34) },
      { id: "bp_5", round: 2, kind: "file", caption: "Network trace", name: "trace.json", size: 1832, fileId: "f_trace", by: c2.name, at: ago(33) },
    ];
    const main = branch(cart, "fix/cart", "tree", [
      file("src/cart.ts", CART_DIFF),
      file("src/cart.test.ts", long(600)),
      file("src/session/guest.ts", hunk(3, "class Guest {", [" class Guest {", "+  clear() {", "+    this.items = []", "+  }", " }"]), { oldPath: "src/guest.ts" }),
      file("public/empty-cart.png", [], { binary: true }),
    ], {
      uncommitted: [{ path: "notes.md", status: "?" }],
      commits: [
        { sha: "bd20a4f", parents: ["7a01c3e"], author: "Mira", at: Math.floor(ago(34) / 1000), subject: "Keep the coupon when the carts merge" },
        { sha: "7a01c3e", parents: ["11aa22b"], author: "Mira", at: Math.floor(ago(101) / 1000), subject: "Keep the guest cart after sign-in" },
      ],
      pr: pr(184, { runs: [{ name: "test", outcome: "passed", url: "https://github.com/acme/store/actions/runs/1" }, { name: "e2e", outcome: "failed", url: "https://github.com/acme/store/actions/runs/2" }, { name: "lint", outcome: "pending", url: "https://github.com/acme/store/actions/runs/3" }, { name: "deploy", outcome: "skipped", url: "" }] }),
      returned: ["src/cart.ts"],
    });
    main.hidden = { "notes.md": hunk(1, "", ["+Ask about the second tab."]) };
    branch(cart, "fix/cart-api", "branch", [file("api/merge.ts", hunk(1, "", ["+export const merge = (saved: Cart, guest: Cart) => ({", "+  ...saved,", "+  items: add(saved.items, guest.items),", "+})"]))], { base: "33cc44d", head: "e5f6a7b", commits: [{ sha: "e5f6a7b", parents: ["33cc44d"], author: "Mira", at: Math.floor(ago(40) / 1000), subject: "Add the cart merge endpoint" }] });
    cart.findings = [
      { id: "bf_1", runId: "br_review", agent: "codex", branchId: main.id, path: "src/cart.ts", line: 15, side: "new", text: "A save that fails still clears nothing, but the merged cart is returned as if it was kept.", outdated: false },
      { id: "bf_2", runId: "br_review", agent: "codex", branchId: main.id, path: "src/cart.ts", line: 13, side: "old", text: "The old path loaded the cart once; this loads it on every focus.", outdated: true },
    ];
    run(cart, { id: "br_review", kind: "review", name: "Second opinion", agent: "codex", state: "done", startedAt: ago(30), endedAt: ago(27), workedMs: 180_000, sessionId: "bt_cart-review", sessionOpen: false, treeOpen: false, tree: "", report: "2 findings." });
    cart.memory = [{ id: "drf_cart", quote: "Always keep guest carts", text: "Guest carts are kept for 30 days", project: store.name }];
    cart.comments = [
      { id: "cm-1", round: 1, kind: "sendback", author: "owner", name: "You", at: ago(95), text: "Keep the coupon too, and add quantities.", notes: [{ branchId: main.id, path: "src/cart.ts", side: "new", line: 14, head: "7a01c3e", snippet: "const cart = merge(saved, guest.items)", text: "The coupon is lost here" }] },
      { id: "cm-2", round: 2, kind: "comment", author: "owner", name: "You", at: ago(80), text: "Does this cover Safari?" },
      { id: "cm-3", round: 2, kind: "reply", author: "bot_mira", name: "Mira", at: ago(78), text: "It does: the cart lives in the session, not in local storage." },
    ];
    step(cart, c2, "Ran npm test -- cart", 35);
    event(cart, "command", "npm test -- cart", { ...by("worker", c2.name), runId: c2.id, result: "4 passed", at: ago(35), id: "t-test" });
    event(cart, "file", "Edited src/cart.ts", { ...by("worker", c2.name), runId: c2.id, file: "src/cart.ts", at: ago(37) });
    event(cart, "sent_back", "Keep the coupon too, and add quantities.", { ...by("owner", "You"), at: ago(95), round: 2 });
    event(cart, "commented", "Does this cover Safari?", { ...by("owner", "You"), at: ago(80) });
    for (let i = 0; i < EVENTS; i++) event(cart, i % 3 ? "step" : "command", i % 3 ? `Checked case ${i + 1} of the cart merge` : `npm test -- cart/${i + 1}`, { ...by("worker", c2.name), runId: c2.id, result: i % 3 ? "" : "1 passed", at: ago(34) - (EVENTS - i) * 500 });

    const email = task("bot_pip", "bt_email", "Add totals to email receipts", "review", "", 18, { request: { text: "Show a clear total on each receipt, including the buyer’s currency.", criteria: criteria("Receipts include a total", "Currencies with no decimal places"), files: [] } });
    const e1 = run(email, { name: "Receipt totals", state: "done", branch: "fix/receipt", endedAt: ago(19), workedMs: 420_000, report: "Added the total line." });
    handin(email, 1, 18, "Receipts now show the total below the order items. I used the currency stored on the order.", { claimedPr: true, open: ["Should amounts in yen have decimal places?"], checks: [{ criterion: "c1", text: "Receipts include a total", status: "passed", how: "npm test -- receipt", command: "npm test -- receipt", commit: "210aef6", source: "word", runId: e1.id }, { criterion: "c2", text: "Currencies with no decimal places", status: "unchecked", source: "" }] });
    branch(email, "fix/receipt", "tree", [file("mail/receipt.ts", hunk(8, "export function receipt(order: Order) {", [" export function receipt(order: Order) {", "-  return items(order)", "+  const total = order.total.toFixed(2)", "+  return items(order) + total + order.currency", " }"]))], { head: "210aef6" });

    const perm = task("bot_atlas", "bt_perm", "Move uploads to the new bucket", "needs", "permission", 12, { reasonText: "rclone copy store-old:uploads store-new:uploads" });
    askFor(perm, run(perm, { name: "Copy uploads", branch: "chore/bucket" }), "permission", { kind: "shell", command: "rclone copy store-old:uploads store-new:uploads", description: "Copy the uploads to the new bucket" }, 12);

    const ci = task("bot_atlas", "bt_ci", "Find flaky integration tests", "working", "running", 12, { origin: "schedule", originName: "Nightly checks", skipped: 1, request: { text: "Rerun the failures from last night and isolate flaky tests.", criteria: [], files: [] } });
    const ciRun = run(ci, { name: "Rerun last night’s failures", branch: "test/uploads" });
    step(ci, ciRun, "Rerunning the upload suite", 1);

    const handing = task("bot_mira", "bt_handing", "Speed up the product page", "working", "handing_in", 5);
    const h1 = run(handing, { name: "Lazy images", branch: "perf/product-page" });
    step(handing, h1, "Writing the summary", 2);
    handin(handing, 1, 2, "Images below the fold now load on scroll.");
    branch(handing, "perf/product-page", "tree", Array.from({ length: 40 }, (_, i) => file(`src/product/tile-${String(i + 1).padStart(2, "0")}.tsx`, hunk(1, "", ["-<img src={src} />", "+<img src={src} loading=\"lazy\" />"]))), { more: true });

    const reminded = task("bot_pip", "bt_reminded", "Tidy the order emails", "working", "reminded", 3);
    run(reminded, { name: "Tidy emails", state: "done", endedAt: ago(4), workedMs: 90_000 });

    const failed = task("bot_mira", "bt_failed", "Import the supplier catalogue", "needs", "failed", 65, { reasonText: "claude exited with status 1: API Error 529 overloaded" });
    const f1 = run(failed, { name: "Import catalogue", state: "failed", endedAt: ago(65), error: failed.reasonText, branch: "feat/catalogue" });
    event(failed, "failed", f1.error, { ...by("worker", f1.name), runId: f1.id, at: f1.endedAt });
    const startFailed = task("bot_pip", "bt_startfail", "Rotate the webhook secret", "needs", "start_failed", 70, { reasonText: "codex isn’t signed in" });
    run(startFailed, { name: "Rotate secret", agent: "codex", state: "failed", sessionOpen: false, treeOpen: false, tree: "", endedAt: ago(70), error: "codex isn’t signed in" });
    const noHandin = task("bot_atlas", "bt_nohandin", "Profile the slow build", "needs", "not_handed_in", 140, { lastReply: "The linker takes most of the time. I can look further tomorrow." });
    run(noHandin, { name: "Profile build", state: "done", endedAt: ago(141), workedMs: 610_000 });
    const stopped = task("bot_mira", "bt_stopped", "Rewrite the search filters", "needs", "stopped", 190);
    run(stopped, { name: "Search filters", state: "stopped", endedAt: ago(190), workedMs: 240_000, branch: "feat/filters" });
    task("bot_atlas", "bt_gonebranch", "Upgrade the payment library", "needs", "branch_gone", 300, { reasonText: "chore/payments", reasonBranch: "chore/payments" });
    const elsewhereTask = task("bot_pip", "bt_elsewhere", "Round receipt tax", "needs", "branch_elsewhere", 320, { reasonText: store.path, reasonBranch: "fix/receipt-tax" });
    branch(elsewhereTask, "chore/tax-notes", "branch", [file("src/cart.ts", CART_DIFF)]);
    branch(elsewhereTask, "fix/receipt-tax", "branch", [file("src/cart.ts", CART_DIFF)]);
    task("bot_mira", "bt_reopened", "Add a gift note to orders", "needs", "reopened", 400);

    // Sent back, then the new round met trouble with its branch: round 2, only round 1 handed in.
    const blocked = (botId: string, taskId: string, title: string, reason: string, reasonText: string, minutes: number, name: string, text: string, notes: (main: Json) => Json[]) => {
      const t = task(botId, taskId, title, "needs", reason, minutes, { round: 2, reasonText, reasonBranch: name, decision: { kind: "sendback", round: 1, at: ago(minutes + 10) } });
      run(t, { name: title, round: 1, state: "done", branch: name, startedAt: ago(minutes + 40), endedAt: ago(minutes + 20), workedMs: 300_000, sessionOpen: false, treeOpen: false, tree: "" });
      handin(t, 1, minutes + 20, `${title}: ready for you.`);
      const main = branch(t, name, "branch", [file("src/cart.ts", CART_DIFF)]);
      t.comments.push({ id: next("cm"), round: 1, kind: "sendback", author: "owner", name: "You", at: ago(minutes + 10), text, notes: notes(main) });
      event(t, "sent_back", text || "1 line note", { ...by("owner", "You"), at: ago(minutes + 10) });
    };
    const note = (main: Json, side: string, line: number, snippet: string, text: string) => ({ branchId: main.id, path: "src/cart.ts", side, line, head: main.head, snippet, text });
    blocked("bot_mira", "bt_blocked", "Remember the delivery address", "branch_elsewhere", store.path, 30, "fix/address", "Keep it when the buyer signs out.", (main) => [
      note(main, "new", 14, "const cart = merge(saved, guest.items)", "The address is dropped here"),
      note(main, "old", 13, "return loadCart(user.id)", "This line kept it before"),
    ]);
    blocked("bot_atlas", "bt_blocked2", "Speed up the asset upload", "branch_gone", "chore/assets", 25, "chore/assets", "", (main) => [note(main, "new", 15, "await saveCart(user.id, cart)", "Only upload what changed")]);

    task("bot_atlas", "bt_build", "Trim the release build", "planned", "queued", 21, { request: { text: "Remove unused assets from the release build. Compare the bundle size before and after.", criteria: [], files: [] }, order: 1 });
    task("bot_atlas", "bt_tax", "Test tax rounding", "planned", "queued", 9, { request: { text: "Cover half-cent values in the checkout tests.", criteria: criteria("Half a cent rounds up"), files: [] }, order: 2, origin: "suggestion" });
    task("bot_mira", "bt_proposal", "Retire the old discount banner", "planned", "start", 55, { origin: "bot", originName: "Mira" });
    task("bot_sage", "bt_sage1", "Draft the returns policy", "planned", "paused", 200);
    task("bot_sage", "bt_sage2", "Check the sitemap", "planned", "paused", 180);
    const waiting = task("bot_sage", "bt_sagewaits", "Compare the shipping rates", "working", "running", 160);
    run(waiting, { name: "Shipping rates", state: "done", endedAt: ago(161), workedMs: 200_000, branch: "docs/shipping" });
    const going = task("bot_sage", "bt_sageruns", "List the broken links", "working", "running", 15);
    step(going, run(going, { name: "Broken links", branch: "fix/links" }), "Checking the help pages", 2);

    const docs = task("bot_mira", "bt_docs", "Document the import format", "approved", "", 125, { decision: { kind: "approve", round: 1, at: ago(125) }, request: { text: "Write a concise CSV example for the import guide.", criteria: criteria("Both records import correctly"), files: [] } });
    run(docs, { name: "Import example", state: "done", branch: "docs/import", endedAt: ago(150), workedMs: 200_000, sessionOpen: false, treeOpen: false, tree: "" });
    handin(docs, 1, 150, "I added an example with quoted names, a header and two records.", { checks: [{ criterion: "c1", text: "Both records import correctly", status: "passed", how: "npm test -- import", command: "npm test -- import", commit: "c41d9aa", source: "seen" }] });
    docs.proof = [{ id: "bp_docs", round: 1, kind: "output", caption: "", command: "npm test -- import", output: "5 passed · 0 failed", by: "Import example", at: ago(151) }];
    branch(docs, "docs/import", "pr", [file("docs/import.md", hunk(20, "## Example", [" ## Example", "+```csv", "+name,sku", "+\"Mug, large\",M-1", "+```"]))], { head: "c41d9aa", pr: pr(179) });

    const old = task("bot_mira", "bt_old", "Show stock on the product page", "review", "", 1500, { changedSince: true, request: { text: "Show how many are left when fewer than five.", criteria: criteria("Shows the count under five"), files: [] } });
    const oldRun = run(old, { name: "Stock badge", state: "done", endedAt: ago(1500), workedMs: 310_000, sessionOpen: false, treeOpen: false, tree: "", logGone: true });
    handin(old, 1, 1500, "Product pages show “Only 3 left” when stock is under five.", { checks: [{ criterion: "c1", text: "Shows the count under five", status: "passed", how: "Read the page with 3 in stock", commit: "4be11f0", outdated: true, source: "word", runId: oldRun.id }] });
    branch(old, "feat/stock", "saved", [file("src/product/stock.tsx", CART_DIFF)], { head: "4be11f0" });

    task("bot_pip", "bt_legacy", "Audit the old discount codes", "closed", "before", 1440, { reasonText: "Done" });
    task("bot_atlas", "bt_quiet", "Check package updates", "closed", "nothing", 2880, { origin: "schedule", originName: "Dependencies", reasonText: "All packages are current." });
    task("bot_mira", "bt_wontfix", "Support the old checkout", "closed", "owner", 3000, { decision: { kind: "close", round: 1, at: ago(3000) } });
    // A goal from before tasks: its worker became a closed task and the goal stayed open.
    task("bot_mira", "bt_before", "Time the checkout build", "closed", "before", 4500, { reasonText: "Done" });
    task("bot_atlas", "bt_replaced", "Back up the media folder", "closed", "replaced", 4000, { origin: "schedule", originName: "Nightly backup", reasonText: "A newer run took its place." });

    const copy = { host: "studio", copy: true };
    handin(task("bot_nova", "bt_nova1", "Resize the hero images", "review", "", 260, copy), 1, 260, "The hero images are now served at three widths.");
    task("bot_nova", "bt_nova2", "Renew the signing certificate", "approved", "", 5000, copy);

    for (let i = 0; i < MANY; i++) {
      const state = ["review", "approved", "closed", "needs", "working", "planned"][i % 6];
      const reason = { needs: "stopped", working: "running", planned: "queued", closed: "owner" }[state] ?? "";
      task(["bot_mira", "bot_pip", "bot_atlas"][i % 3], `bt_many${String(i).padStart(4, "0")}`, `Task ${i + 1}: check the ${["cart", "search", "upload", "receipt", "sign-in"][i % 5]} flow`, state, reason, 600 + i, { order: 10_000 + i });
    }
  };

  const quiet = (t: Json) => t.state === "closed" && t.reason === "nothing";
  const queued = (botId: string) => [...tasks.values()].filter((t) => t.botId === botId && t.state === "planned" && ["owner", "suggestion"].includes(t.origin)).sort((a, b) => a.order - b.order);
  const preview = (t: Json): string => {
    if (t.state === "review" || t.state === "approved") return t.handins.at(-1)?.summary ?? "";
    if (t.state === "working") return t.latest?.text ?? "";
    return t.reasonText || (t.state === "needs" ? t.lastReply : "");
  };
  const row = (t: Json) => {
    const q = queued(t.botId);
    const at = q.indexOf(t);
    const idle = t.state === "working" && t.reason !== "handing_in" && !activeRun(t);
    const reason = idle && botOf(t.botId)?.paused ? "paused" : t.reason;
    const { botId, taskId, title, state, reasonText, stateAt, createdAt, origin, originName, project, projectName, round, changedSince, host: onHost, copy } = t;
    return { botId, taskId, title, state, reason, reasonText, stateAt, createdAt, origin, originName, project, projectName, round, reasonBranch: ["branch_elsewhere", "branch_gone"].includes(reason) ? (t.reasonBranch ?? "") : "", preview: preview(t).slice(0, 500), ...(at >= 0 && { queue: { position: at + 1, of: q.length } }), changedSince, quiet: quiet(t), host: onHost, copy };
  };
  const activeRun = (t: Json) => t.runs.some((r: Json) => r.state === "working" || r.state === "asking");
  const openPr = (t: Json) => t.branches.find((b: Json) => b.pr?.state === "OPEN");
  const actions = (t: Json): string[] => {
    if (t.copy) return [];
    const merge = openPr(t) ? ["merge"] : [];
    switch (t.state) {
      case "planned": return [...(botOf(t.botId)?.paused ? [] : ["start"]), ...(["owner", "suggestion"].includes(t.origin) ? ["move"] : []), "close"];
      case "working": return ["comment", "stop", "close"];
      case "needs":
        if (t.reason === "question" || t.reason === "permission") return ["comment", "stop", "close"];
        if (["failed", "start_failed", "branch_gone", "branch_elsewhere"].includes(t.reason)) return ["retry", "sendback", "comment", "close", ...(activeRun(t) ? ["stop"] : [])];
        return ["sendback", "comment", "close"];
      case "review": return ["approve", "sendback", "comment", "close", ...(t.branches.some((b: Json) => b.files.length) ? ["review"] : []), ...merge];
      case "approved": return ["reopen", "close", "delete", ...merge];
      default: return ["reopen", "delete"];
    }
  };
  const revision = (t: Json) => Bun.hash(JSON.stringify([t.round, t.handins.at(-1)?.id ?? "", t.state, t.branches.map((b: Json) => [b.id, b.head])])).toString(16);

  const unmerged = (t: Json, b: Json) => (["closed", "approved"].includes(t.state) && !openPr(t) ? 0 : b.commits.length);
  const runsRevision = (t: Json) => Bun.hash(JSON.stringify([t.runs.filter((r: Json) => ["starting", "working", "asking"].includes(r.state)).map((r: Json) => r.id), t.branches.map((b: Json) => [b.id, unmerged(t, b)])])).toString(16);

  const listed = (t: Json) => !goneAt.has(t.taskId);
  const order = (a: Json, b: Json, oneBot: boolean) => {
    const by = STATES.indexOf(a.state) - STATES.indexOf(b.state);
    if (by) return by;
    if (oneBot && a.state === "planned") return (a.queue?.position ?? Infinity) - (b.queue?.position ?? Infinity) || b.stateAt - a.stateAt;
    const age = a.state === "needs" || a.state === "review" ? a.stateAt - b.stateAt : b.stateAt - a.stateAt;
    return age || a.taskId.localeCompare(b.taskId);
  };
  const list = (f: Json) => {
    const query = String(f.query ?? "").toLowerCase();
    const matching = [...tasks.values()].filter((t) => listed(t) && (!f.botIds?.length || f.botIds.includes(t.botId)) && (!f.projects?.length || f.projects.includes(t.project)) && (!query || `${t.title}\n${t.request.text}`.toLowerCase().includes(query)));
    const onlyClosed = f.states?.length === 1 && f.states[0] === "closed";
    const counted = matching.filter((t) => onlyClosed || !quiet(t));
    const counts = Object.fromEntries(["planned", "working", "needs", "review", "approved", "closed"].map((s) => [s, counted.filter((t) => t.state === s).length]));
    const picked = (f.taskIds?.length ? matching.filter((t) => f.taskIds.includes(t.taskId)) : counted).filter((t) => !f.states?.length || f.states.includes(t.state));
    const rows = picked.map(row).sort((a, b) => order(a, b, f.botIds?.length === 1));
    const from = Number(f.cursor || 0);
    const limit = f.limit || 200;
    const hosts = [
      { host: "studio", name: "Studio", state: "offline", updatedAt: ago(200), bot: "bot_nova" },
      { host: "mini", name: "Mini", state: "outdated", updatedAt: 0, bot: "bot_echo" },
      ...(MODE === "linked" ? [{ host: "devbox", name: "devbox", state: "online", updatedAt: ago(1), bot: "bot_mira" }] : []),
    ].filter((h) => !f.botIds?.length || f.botIds.includes(h.bot)).map(({ bot: _, ...h }) => h);
    return { type: "bottask.list", rows: f.countOnly ? [] : rows.slice(from, from + limit), counts, hosts: MODE === "nobots" ? [] : hosts, cursor: !f.countOnly && from + limit < rows.length ? String(from + limit) : "" };
  };

  const totals = (t: Json) => {
    const reported = t.runs.filter((r: Json) => r.usage);
    const sum = (k: string) => reported.reduce((n: number, r: Json) => n + (r.usage[k] ?? 0), 0);
    return {
      workedMs: t.runs.reduce((n: number, r: Json) => n + r.workedMs, 0),
      ...(reported.length && { usage: { inputTokens: sum("inputTokens"), outputTokens: sum("outputTokens"), ...(sum("cacheReadTokens") && { cacheReadTokens: sum("cacheReadTokens") }) } }),
      reported: reported.length,
      runs: t.runs.length,
    };
  };
  const get = (t: Json, round?: number) => {
    const h = round ? t.handins.find((h: Json) => h.round === round) : t.handins.at(-1);
    const shown = round || h?.round || t.round;
    return {
      type: "bottask.get", botId: t.botId, taskId: t.taskId, row: row(t), request: t.request, revision: revision(t), runsRevision: runsRevision(t),
      rounds: t.handins.map((h: Json) => ({ round: h.round, handinId: h.id, at: h.at, by: h.by })),
      ...(h && { handin: h }),
      proof: t.proof.filter((p: Json) => p.round === shown),
      ...(t.asks.length && { asks: t.asks.map(({ request: _, ...a }: Json) => a) }),
      runs: t.runs, totals: totals(t),
      ...(t.findings?.length && { findings: t.findings }),
      ...(t.memory && { memory: t.memory }),
      ...(t.latest && { latest: t.latest }),
      lastReply: t.lastReply, skipped: t.skipped,
      ...(t.decision && { decision: t.decision }),
      commentCount: t.comments.length,
      unmerged: t.branches.reduce((n: number, b: Json) => n + unmerged(t, b), 0),
      unmergedBranches: t.branches.map((b: Json) => ({ branch: b.branch, unmerged: unmerged(t, b) })).filter((b: Json) => b.unmerged > 0),
      actions: round && round < t.round ? [] : actions(t),
      copy: t.copy, updatedAt: Math.max(t.stateAt, t.events.at(-1)?.at ?? 0),
    };
  };
  const changes = (t: Json, f: Json) => {
    // "Since you sent it back" keeps the files the last round touched.
    const since = f.scope === "round" && !f.round;
    const branches = t.branches.map((b: Json) => ({
      id: b.id, branch: b.branch, base: since ? b.commits.at(-1)?.sha ?? b.base : b.base, head: b.head, source: f.round ? "saved" : b.source,
      commits: since ? b.commits.slice(0, 1) : b.commits,
      files: b.files.filter((x: Json) => !since || !b.returned || b.returned.includes(x.path)).map(({ path, status, added, removed }: Json) => ({ path, status, added, removed })),
      uncommitted: b.uncommitted,
      ...(b.pr && { pr: b.pr }),
      ...(b.more && { more: true }),
    }));
    const sum = (k: string) => branches.reduce((n: number, b: Json) => n + b.files.reduce((m: number, x: Json) => m + x[k], 0), 0);
    return { type: "bottask.changes", botId: t.botId, taskId: t.taskId, scope: f.scope || "all", rewritten: since && t.taskId === "bt_old", added: sum("added"), removed: sum("removed"), branches, noPr: !!t.handins.at(-1)?.claimedPr && !t.branches.some((b: Json) => b.pr), copy: t.copy };
  };
  const diff = (t: Json, f: Json, id: string) => {
    const b = t.branches.find((b: Json) => b.id === f.branchId);
    const found = b?.files.find((x: Json) => x.path === f.path);
    const lines = f.uncommitted ? b?.hidden?.[f.path] : found?.lines;
    if (!b || b.source === "saved" || !lines) return undefined;
    const language = { ts: "typescript", tsx: "tsx", md: "markdown", json: "json" }[String(f.path).split(".").pop()!] ?? "";
    return {
      type: "bottask.diff", botId: t.botId, taskId: t.taskId, branchId: b.id,
      diff: { type: "git.diff", id, tree: `${store.path}.worktrees/${t.taskId}`, path: f.path, ...(found?.oldPath && { oldPath: found.oldPath }), language, added: lines.filter((l: Json) => l.k === "a").length, removed: lines.filter((l: Json) => l.k === "d").length, ...(found?.binary && { binary: true }), lines },
    };
  };
  // Newest first; the cursor is the id of the oldest entry the page before held.
  const page = (all: Json[], f: Json) => {
    const newest = [...all].sort((a, b) => b.at - a.at);
    const from = f.cursor ? newest.findIndex((e) => e.id === f.cursor) + 1 : 0;
    const items = newest.slice(from, from + (f.limit || 50));
    return { items, cursor: from + items.length < newest.length ? items.at(-1)!.id : "" };
  };
  const attach = (t: Json, fileId: string) => {
    const proof = t.proof.find((p: Json) => p.fileId === fileId);
    const asked = t.request.files.find((x: Json) => x.fileId === fileId);
    if (!proof && !asked) return undefined;
    const name = proof?.name ?? asked.name;
    const data = name.endsWith(".png") ? CART_PNG : uploads.get(fileId)?.data ?? Buffer.from(JSON.stringify({ requests: ["GET /cart", "PUT /cart"] }, null, 2)).toString("base64");
    return { type: "bottask.file", botId: t.botId, taskId: t.taskId, fileId, name, data };
  };
  const mergeProof = (t: Json, f: Json) => {
    const b = t.branches.find((b: Json) => b.id === f.branchId && b.pr);
    if (!b) return undefined;
    const count = (outcome: string) => b.pr.runs.filter((r: Json) => r.outcome === outcome).length;
    const gate = b.pr.state !== "OPEN" ? "done" : b.pr.draft ? "draft" : count("failed") ? "checksFailed" : count("pending") ? "checksRunning" : "ready";
    return {
      type: "bottask.pr", botId: t.botId, taskId: t.taskId, branchId: b.id,
      proof: { commit: b.head, revision: `pr-${b.head}`, type: "bot.proof", id: f.id, botId: t.botId, taskId: t.taskId, tree: `${store.path}.worktrees/${t.taskId}`, pr: { repo: b.pr.repo, number: b.pr.number, title: t.title, url: b.pr.url, base: "main", head: b.branch }, checks: { passed: count("passed"), failed: count("failed"), pending: count("pending") }, gate, mergeable: "MERGEABLE", behind: 0, diff: { additions: b.files.reduce((n: number, x: Json) => n + x.added, 0), deletions: b.files.reduce((n: number, x: Json) => n + x.removed, 0), files: b.files.length }, flags: count("skipped") ? [{ kind: "skipped-test", text: "keeps the cart in a second tab" }] : [] },
    };
  };

  const push = (t: Json | undefined, sections: string[]) => {
    const frame = JSON.stringify({ type: "bottask.changed", botId: t?.botId ?? "", taskId: t?.taskId ?? "", sections });
    for (const ws of watchers) ws.send(frame);
    attention();
  };
  // R25: a bot says in bot.list whether one of its tasks waits on the owner.
  const attention = () => {
    let changed = false;
    const bots = host.bots().map((b) => {
      const mine = [...tasks.values()].filter((t) => t.botId === b.id && listed(t));
      const next = mine.some((t) => t.state === "needs") ? "needs" : mine.some((t) => t.state === "review") ? "review" : undefined;
      changed ||= next !== b.attention;
      return { ...b, attention: next };
    });
    if (!changed) return;
    host.setBots(bots);
    for (const ws of watchers) host.botLists(ws);
  };
  // FIXTURE_BOT_TASKS_PUSH: what another actor does to a task while it is open.
  const elsewhere = (t: Json, what: string) => {
    if (!tasks.has(t.taskId)) return;
    if (what === "handin") {
      t.round += 1;
      move(t, "review");
      handin(t, t.round, 0, "I handed in again while you were reading.");
    } else if (what === "commit") {
      const b = t.branches[0];
      if (b) {
        b.head = "c0ffee1";
        b.commits.unshift({ sha: "c0ffee1", parents: [b.commits[0]?.sha ?? b.base], author: botName(t.botId), at: Math.floor(Date.now() / 1000), subject: "Handle the empty cart" });
      }
      t.changedSince = t.state === "review";
    } else if (what === "rerun") {
      const r = t.runs.find((r: Json) => ["working", "asking"].includes(r.state));
      if (r) {
        Object.assign(r, { state: "done", endedAt: Date.now(), workedMs: r.workedMs + Date.now() - r.startedAt });
        run(t, { name: r.name, branch: r.branch, startedAt: Date.now() });
      }
    } else if (what === "copy") Object.assign(t, { host: "studio", copy: true });
    else if (what === "back") Object.assign(t, { host: "", copy: false });
    else if (what === "delete") goneAt.add(t.taskId);
    else if (what === "approve") {
      move(t, "approved");
      t.decision = { kind: "approve", round: t.round, at: Date.now() };
      event(t, "approved", "Approved", by("owner", "You"));
    }
    push(t, ["list", "get", "activity", "changes"]);
  };
  const move = (t: Json, state: string, reason = "", reasonText = "") => {
    Object.assign(t, { state, reason, reasonText, stateAt: Date.now() });
    if (state !== "review") t.changedSince = false;
  };
  const stopRuns = (t: Json, state: string) => {
    for (const r of t.runs) if (r.state === "working" || r.state === "asking") Object.assign(r, { state, endedAt: Date.now(), workedMs: r.workedMs + Date.now() - r.startedAt });
    for (const a of t.asks.splice(0)) for (const ws of watchers) ws.send(JSON.stringify({ type: "permission.resolved", requestId: a.requestId, decision: "deny" }));
  };
  const submit = (t: Json) => {
    if (t.state !== "working") return;
    const r = t.runs.at(-1);
    if (r) Object.assign(r, { state: "done", endedAt: Date.now(), workedMs: Date.now() - r.startedAt, report: "Done." });
    handin(t, t.round, 0, t.round > 1 ? "I made the changes you asked for and ran the checks again." : `Done: ${t.title.toLowerCase()}.`);
    move(t, "review");
    push(t, ["list", "get", "activity", "changes"]);
    pump(t.botId);
  };
  const begin = (t: Json, name = t.title) => {
    move(t, "working", "running");
    const r = run(t, { name, startedAt: Date.now() });
    event(t, "started", `Started ${name}`, { ...by("bot", botName(t.botId)), runId: r.id });
    t.latest = { text: "Reading the code", at: Date.now() };
    event(t, "step", "Reading the code", { ...by("worker", r.name), runId: r.id });
    if (HANDIN) setTimeout(() => submit(t), HANDIN);
  };
  // R3: one bot's queue starts its next task when fewer than tasksAtOnce are working.
  const pump = (botId: string) => {
    const bot = botOf(botId);
    if (!bot || bot.paused) return;
    for (const t of queued(botId).filter((t) => t.reason === "queued")) {
      if ([...tasks.values()].filter((t) => t.botId === botId && t.state === "working").length >= ((bot.tasksAtOnce as number) || 1)) return;
      begin(t);
      push(t, ["list", "get", "activity"]);
    }
  };
  const newRound = (t: Json, text: string, notes: Json[]) => {
    t.comments.push({ id: next("cm"), round: t.round, kind: "sendback", author: "owner", name: "You", at: Date.now(), text, ...(notes.length && { notes }) });
    t.decision = { kind: "sendback", round: t.round, at: Date.now() };
    t.round += 1;
    event(t, "sent_back", text || `${notes.length} line notes`, by("owner", "You"));
    if (botOf(t.botId)?.paused) Object.assign(t, { origin: "owner", order: 0 }), move(t, "planned", "paused");
    else begin(t, "Address your notes");
  };

  type Refusal = { code: string; message: string };
  const refuse = (code: string, message: string): Refusal => ({ code, message });
  const change = (verb: string, f: Json): Json | Refusal => {
    if (verb === "create") {
      const bot = botOf(f.botId);
      if (!bot) return refuse("unknown_bot", "That bot was deleted.");
      const text = String(f.text ?? "").trim();
      if (!text) return refuse("invalid_request", "Describe the task.");
      const repo = f.project === studio.path ? studio : store;
      const t = task(f.botId, next("bt"), text.split("\n")[0].slice(0, 120), "planned", bot.paused ? "paused" : "queued", 0, {
        createdAt: Date.now(), stateAt: Date.now(), project: repo.id, projectName: repo.name, origin: f.suggestionId ? "suggestion" : "owner",
        request: { text, criteria: criteria(...(f.criteria ?? [])), files: (f.fileIds ?? []).map((id: string) => ({ fileId: id, name: uploads.get(id)?.name ?? id, path: `/home/dev/.zoes/bot-files/${f.botId}/${id}` })) },
      });
      pump(f.botId);
      return t;
    }
    const t = tasks.get(f.taskId);
    if (!t || t.botId !== f.botId || !listed(t)) return refuse("not_found", "This task was deleted.");
    if (t.copy) return refuse("unavailable", "Studio is offline.");
    if (REFUSE === "conflict") return refuse("conflict", "This task’s state doesn’t allow that now.");
    if (REFUSE === "unavailable") return refuse("unavailable", `${botName(t.botId)}’s computer is offline.`);
    // Each task's first change finds that the bot handed in again meanwhile.
    if (REFUSE === "stale" && !staled.has(t.taskId)) {
      staled.add(t.taskId);
      const b = t.branches[0];
      if (b) {
        b.head = "f00dfee";
        b.commits.unshift({ sha: "f00dfee", parents: [b.commits[0]?.sha ?? b.base], author: botName(t.botId), at: Math.floor(Date.now() / 1000), subject: "Handle the empty cart" });
      }
      t.round += 1;
      handin(t, t.round, 0, "I also handled the empty cart while you were reading.");
      push(t, ["list", "get", "activity", "changes"]);
      return refuse("stale", "This task changed since you opened it.");
    }
    if ((["approve", "sendback", "merge"].includes(verb) || (["stop", "close"].includes(verb) && f.revision)) && f.revision !== revision(t)) return refuse("stale", "This task changed since you opened it.");
    if (["stop", "close"].includes(verb) && f.runsRevision && f.runsRevision !== runsRevision(t)) return refuse("stale", "This task changed since you opened it.");
    if (!actions(t).includes(verb)) return refuse("conflict", "This task’s state doesn’t allow that now.");
    switch (verb) {
      case "start":
        begin(t);
        break;
      case "move": {
        const q = queued(t.botId).filter((x) => x !== t);
        const at = f.before ? q.findIndex((x) => x.taskId === f.before) : q.length;
        if (at < 0) return refuse("invalid_request", "That task isn’t in the queue.");
        q.splice(at, 0, t);
        q.forEach((x, i) => (x.order = i + 1));
        for (const x of q) if (x !== t) push(x, ["list"]);
        break;
      }
      case "approve":
        move(t, "approved");
        t.decision = { kind: "approve", round: t.round, at: Date.now() };
        event(t, "approved", "Approved", by("owner", "You"));
        break;
      case "sendback":
        if (!String(f.text ?? "").trim() && !f.notes?.length) return refuse("invalid_request", "Say what should change.");
        newRound(t, String(f.text ?? "").trim(), f.notes ?? []);
        break;
      case "comment": {
        const text = String(f.text ?? "").trim();
        if (!text) return refuse("invalid_request", "A comment needs text.");
        t.comments.push({ id: f.requestId, round: t.round, kind: "comment", author: "owner", name: "You", at: Date.now(), text });
        event(t, "commented", text, by("owner", "You"));
        setTimeout(() => {
          t.comments.push({ id: next("cm"), round: t.round, kind: "reply", author: t.botId, name: botName(t.botId), at: Date.now(), text: "Got it. I’ll keep that in mind." });
          event(t, "commented", "Got it. I’ll keep that in mind.", by("bot", botName(t.botId)));
          push(t, ["get", "comments", "activity"]);
        }, 2_000);
        break;
      }
      case "stop":
        stopRuns(t, "stopped");
        move(t, "needs", "stopped");
        t.decision = { kind: "stop", round: t.round, at: Date.now() };
        event(t, "stopped", "Stopped", by("owner", "You"));
        break;
      case "close":
        stopRuns(t, "stopped");
        move(t, "closed", "owner");
        t.decision = { kind: "close", round: t.round, at: Date.now() };
        event(t, "closed", "Closed", by("owner", "You"));
        break;
      case "reopen":
        move(t, t.handins.length ? "review" : "needs", t.handins.length ? "" : "reopened");
        t.decision = { kind: "reopen", round: t.round, at: Date.now() };
        event(t, "reopened", "Reopened", by("owner", "You"));
        break;
      case "retry":
        event(t, "started", "Retried", by("owner", "You"));
        begin(t);
        break;
      case "delete":
        tasks.delete(t.taskId);
        break;
      case "review": {
        const b = t.branches.find((b: Json) => b.id === f.branchId);
        if (!b) return refuse("invalid_request", "That branch isn’t part of this task.");
        const r = run(t, { kind: "review", name: "Second opinion", agent: f.agent, startedAt: Date.now() });
        event(t, "started", "Started a second opinion", { ...by("owner", "You"), runId: r.id });
        setTimeout(() => {
          Object.assign(r, { state: "done", endedAt: Date.now(), workedMs: Date.now() - r.startedAt, report: "1 finding." });
          t.findings = [...(t.findings ?? []), { id: next("bf"), runId: r.id, agent: f.agent, branchId: b.id, path: b.files[0]?.path ?? "", line: 14, side: "new", text: "This drops the coupon when the saved cart is empty.", outdated: false }];
          push(t, ["get", "activity"]);
        }, HANDIN || 3_000);
        break;
      }
      case "merge": {
        const b = t.branches.find((b: Json) => b.id === f.branchId);
        if (!b?.pr || b.pr.number !== f.number || f.proofRevision !== `pr-${b.head}`) return refuse("stale", "The pull request changed since you opened it.");
        b.pr.state = "MERGED";
        if (t.state === "review") {
          move(t, "approved");
          t.decision = { kind: "merge", round: t.round, at: Date.now() };
        }
        event(t, "merged", `Merged #${b.pr.number}`, by("owner", "You"));
        break;
      }
    }
    return t;
  };

  const starters = [
    { key: "bug-fixer", name: "Bug fixer", purpose: "Reproduce bugs, fix the cause and add a regression test." },
    { key: "ci-watcher", name: "CI watcher", purpose: "Find failing checks, explain the cause and suggest a fix.", schedule: "Every hour" },
    { key: "reviewer", name: "Reviewer", purpose: "Review changes for bugs and missing tests. Cite files and lines." },
    { key: "dependency-updater", name: "Dependency updater", purpose: "Check for dependency updates and test compatible upgrades.", schedule: "Mondays at 09:00" },
    { key: "docs-keeper", name: "Docs keeper", purpose: "Find outdated instructions and update them against the code.", schedule: "Fridays at 09:00" },
    { key: "release-notes", name: "Release notes", purpose: "Summarize changes since the last release for people using the app." },
  ];

  const setup = () => {
    const bot = (id: string, name: string, avatar: string, repo: { path: string }, extra: Json = {}) => ({ id, name, project: repo.path, projects: [repo.path], access: "full", avatar, terminalId: `${id}-home`, createdAt: ago(60 * 24 * 30), ...extra });
    host.setBots(MODE === "nobots" ? [] : [
      bot("bot_mira", "Mira", "mascot:glasses:violet", store, { ...(MODE === "linked" && { terminalId: undefined, host: "devbox" }), job: "Fixes bugs in the store", tasksAtOnce: 2, projects: [store.path, studio.path], allow: ["npm test*"], folders: ["src/**"], connectors: ["linear"] }),
      bot("bot_pip", "Pip", "mascot:headphones:orange", store, { job: "Looks after orders and receipts" }),
      bot("bot_atlas", "Atlas", "mascot:sprout:mint", studio, { job: "Keeps builds and tests healthy", newWork: "ask" }),
      bot("bot_sage", "Sage", "mascot:none:ink", studio, { paused: true }),
      bot("bot_nova", "Nova", "mascot:band:cream", store, { terminalId: undefined, host: "studio", hostError: "Couldn't reach Studio" }),
      bot("bot_echo", "Echo", "mascot:feather:blue", store, { terminalId: undefined, host: "mini" }),
    ]);
    if (MODE === "nobots") return;
    for (const id of ["bot_mira", "bot_pip", "bot_atlas", "bot_sage"]) host.session({ id: `${id}-home`, title: botName(id), status: "idle", provider: "claude", botId: id }, true);
    if (MODE === "empty") return;
    seed();
    if (MODE === "linked") for (const t of tasks.values()) if (t.botId === "bot_mira") Object.assign(t, { host: "devbox", copy: false });
    if (MODE === "calm") for (const t of [...tasks.values()]) if (t.state === "needs" || t.state === "review") tasks.delete(t.taskId);
    // R24: each bot's Home chat holds one card per task it started, in every state, and one whose task was deleted.
    // A task that asks has a card per worker: pocketd keeps a delegation working while its worker asks.
    const carded = { bot_mira: ["bt_cart", "bt_handing", "bt_proposal", "bt_docs", "bt_wontfix", "bt_failed", "bt_before"], bot_pip: ["bt_guest", "bt_email"], bot_atlas: ["bt_ci", "bt_perm", "bt_build", "bt_quiet", "bt_deleted"] };
    for (const [botId, ids] of Object.entries(carded)) {
      const cards = ids.flatMap((id, i) => {
        const t = tasks.get(id);
        const title = t?.title ?? "Clean up the sample data";
        return ((t?.asks.length ? t.runs : [t?.runs[0]]) as (Json | undefined)[]).map((r, n) => {
          const asked = t?.asks.find((a: Json) => a.agentId === r?.sessionId);
          const status = asked || t?.state === "working" ? "working" : "completed";
          const question = asked?.kind === "question" ? { question: asked.request.detail.input.questions[0].question } : {};
          return { taskId: n ? `${id}-card-${n + 1}` : `${id}-card`, parentId: `${botId}-home`, childId: r?.sessionId ?? `${id}-gone`, title: n ? r!.name : title, agent: "claude", status, summary: t ? preview(t) : "", botTask: id, createdAt: ago(200 - i), ...question, ...(id === "bt_before" && { goal: { id: "goal_before", text: "Time the checkout build", owner: "bot_mira", state: "open", retries: 0, attempts: 0, criteria: [{ text: "The slow step is named", status: "unchecked" }] } }) };
        });
      });
      // A hand-off with a goal and no task, as pocketd kept them before tasks.
      if (botId === "bot_mira")
        cards.push({ taskId: "mira-handoff-card", parentId: "bot_mira-home", childId: "bot_atlas-home", title: "Find why the build got slow", agent: "claude", status: "working", summary: "", createdAt: ago(3 * 24 * 60), goal: { id: "goal_old", text: "Find why the build got slow", owner: "bot_atlas", state: "open", retries: 0, attempts: 0, criteria: [{ text: "The slow step is named", status: "unchecked" }] } } as unknown as (typeof cards)[number]);
      host.delegations(`${botId}-home`, cards);
      host.timeline(`${botId}-home`, [
        { id: `${botId}-u`, kind: "user", text: "What are you working on?" },
        { id: `${botId}-a`, kind: "assistant", text: "Here is where each task stands." },
        ...cards.filter((c) => c.taskId.endsWith("-card")).map((c) => ({ id: `${c.taskId}-d`, kind: "delivery", taskIds: [c.taskId], childIds: [c.childId], titles: [c.title], agents: ["claude"], outcome: "done" })),
        { id: `${botId}-r`, kind: "result", ok: true, durationMs: 4_000 },
      ]);
    }
    attention();
    if (LIVE) {
      let n = 0;
      setInterval(() => {
        const t = tasks.get("bt_ci");
        if (t?.state !== "working") return;
        const text = ["Rerunning the upload suite", "Isolating upload.spec.ts", "Ran npm test -- upload", "Comparing the two failures"][++n % 4];
        t.latest = { text, at: Date.now() };
        event(t, "step", text, { ...by("worker", t.runs[0].name), runId: t.runs[0].id });
        push(t, ["list", "get", "activity"]);
      }, LIVE);
    }
  };
  setup();

  return {
    /** Open questions and permissions reach a client on hello, as pocketd sends them. */
    hello(ws: Ws) {
      for (const t of tasks.values()) for (const a of t.asks) ws.send(JSON.stringify({ type: "permission.request", request: a.request }));
    },
    resolved(requestId: string) {
      const t = [...tasks.values()].find((t) => t.asks.some((a: Json) => a.requestId === requestId));
      if (!t) return;
      const [a] = t.asks.splice(t.asks.findIndex((a: Json) => a.requestId === requestId), 1);
      const r = t.runs.find((r: Json) => r.sessionId === a.agentId);
      if (r) r.state = "working";
      host.session({ id: a.agentId, status: "working" }, false);
      event(t, "answered", "Answered", { ...by("owner", "You"), requestId });
      if (t.asks.length) Object.assign(t, { reason: t.asks[0].kind, reasonText: t.asks[0].request.detail.command ?? t.asks[0].request.detail.input.questions[0].question });
      else {
        move(t, "working", "running");
        if (HANDIN) setTimeout(() => submit(t), HANDIN);
      }
      push(t, ["list", "get", "activity"]);
    },
    /** A pause, a resume or a new limit from bot.update. */
    botsChanged() {
      for (const t of tasks.values()) {
        if (t.state === "working") push(t, ["list", "get"]);
        if (t.state !== "planned" || t.reason === "start") continue;
        const reason = botOf(t.botId)?.paused ? "paused" : "queued";
        if (t.reason !== reason) Object.assign(t, { reason }), push(t, ["list", "get"]);
      }
      for (const b of host.bots()) pump(b.id as string);
    },
    verb(ws: Ws, f: Json): boolean {
      if (f.type === "bot.attachment.put") {
        const file = uploads.get(f.fileId) ?? { name: f.name, data: "" };
        uploads.set(f.fileId, { name: file.name, data: Buffer.concat([Buffer.from(file.data, "base64"), Buffer.from(f.data ?? "", "base64")]).toString("base64") });
        if (!uploadReply(ws, f)) uploads.delete(f.fileId);
        return true;
      }
      if (f.type !== "bot.starters" && !String(f.type).startsWith("bottask.")) return false;
      const verb = f.type === "bot.starters" ? "starters" : String(f.type).slice("bottask.".length);
      const read = READS.includes(verb) || verb === "starters";
      const send = (reply: Json) => {
        const frame = JSON.stringify({ ...reply, id: f.id });
        if (SLOW) setTimeout(() => ws.send(frame), SLOW);
        else ws.send(frame);
      };
      const error = (code: string, message: string) => (send({ type: "error", code, message }), true);
      if (FAIL.includes(verb) || (!read && FAIL.includes("change"))) return error("internal", `Couldn’t ${verb === "list" ? "load tasks" : read ? "load this" : "save that"}: the database is busy.`);
      if (verb === "starters") return setTimeout(() => send({ type: "bot.starters", starters }), STARTERS_MS), true;
      // FIXTURE_BOT_TASKS_REFUSE_CARD=1: the first read of single rows, which a chat card makes, is refused.
      if (verb === "list" && env.FIXTURE_BOT_TASKS_REFUSE_CARD && f.taskIds?.length && !cardRefused) {
        cardRefused = true;
        return error("unavailable", "Couldn’t load this task.");
      }
      if (verb === "list") {
        if (f.unwatch) watchers.delete(ws);
        else watchers.add(ws);
        return send(list(f)), true;
      }
      if (read) {
        const t = tasks.get(f.taskId);
        if (!t || t.botId !== f.botId || !listed(t)) return error("not_found", "This task was deleted.");
        // FIXTURE_BOT_TASKS_GONE: another client deletes the task a moment after it is first opened.
        if (t.taskId === GONE && verb === "get") setTimeout(() => (goneAt.add(t.taskId), push(t, ["list", "get"])), 1_500);
        if (verb === "get") {
          for (const p of PUSH.filter((p) => p[1] === t.taskId)) {
            PUSH.splice(PUSH.indexOf(p), 1);
            setTimeout(() => elsewhere(t, p[0]), Number(p[2] ?? 0));
          }
          return send(get(t, f.round)), true;
        }
        if (t.copy && (verb === "diff" || verb === "file")) return error("unavailable", "Studio is offline.");
        if (verb === "changes") return send(changes(t, f)), true;
        if (verb === "activity") {
          const { items, cursor } = page(t.events, f);
          return send({ type: "bottask.activity", botId: t.botId, taskId: t.taskId, cursor, events: items }), true;
        }
        if (verb === "comments") {
          const { items, cursor } = page(t.comments, f);
          return send({ type: "bottask.comments", botId: t.botId, taskId: t.taskId, cursor, comments: items }), true;
        }
        const reply = verb === "diff" ? diff(t, f, f.id) : verb === "file" ? attach(t, f.fileId) : mergeProof(t, f);
        return reply ? (send(reply), true) : error("not_found", verb === "diff" ? "The diff is no longer available." : "That isn’t here anymore.");
      }
      const key = `${f.botId}:${f.requestId}`;
      const hash = JSON.stringify({ ...f, id: "" });
      const seen = requests.get(key);
      if (seen) return seen.hash === hash ? (send(seen.reply), true) : error("invalid_request", "That request id was used for something else.");
      const result = change(verb, f);
      if ("code" in result) return error((result as Refusal).code, (result as Refusal).message);
      const t = result as Json;
      const reply = { type: "bottask.done", botId: t.botId, taskId: t.taskId, ...(verb !== "delete" && { row: row(t) }) };
      requests.set(key, { hash, reply });
      send(reply);
      push(t, verb === "delete" ? ["list", "get"] : ["list", "get", "activity", "comments", "changes"]);
      if (verb !== "create") pump(t.botId);
      return true;
    },
  };
}
