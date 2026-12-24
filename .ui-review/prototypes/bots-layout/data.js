// Demo data for the first version. Nothing here talks to pocketd.
export const HOSTS = { mac: 'This Mac', box: 'build-box', mini: 'mini' };
export const DOWN = ['box'];
export const AGENTS = { claude: 'Claude Code', codex: 'Codex' };
export const MODELS = { claude: ['Opus 5.6', 'Sonnet 5.6', 'Haiku 5.5'], codex: ['Default'] };
export const PERMS = {
  default: ["Agent's settings", "Use the agent's own permission config."],
  ask: ['Ask', 'Ask before commands and file changes.'],
  edits: ['Edits', 'Auto-approve edits, ask before other actions.'],
  auto: ['Auto', 'A reviewer model approves or denies actions.'],
  full: ['Full', 'Skip every approval.'],
};
export const PROJECTS = ['app-android', 'app-ios', 'app-hook', 'marketing'];

const bot = (o) => ({ agent: 'claude', model: 'Opus 5.6', effort: 'Medium', perm: 'auto', host: 'mac', project: null, paused: false, notify: { needs: true, done: false }, mem: [], ...o });
export const FOLDERS = [{ id: 'prod', name: 'Product', color: '#3b76f6', open: true }, { id: 'rel', name: 'Reliability', color: '#e5484d', open: true }, { id: 'up', name: 'Upkeep', color: '#30a46c', open: false }];
export const BOTS = [
  bot({ id: 'scout', folder: 'rel', when: '2m', name: 'Scout', project: 'app-android',
    soul: 'You are Scout. You take bug reports for app-android.\n\nReproduce first. Then say where it starts, and only then propose a fix. Every fix comes with a test that fails without it.\n\nShort sentences. No guessing: say what you did not check.',
    mem: [{ x: 'Branch from main. One draft pull request per thread', w: 'You said this, Dec 12' }, { x: 'Risky changes go behind a flag first', w: 'From “Uploads stall at 99%”, today' }, { x: 'The lab tablet runs API 28', w: 'Found out, Dec 15' }] }),
  bot({ id: 'sprout', folder: 'rel', when: '12m', name: 'Sprout', project: 'app-hook', perm: 'ask',
    soul: 'You are Sprout. You keep app-hook’s dependencies current, one upgrade at a time.', mem: [{ x: 'Never upgrade on a Friday', w: 'You said this, Nov 28' }] }),
  bot({ id: 'specs', folder: 'prod', when: '2h', name: 'Specs', project: 'app-ios', host: 'box', agent: 'codex', model: 'Default',
    soul: 'You are Specs. You review pull requests in app-ios. Point at the line, say what breaks, and skip style.' }),
  bot({ id: 'zoe', when: '17h', name: 'Zoe', soul: 'You are Zoe. You keep an eye on every project and say what matters.', mem: [{ x: 'Keep summaries under five lines', w: 'You said this, Dec 3' }] }),
  bot({ id: 'relay', folder: 'prod', when: '4h', name: 'Relay', project: 'app-ios', soul: 'You are Relay. You move app-ios to the new session API, one screen at a time.' }),
  bot({ id: 'pixel', folder: 'prod', when: '38m', unread: true, name: 'Pixel', project: 'marketing', soul: 'You are Pixel. You keep every page close to its design.' }),
  bot({ id: 'patch', folder: 'rel', when: '14m', name: 'Patch', project: 'app-hook', soul: 'You are Patch. When a check fails, say whether it is flaky or real, then fix it.' }),
  bot({ id: 'quill', folder: 'up', when: '3d', name: 'Quill', project: 'marketing', soul: 'You are Quill. You write the release notes.' }),
  bot({ id: 'broom', folder: 'up', when: '6d', name: 'Broom', soul: 'You are Broom. You clear out branches and worktrees nobody uses.' }),
  bot({ id: 'tally', when: '1h', name: 'Tally', project: 'marketing', soul: 'You are Tally. You answer questions about the numbers.' }),
];

