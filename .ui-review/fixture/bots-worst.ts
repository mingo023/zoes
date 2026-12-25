// FIXTURE_BOTS=worst: the bots of ./bots.ts with the longest, shortest and oddest values people and agents really write.

const said = (id: string, kind: string, text: string) => ({ id, kind, text });
const LONG_TITLE = "Investigate why the nightly Benachrichtigungseinstellungen migration on app-android deletes the notification preferences of people who signed in with two accounts";
const URL = "https://example.com/workspaces/acme/projects/q3-launch/docs/9f8e7d6c5b4a4c3d8e2f1a0b9c8d7e6f?tab=comments&filter=unresolved&assignee=bartholomew.fitzgerald@northwind-industries-holdings.example.com";
const PATH = "packages/desktop/crates/pocket/src/notifications/preferences/migrations/2026_12_24_backfill_notification_preferences_for_linked_accounts.rs";

const LONG_COMMAND = `for host in $(cat hosts.txt); do ssh "$host" 'docker compose -f /srv/app/docker-compose.production.yml exec -T web bin/rails runner "NotificationPreference.where(account_id: Account.linked.select(:id)).find_each { |p| p.update!(digest: true) }"'; done
${Array.from({ length: 40 }, (_, i) => `psql "$DATABASE_URL" -c "UPDATE notification_preferences SET digest = true WHERE account_id = ${1000 + i};"`).join("\n")}`;

const PASTED = `Here is the whole log, tell me what you see:\n\n${Array.from({ length: 70 }, (_, i) => `2026-12-24T03:${String(i % 60).padStart(2, "0")}:12.418Z ERROR [worker-${i % 4}] NotificationPreferenceBackfillJob failed: PG::UniqueViolation: duplicate key value violates unique constraint "index_notification_preferences_on_account_id"`).join("\n")}`;

const REPORT = `# Kết quả kiểm tra đêm qua

Cả ba bảng đều sai ở cùng một chỗ. Đặng Thị Ngọc Hân đã báo lỗi này hôm thứ Ba, và 王秀英 gặp lại sáng nay.

| Table | Rows before | Rows after | Lost | Owner | What to do about it |
| --- | ---: | ---: | ---: | --- | --- |
| \`notification_preferences\` | 12,345,678 | 12,221,004 | 124,674 | bartholomew.fitzgerald@northwind-industries-holdings.example.com | Restore from the 02:00 snapshot, then run the backfill again |
| \`linked_accounts\` | 1 | 0 | 1 | Jo | Nothing |
| \`digests\` | 0 | 0 | 0 | | |

## Where it starts

1. The job reads \`${PATH}\`
2. It writes one row for each account, so the second account of the same person overwrites the first:
   - when both are signed in
     - and the older one has no preferences of its own
3. Nothing checks how many rows are left

\`\`\`rust
fn backfill(connection: &mut PgConnection, accounts: &[Account], defaults: &NotificationPreferences, dry_run: bool) -> Result<BackfillReport, BackfillError> {
    let mut report = BackfillReport::default();
    for account in accounts.iter().filter(|a| a.linked_to.is_some() && a.deleted_at.is_none() && !a.preferences.contains_key("digest")) {
        report.rows += upsert(connection, account.id, defaults)?;
    }
    Ok(report)
}
\`\`\`

> Quoted from the runbook: never run this by hand on the primary.

See ${URL} and <script>alert(1)</script> &amp; **not bold\\*\\***.

![a chart that no longer exists](https://example.com/missing.png)`;

