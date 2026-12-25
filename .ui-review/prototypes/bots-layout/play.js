// ?play walks through how a bot and its threads talk, one step at a time. It isn't part of the app.
import { S, B, T, THREADS, CHATS } from './parts.js';
import { btn } from './kit.js';

const say = (...m) => CHATS.scout.push(...m), into = (n, ...m) => T(n).msgs.push(...m);
const STEPS = [
  ['You ask in the main chat. Scout decides what needs a thread.', () => { S.item = null; S.page = 'home'; say({ t: 'day', x: 'Today 10:42' }, { t: 'me', x: 'Uploads stall at 99%, and Back skips the settings page. Can you fix both?' }); S.typing.scout = true; }],
  ['Two separate jobs, so two threads at once. Scout says so in a line and is free to talk again.', () => {
    S.typing.scout = false;
    const t = (n, x, now, brief) => THREADS.push({ n, bot: 'scout', st: 'working', age: 'now', time: 'now', t: x, now, from: 'Your message', msgs: [{ t: 'brief', x: brief }] });
    t(51, 'Uploads stall at 99%', 'Reading UploadQueue.kt…', 'Uploads stall at 99% on slow networks. Reproduce it, find where it starts, and fix it with a test. Branch from main, draft pull request.');
    t(52, 'Back skips the settings page', 'Reading SettingsNav.kt…', 'Back skips the settings page. Find out why, fix it, and add a navigation test. Branch from main, draft pull request.');
    say({ t: 'bot', x: 'Two threads are on it. I will tell you when both are in.' }, { t: 'thread', n: 51 }, { t: 'thread', n: 52 }); }],
  ['A thread can’t see the main chat. It gets a brief from Scout, plus the bot’s soul, its memory, and what the other threads are doing.', () => { S.item = 52; }],
  ['You add something in the main chat. Scout passes it to the open thread instead of starting a third one.', () => {
    say({ t: 'me', x: 'The back button one happens on tablets too' }, { t: 'relay', out: 1, n: 52, w: '10:47', x: 'It happens on tablets too. Check the two-pane layout before you finish.' }); into(52, { t: 'bot', x: 'Reproduced. The settings pages replace each other instead of stacking.' }, { t: 'brief', more: 1, x: 'It happens on tablets too. Check the two-pane layout before you finish.' }); T(52).now = 'Checking the two-pane layout…'; }],
  ['One finishes. Its answer goes back to the main chat folded to one row, and Scout says it in its own words under it. Press the row to read what the thread wrote.', () => {
    into(52, { t: 'bot', x: 'Fixed on phones and tablets. The new test fails without the fix. Draft pull request 321.' }, { t: 'sent' }); T(52).st = 'done'; say({ t: 'relay', n: 52, w: '10:58', x: 'Fixed on phones and tablets. The new test fails without the fix. Draft pull request 321.' }, { t: 'bot', x: 'Back works again, on tablets too. Uploads is still going.' }); }],
  ['The other needs a decision. The question comes to you; answer it here or in the thread.', () => { S.item = 51; Object.assign(T(51), { st: 'needs', ask: { q: 'Turn the fix on for everyone, or behind a flag first?', opts: ['Behind a flag', 'For everyone'], rec: 0, why: 'It touches every upload.' } }); into(51, { t: 'bot', x: 'Fixed and tested, 42 of 42.' }, { t: 'ask' }); say({ t: 'needs', n: 51 }); }],
  ['That was the last one, so Scout puts both results together. What the thread wrote is one press away.', () => { const t = T(51); t.ask.a ||= 'Behind a flag'; t.st = 'done'; into(51, { t: 'bot', x: 'It is behind upload_ack_v2. Draft pull request 318.' }, { t: 'sent' });
    say({ t: 'relay', n: 51, w: '11:20', x: 'It is behind upload_ack_v2. Draft pull request 318.' }, { t: 'bot', x: 'Both are in, each with a draft pull request:<ul><li><b>Uploads</b> waits for the server now, behind a flag (318)</li><li><b>Back</b> works on phones and tablets (321)</li></ul>' }); }],
  ['What you ask inside a thread is answered there. The main chat isn’t told, so it stays short.', () => { into(51, { t: 'me', x: 'What is the flag’s default?' }, { t: 'bot', x: 'Off. Turn it on per account, or for everyone once you are happy with it.' }); }],
];
let at = 0;
export function step(i) {
  if (!i) { for (let k = THREADS.length; k--;) if (THREADS[k].bot === 'scout') THREADS.splice(k, 1); CHATS.scout.length = 0; }
  else if (i !== at + 1) return;
  at = i; S.play = true; STEPS[i][1]();
}
export const playBar = () => S.play ? `<div class="play"><span class="n">${at + 1}/${STEPS.length}</span><span>${STEPS[at][0]}</span>${at + 1 < STEPS.length ? btn(`play|${at + 1}`, 'Next', 'primary sm') : btn('play|0', 'Start over', 'secondary sm')}</div>` : '';