/* A thread is one session of its bot: its own agent, branch and worktree. */
export const THREADS = [
  { n: 41, bot: 'scout', st: 'needs', age: '2m', fresh: true, t: 'Uploads stall at 99% on slow networks', from: 'Your message', branch: 'fix/upload-stall', time: '18m',
    ask: { q: 'Turn the fix on for everyone, or behind upload_ack_v2 first?', opts: ['Behind the flag', 'For everyone'], rec: 0, why: 'It touches every upload, and the flag can be turned off without a release.' },
    msgs: [{ t: 'me', x: 'Take the upload one first' }, { t: 'work', x: 'Worked for 6m 12s', steps: ['Read the three reports', 'Searched UploadQueue in app-android', 'Reproduced on a 2G profile, 4 of 5 tries'] },
      { t: 'bot', x: 'Reproduced. <code>UploadQueue</code> marks the last chunk as sent when the socket accepts it, not when the server has it. On a slow network that is seconds too early.' },
      { t: 'work', x: 'Worked for 11m 40s', steps: ['Edited UploadQueue.kt and Ack.kt', 'Wrote UploadQueueTest', 'Ran the upload tests, 42 of 42'] },
      { t: 'bot', x: 'The fix waits for the server’s reply. The new test fails without it and passes with it, <b>42 of 42</b>.' }, { t: 'ask' }] },
  { n: 40, bot: 'scout', st: 'working', age: '8m', t: 'Back button skips the settings page', from: 'Morning bug digest', branch: 'fix/back-stack', time: '8m',
    msgs: [{ t: 'bot', x: 'Reproduced. The settings sub-pages replace the stack entry instead of pushing one.' }, { t: 'work', x: 'Worked for 5m 02s', steps: ['Edited SettingsNav.kt', 'Opened a draft pull request'] }, { t: 'bot', x: 'Running the navigation tests now.' }] },
  { n: 38, bot: 'scout', st: 'planned', age: '1d', t: 'Dark theme flashes white on first launch', from: 'Morning bug digest', msgs: [{ t: 'bot', x: 'Seen on a cold start in dark mode. The window paints before the theme loads. I have not started on it.' }] },
  { n: 35, bot: 'scout', st: 'done', age: '3h', t: 'Address form loses the postcode', from: 'Your message', branch: 'fix/postcode', msgs: [{ t: 'me', x: 'The address form drops my postcode when I switch country' }, { t: 'bot', x: 'Fixed and merged. The form kept the old country’s rules.' }] },
  { n: 9, bot: 'sprout', st: 'failed', age: '12m', fresh: true, t: 'Bump gradle wrapper', from: 'Weekly upgrades', branch: 'deps/gradle', err: ['Claude Code stopped', 'It closed unexpectedly. What it changed is kept.'], msgs: [{ t: 'bot', x: 'Moving the wrapper from 9.1 to 9.3. The build passes, running the tests next.' }] },
  { n: 8, bot: 'sprout', st: 'needs', age: '31m', t: 'Bump tokio to 1.52', from: 'Weekly upgrades', branch: 'deps/tokio', time: '31m',
    msgs: [{ t: 'bot', x: 'tokio 1.52 changes how timers fire after sleep. Three places rely on that, and I changed one.' }, { t: 'perm', id: 'p1', tool: 'Run a command', x: 'cargo test --workspace' }] },
  { n: 12, bot: 'specs', st: 'away', age: '2h', t: 'Review app-ios#204: new session drawer', from: 'Review new pull requests', branch: 'feat/session-drawer', msgs: [{ t: 'bot', x: 'Reading the drawer’s gesture code. One thing already: it drops the scroll position when it closes.' }] },
  { n: 4, bot: 'zoe', st: 'done', age: '17h', t: 'Clear out finished sessions on mini', from: 'Your message', msgs: [{ t: 'me', x: 'Clear out the finished sessions on mini' }, { t: 'bot', x: 'Cleared 6. One had changes that were never pushed, so I left it.' }] },
  { n: 23, bot: 'relay', st: 'working', age: '21m', t: 'Move the inbox to the new session API', from: 'Your message', branch: 'api/inbox', time: '21m', msgs: [{ t: 'bot', x: 'The list loads from the new API. Moving the unread count next.' }] },
  { n: 22, bot: 'relay', st: 'working', age: '40m', t: 'Move search to the new session API', from: 'Your message', branch: 'api/search', time: '40m', msgs: [{ t: 'bot', x: 'Search works. Checking the empty results.' }] },
  { n: 21, bot: 'relay', st: 'working', age: '1h', t: 'Move settings to the new session API', from: 'Your message', branch: 'api/settings', time: '1h', msgs: [{ t: 'bot', x: 'Half of the pages are moved.' }] },
  { n: 15, bot: 'pixel', st: 'done', age: '38m', t: 'Match the pricing page to the design', from: 'Your message', branch: 'fix/pricing', msgs: [{ t: 'me', x: 'Match the pricing page to the design' }, { t: 'bot', x: 'Done. Spacing and type sizes match on phone and desktop.' }] },
];