const agent = (id: string, title: string, rest = {}) => ({ id, botId: "b1", title, provider: "claude", repo: "app-android", branch: `fix/${id}`, status: "idle", ago: 5, items: [said("1", "user", title)], ...rest });
export const AGENTS = [
  { id: "scout", botId: "b1", title: "Bot", provider: "claude", model: "opus", repo: "", status: "running", ago: 0, items: [said("s1", "user", "Go")] },
  agent("w-long", LONG_TITLE, { branch: "fix/investigate-nightly-notification-preferences-migration-for-people-with-linked-accounts", status: "running", ago: 1, diff: [[PATH, 12345, 6789]] }),
  agent("w-command", "Run the backfill", { ago: 2, waiting: "command" }),
  agent("w-questions", "Q", { ago: 3, waiting: "question" }),
  agent("w-failed", "🦊 <script>alert(1)</script> & **bold**", { ago: 700_000, failed: true }),
  agent("w-idle", "Đặng Thị Ngọc Hân: kiểm tra lại toàn bộ phần thông báo và cài đặt quyền riêng tư", { ago: 60 * 24 * 40 }),
  { id: "jo", botId: "b2", title: "J", provider: "codex", repo: "", status: "idle", ago: 1_600_000, items: [said("j1", "user", "?")] },
  { id: "jo-one", botId: "b2", title: "One", provider: "codex", repo: "app-android", branch: "one", status: "running", ago: 1, items: [said("o1", "user", "One")] },
  { id: "none", botId: "b3", title: "", provider: "claude", repo: "", status: "idle", ago: 0, items: [] },
];

const options = (all: [string, string][]) => all.map(([label, description]) => ({ label, description }));
const LETTERS = Array.from({ length: 8 }, (_, i) => [`Option ${i + 1}`, i % 2 ? "" : "Short"] as [string, string]);
export const ASKS: Record<string, any> = {
  "w-command": { requestId: "ask-w-command", agentId: "w-command", toolName: "Bash", detail: { kind: "shell", command: LONG_COMMAND }, options: [{ id: "always", label: "Always allow commands that start with for host in $(cat hosts.txt); do ssh" }, { id: "folder", label: "Always allow in this folder" }], feedback: true },
  "w-questions": {
    requestId: "ask-w-questions", agentId: "w-questions", toolName: "AskUserQuestion",
    detail: { kind: "other", name: "AskUserQuestion", input: { questions: [
      { question: `The backfill for ${PATH} would touch 12,345,678 rows on the primary. Should I run it tonight in one go, split it over the week, or wait until the people who own the linked accounts have agreed to it in writing?`, header: "", multiSelect: false, options: options([["Split it over the week, starting with the accounts nobody has signed in to since 2024", `Slower, and each night can be undone on its own. The plan is at ${URL}`], ["Tonight", ""], ["W", "Wait"]]) },
      { question: "Which of these?", header: "", multiSelect: true, options: options(LETTERS) },
    ] } },
  },
};

/** By the bot's or the thread's id, oldest first; `ago` is minutes. */
export const CHATS: Record<string, any[]> = {
  b1: [
    { from: "automation", ago: 60 * 24 * 400, title: `Every weekday at 09:00: ${LONG_TITLE}` },
    { from: "bot", ago: 60 * 24 * 400 - 1, text: "k" },
    { from: "user", ago: 60 * 24 * 12, text: PASTED },
    { from: "bot", ago: 60 * 24 * 12 - 1, steps: 1284, text: REPORT },
    { from: "user", ago: 300, text: URL },
    { from: "user", ago: 300, text: "?" },
    { from: "bot", ago: 299, kind: "threads", threadIds: ["wt-long", "wt-command", "wt-questions", "wt-failed", "wt-idle", "wt-lost", "wt-blank"] },
    { from: "user", ago: 200, text: "Dòng một\nDòng hai\n\n\n  - ế ộ ữ ẫ ỗ Ạ\n\tnotification_preferences_for_linked_accounts_backfill_report_final_v12_approved_by_legal.csv" },
    { from: "bot", ago: 199, kind: "passed", threadIds: ["wt-long"], text: REPORT },
    { from: "bot", ago: 198, kind: "passed", threadIds: ["wt-gone"], text: "k" },
    { from: "bot", ago: 149, steps: 1, text: `Done: \`${PATH}\`` },
    { from: "bot", ago: 147, text: "Three more are in." },
    { from: "bot", ago: 100, kind: "ended", threadIds: ["wt-lost"], threadId: "wt-lost", main: true, error: `fatal: could not create work tree dir '/Users/dana/.zoes/worktrees/app-android/${"investigate-nightly-notification-preferences-".repeat(3)}': No space left on device` },
  ],
  "wt-long": [{ from: "main", ago: 299, text: REPORT }, { from: "thread", ago: 250, threadIds: ["wt-idle"], text: PATH }, { from: "bot", ago: 150, steps: 1, told: true, main: true, text: PASTED }],
  "wt-command": [{ from: "main", ago: 299, text: "Run it" }, { from: "bot", ago: 2, kind: "ask", main: true, ask: ASKS["w-command"] }],
  "wt-questions": [{ from: "main", ago: 299, text: "Q" }, { from: "bot", ago: 3, kind: "ask", main: true, ask: ASKS["w-questions"] }],
  // Three answers in a row, one of them a deleted thread's.
  "wt-failed": [{ from: "main", ago: 299, text: "🦊 <script>alert(1)</script> & **bold**" }, { from: "bot", ago: 148, told: true, main: true, text: "<script>alert(1)</script>" }],
  "wt-idle": [{ from: "main", ago: 299, text: PATH }, { from: "bot", ago: 148, told: true, main: true, text: REPORT }],
  "wt-gone": [{ from: "bot", ago: 148, told: true, main: true, text: "k" }],
  b2: [{ from: "user", ago: 1_600_000, text: "?" }, { from: "bot", ago: 1_600_000, text: "## **Yes**\n\nIt is." }],
};

