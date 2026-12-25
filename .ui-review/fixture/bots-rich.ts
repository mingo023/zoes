// FIXTURE_BOTS=rich: the bots of ./bots.ts whose messages hold links, quotes, code, tables and diagrams, and one bot with no threads.
// Their thread and pull requests are the default ones' "Dark mode flickers at launch" (#412, open) and "Share sheet loses the image" (#398, merged).

const said = (id: string, kind: string, text: string) => ({ id, kind, text });
const agent = (id: string, botId: string, title: string, rest = {}) => ({ id, botId, title, provider: "claude", model: "opus", repo: "", status: "idle", ago: 2, items: [said("1", "user", title)], ...rest });
export const AGENTS = [
  agent("quill", "b1", "Quill"), agent("patch", "b2", "Patch"), agent("broom", "b3", "Broom"),
  agent("dark-flicker", "b1", "Dark mode flickers at launch", { repo: "app-android", branch: "fix/dark-flicker" }),
  agent("share-sheet", "b1", "Share sheet loses the image", { repo: "app-android", branch: "fix/share-image" }),
];

const pr = (n: number) => `[#${n}](https://github.com/acme/app-android/pull/${n})`;
const SEQUENCE = "```mermaid\nsequenceDiagram\n  Agent->>Daemon: hook\n  Daemon->>Relay: push\n  Relay->>Phone: notify\n  Phone-->>Daemon: received\n```";
const FLOW = "```mermaid\nflowchart LR\n  A[Agent stops] --> B[Hook sent] --> C[Hook stored] --> D[Reply sent] --> E[Pushed] --> F[Phone wakes] --> G[Phone replies] --> H[Hook cleared]\n```";
const TWICE = `Drawn once:\n\n${FLOW}`;

/** By the bot's or the thread's id, oldest first; `ago` is minutes. */
export const CHATS: Record<string, any[]> = {
  b1: [
    { from: "user", ago: 30, text: "Which pull requests are in 2.4? The notes go here on Friday: https://github.com/acme/app-android/releases/tag/v2.4.0" },
    { from: "bot", ago: 29, steps: 6, text: `15 pull requests since 2.3. Thirteen are in, two are still open.\n\n## What people will notice\n\n- ${pr(398)} A shared note keeps its image\n- ${pr(384)} A long diff opens in a tenth of a second\n  - It was half a second in 2.3\n  - Measured on 1,137 files\n- ${pr(412)} The colours are right from the first frame, waiting for one check\n\n## Fixes\n\n- ${pr(386)} The terminal keeps its place after \`cmd-d\`\n- ${pr(393)} and ${pr(395)} Uploads no longer stop at 99%\n\nThe other seven change nothing you can see. They are in [the full list](https://github.com/acme/app-android/compare/v2.3.0...v2.4.0).` },
    { from: "bot", ago: 28, kind: "threads", threadIds: ["bt-dark"] },
    { from: "user", ago: 20, text: "> The colours are right from the first frame, waiting for one check\nLeave that one out. Does `v2.4.0` still ship on Friday without it?" },
    { from: "bot", ago: 19, text: `> Does v2.4.0 still ship on Friday without it?\n\nYes, nothing else depends on it. Before Friday:\n\n- [x] Take the colours out of the notes\n- [x] Update the [changelog page](https://zoes.dev/changelog)\n- [ ] Merge ${pr(412)}` },
  ],
  "bt-dark": [
    { from: "main", ago: 25, text: "The colours flicker at launch. The report is [the one about colours that flicker at launch](https://github.com/acme/app-android/issues/1182), and the trace https://perfetto.example.com/traces/app-android/launch/cold" },
    { from: "bot", ago: 24, text: "I am reading it." },
  ],
  b2: [
    { from: "user", ago: 60, text: "Why did main go red?" },
    { from: "bot", ago: 59, text: "Flaky, not real. The clock test fails when the minute changes. I ran it again and main is green." },
    { from: "user", ago: 50, text: "How does a hook get to the phone? I want to see where it can get lost" },
    { from: "bot", ago: 48, steps: 9, text: `The daemon keeps a hook until the phone says it has it. It can only get lost **before the daemon stores it**.\n\n${SEQUENCE}\n\nThat gap is in \`hooks/store.go\`. The reply goes out first:\n\n\`\`\`go\nfunc (s *Store) Accept(h Hook) error {\n  s.reply(h.ID) // the agent thinks we have it\n  return s.db.Put(h, 3)\n}\n\`\`\`\n\nIt happened twice this week:\n\n| When | Hook | Machine | Waited | Lost |\n| --- | --- | --- | ---: | ---: |\n| Mon 09:14 | \`session.done\` | build-box | 1.2 s | 3 |\n| Tue 18:40 | \`needs.input\` | mini | 0.8 s | 1 |\n\nStoring it before the reply closes the gap. Want me to do that?` },
    { from: "user", ago: 40, text: "Yes. Show me the whole path once it is fixed" },
    { from: "bot", ago: 39, text: TWICE },
    { from: "bot", ago: 38, text: TWICE },
  ],
  b3: [
    { from: "user", ago: 10, text: "Show me everything a message can look like" },
    { from: "bot", ago: 9, text: "# Heading 1\n\n## Heading 2\n\n### Heading 3\n\nPlain words, **bold**, *italic*, ~~crossed out~~ and `inline code`. A link to [the repository](https://github.com/acme/app-android), to [a page](https://zoes.dev/docs), and a bare one: https://github.com/acme/app-android/blob/main/packages/upload/internal/queue/threads.go\n\n> A quote, the way I repeat something you said before I answer it. It can run over more than one line.\n\n- A list\n  - One inside it\n- Its second line\n\n1. First\n2. Then this\n\n- [x] Done\n- [ ] Not done yet" },
    { from: "bot", ago: 8, text: "A diagram with a mistake in it says where:\n\n```mermaid\nflowchart LR\n  A -->\n```" },
  ],
};

const thread = (id: string, agentId: string, title: string, rest = {}) => ({ id, botId: "b1", agentId, title, ago: 25, ...rest });
export const THREADS = [thread("bt-dark", "dark-flicker", "Dark mode flickers at launch"), thread("bt-share", "share-sheet", "Share sheet loses the image", { done: true })];

export const BOTS = [
  { id: "b1", name: "Quill", provider: "claude", model: "opus", access: "auto", agentId: "quill" },
  { id: "b2", name: "Patch", provider: "claude", model: "opus", access: "auto", agentId: "patch" },
  { id: "b3", name: "Broom", provider: "claude", model: "opus", access: "auto", agentId: "broom" },
];