export const CHATS = {
  scout: [{ t: 'day', x: 'Yesterday' }, { t: 'me', x: 'The address form drops my postcode when I switch country' }, { t: 'bot', x: 'On it, in its own thread.' }, { t: 'thread', n: 35 }, { t: 'day', x: 'Today' },
    { t: 'src', i: 'clock', x: 'Morning bug digest', w: '09:00' }, { t: 'bot', x: 'Three new reports overnight. Uploads stall at 99%, Back skips the settings page, and a white flash in dark mode. The last one is cosmetic and can wait.' },
    { t: 'me', x: 'Take the upload one first' }, { t: 'bot', x: 'On it. I will do the back button next to it, each in its own thread.' }, { t: 'saved', x: 'Risky changes go behind a flag first' }, { t: 'thread', n: 40 },
    { t: 'bot', x: 'The upload fix is ready and tested. One question before it goes out:' }, { t: 'thread', n: 41 }],
  sprout: [{ t: 'day', x: 'Today' }, { t: 'src', i: 'clock', x: 'Weekly upgrades', w: '09:50' }, { t: 'bot', x: 'Two upgrades this week. tokio changes behaviour, so I am testing it first.' }, { t: 'thread', n: 8 }, { t: 'thread', n: 9 }],
  specs: [{ t: 'day', x: 'Today' }, { t: 'src', i: 'clock', x: 'Review new pull requests', w: '08:30' }, { t: 'bot', x: 'One new pull request to review.' }, { t: 'thread', n: 12 }],
  zoe: [{ t: 'day', x: 'Yesterday' }, { t: 'me', x: 'Clear out the finished sessions on mini' }, { t: 'bot', x: 'On it, in its own thread.' }, { t: 'thread', n: 4 }, { t: 'src', i: 'clock', x: 'End-of-day summary', w: '18:00' }, { t: 'bot', x: '9 sessions finished across 3 machines. 4 pull requests opened, 2 merged.' }],
  relay: [{ t: 'day', x: 'Today' }, { t: 'me', x: 'Move the rest of the app to the new session API' }, { t: 'bot', x: 'Three screens are left. One thread each, so you can merge them one by one.' }, { t: 'thread', n: 21 }, { t: 'thread', n: 22 }, { t: 'thread', n: 23 }],
  pixel: [{ t: 'day', x: 'Today' }, { t: 'me', x: 'Match the pricing page to the design' }, { t: 'bot', x: 'On it, in its own thread.' }, { t: 'thread', n: 15 }, { t: 'bot', x: 'The pricing page matches the design now, on phone and desktop.' }],
  patch: [{ t: 'day', x: 'Today' }, { t: 'me', x: 'Why did main go red?' }, { t: 'bot', x: 'Flaky, not real. The clock test fails when the minute changes. I ran it again and main is green.' }],
  quill: [{ t: 'bot', x: 'The notes for 2.4 are written. Two changes still need a screenshot.' }],
  broom: [{ t: 'bot', x: 'Nothing to clear this week.' }],
  tally: [{ t: 'day', x: 'Today' }, { t: 'me', x: 'How are signups this week?' }, { t: 'bot', x: 'Signups are up 18% this week, mostly from the changelog page.' }],
};

export const PRS = [
  { id: 'app-android#318', n: 41, st: 'open', t: 'Wait for the server before marking an upload done', branch: 'fix/upload-stall', add: 152, del: 21, age: '2m', say: ['Ready to merge', 'ok'] },
  { id: 'app-android#321', n: 40, st: 'draft', t: 'Push settings sub-pages instead of replacing them', branch: 'fix/back-stack', add: 22, del: 9, age: '8m', say: ['2 checks in progress', 'wait'] },
  { id: 'app-android#311', n: 35, st: 'merged', t: 'Clear the old country’s postcode rules', branch: 'fix/postcode', add: 18, del: 6, age: '3h', say: ['Merged into main', ''] },
  { id: 'app-ios#204', n: 12, st: 'open', by: 'Hana Sato', t: 'New session drawer', branch: 'feat/session-drawer', add: 412, del: 96, age: '2h', say: ['Review not finished', 'wait'] },
  { id: 'app-hook#79', n: 8, st: 'draft', t: 'Bump tokio to 1.52', branch: 'deps/tokio', add: 12, del: 12, age: '31m', say: ['1 check failed', 'bad'] },
];