const thread = (id: string, agentId: string, title: string, rest = {}) => ({ id, botId: "b1", agentId, title, ago: 299, ...rest });
export const THREADS = [
  thread("wt-long", "w-long", LONG_TITLE),
  thread("wt-command", "w-command", "Run the backfill"),
  thread("wt-questions", "w-questions", "Q"),
  thread("wt-failed", "w-failed", "🦊 <script>alert(1)</script> & **bold**"),
  thread("wt-idle", "w-idle", "Đặng Thị Ngọc Hân: kiểm tra lại toàn bộ phần thông báo và cài đặt quyền riêng tư"),
  thread("wt-lost", "", "W".repeat(1) + "orktree could not be made", { error: `fatal: could not create work tree dir '/Users/dana/.zoes/worktrees/app-android/${"investigate-nightly-notification-preferences-".repeat(3)}': No space left on device` }),
  // No title yet, and no session to take one from.
  thread("wt-blank", "", ""),
  { ...thread("wt-one", "jo-one", "One"), botId: "b2" },
  // FIXTURE_THREADS=n adds n finished ones: a year of a busy bot.
  ...Array.from({ length: Number(process.env.FIXTURE_THREADS ?? 0) }, (_, i) => thread(`wt-old-${i}`, "", `Bug report ${i + 1000}`, { done: true, ago: 400 + i * 60 })),
];

export const BOTS = [
  { id: "b1", name: "Aleksandra Wiśniewska-Kowalczyk's bug triage and nightly migrations bot", project: "", provider: "claude", model: "opus", effort: "high", access: "auto", agentId: "scout", notifyNeeds: true, notifyDone: true },
  { id: "b2", name: "J", provider: "codex", model: "gpt-6-astra-900k-preview-2026-12-24", access: "ask", agentId: "jo" },
  { id: "b3", name: "Đặng Thị Ngọc Hân", provider: "claude", access: "auto", agentId: "none" },
];

export const MEMORY = {
  b1: {
    soul: `${REPORT}\n\n${REPORT}`,
    lines: [
      { id: "m1", text: `The migration is in ${PATH} and the plan at ${URL}`, by: "user", agentId: "scout", at: Date.now() - 60_000 },
      { id: "m2", text: "k", by: "bot", agentId: "w-long", at: Date.now() - 26 * 3_600_000 },
      ...Array.from({ length: 60 }, (_, i) => ({ id: `n${i}`, text: `Lesson ${i + 1}: never run the backfill on the primary`, by: "bot", at: Date.now() - i * 86_400_000 })),
    ],
  },
};

export const AUTOMATIONS = [
  { id: "ba1", botId: "b1", name: LONG_TITLE, prompt: PASTED, provider: "claude", folder: "", schedule: { kind: "days", days: [1, 3, 5, 6], time: "09:00" }, enabled: true, nextRunAt: Date.now() + 3_600_000 },
  { id: "ba2", botId: "b1", name: "x", prompt: "x", provider: "claude", folder: "", schedule: { kind: "interval", everyMin: 60 }, enabled: false, nextRunAt: 0 },
];