/* What a thread changed: file, lines added, lines removed, and the start of its diff. */
export const CHANGES = {
  41: [['app/upload/UploadQueue.kt', 38, 21, ['@@ class UploadQueue', '   fun onChunk(chunk: Chunk) {', '-    socket.write(chunk.bytes)', '-    markSent(chunk)', '+    pending[chunk.id] = chunk', '+    socket.write(chunk.bytes)', '   }', '+', '+  fun onAck(ack: Ack) {', '+    pending.remove(ack.chunkId)?.let(::markSent)', '+  }']],
    ['app/upload/Ack.kt', 26, 0, ['@@ new file', '+data class Ack(val chunkId: String, val storedAt: Instant)', '+', '+fun parseAck(frame: Frame): Ack? =']],
    ['app/upload/UploadQueueTest.kt', 88, 0, ['@@ class UploadQueueTest', '+  @Test fun waitsForServerAck() = slowNetwork {', '+    queue.send(lastChunk)', '+    assertFalse(queue.isDone)', '+    server.ack(lastChunk)', '+    assertTrue(queue.isDone)', '+  }']]],
  40: [['app/settings/SettingsNav.kt', 22, 9, ['@@ fun open(page: Page)', '-  stack.replaceTop(page)', '+  stack.push(page)', '+  onBack { stack.pop() }']]],
  35: [['app/address/PostcodeRules.kt', 18, 6, ['@@ fun onCountryChange(to: Country)', '-  rules = rules.merge(to.rules)', '+  rules = to.rules', '+  validate(form.postcode)']]],
  12: [['ios/Sessions/SessionDrawer.swift', 301, 64, ['@@ struct SessionDrawer: View', '-  List(sessions) { SessionRow($0) }', '+  ScrollViewReader { proxy in', '+    LazyVStack { ForEach(sessions) { SessionRow($0) } }', '+  }']], ['ios/Sessions/DrawerGesture.swift', 111, 32, ['@@ func onEnded(_ v: DragGesture.Value)', '-  isOpen = v.translation.width > 80', '+  isOpen = v.predictedEndTranslation.width > 120']]],
  9: [['gradle/wrapper/gradle-wrapper.properties', 1, 1, ['@@ distribution', '-distributionUrl=gradle-9.1-bin.zip', '+distributionUrl=gradle-9.3-bin.zip']]],
  8: [['Cargo.toml', 1, 1, ['@@ [dependencies]', '-tokio = "1.48"', '+tokio = "1.52"']], ['Cargo.lock', 11, 11, ['@@ name = "tokio"', '-version = "1.48.0"', '+version = "1.52.0"']]],
};

export const AUTOS = [
  { id: 'a1', bot: 'scout', name: 'Morning bug digest', w: 'Weekdays at 09:00', x: 'Read the new bug reports. Merge duplicates, say which ones matter, and open a thread for each one worth fixing.', on: true, runs: [['done', 'Today 09:00', 41], ['done', 'Yesterday 09:00']] },
  { id: 'a2', bot: 'sprout', name: 'Weekly upgrades', w: 'Mondays at 09:50', x: 'Look for dependency upgrades in app-hook. Do them one at a time, riskiest first.', on: true, runs: [['failed', 'Today 09:50', 9]] },
  { id: 'a3', bot: 'specs', name: 'Review new pull requests', w: 'Every hour', x: 'Review pull requests that ask for me in app-ios.', on: true, runs: [['done', 'Today 08:30', 12]] },
  { id: 'a4', bot: 'zoe', name: 'End-of-day summary', w: 'Every day at 18:00', x: 'Say what finished today across my projects, in five lines.', on: true, runs: [['done', 'Yesterday 18:00']] },
];

export const SESSIONS = [
  ['app-android', [['fix/restore-handoff', 'needs', 42, 17], ['refactor/restore-hook', 'working', 0, 0], ['fix/ota-resume', 'idle', 84, 51]]],
  ['app-ios', [['Local', 'idle', 0, 0]]], ['marketing', [['Local', 'working', 0, 0]]],
];
