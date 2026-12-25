// What each control does. State changes happen here and everything redraws from it.
import * as D from './data.js';
import { S, B, T, BOTS, FOLDERS, THREADS, CHATS, AUTOS, HOSTS, AGENTS, STARTERS, tabsOf, tabAt, threadsOf, prsHere, changesHere, permOf, offline, shut, stIcon, agentIcon } from './parts.js';
import { esc, menu, toast } from './kit.js';
import { step } from './play.js';
import { WHEN, FCOLORS } from './dialogs.js';

let draw = () => {}; export const onDraw = (f) => { draw = f; };
let uid = 100;
const now = () => new Date().toTimeString().slice(0, 5);
const after = (ms, f) => setTimeout(() => { f(); draw(); }, ms);
const short = (x) => esc(x.length > 60 ? x.slice(0, 58) + '…' : x);
const bot = () => B(S.bot);
const openTab = (t) => { const l = S.tabs[S.bot] ||= ['chat']; if (!l.includes(t)) l.push(t); S.at[S.bot] = t; };
const at = (ev) => ev?.type === 'contextmenu' ? { x: ev.clientX, y: ev.clientY } : undefined;
const pickMenu = (el, l) => { menu(el, l); return false; };

function goBot(id) { S.screen = 'bots'; S.all = false; B(id).unread = false; if (S.bot !== id) { S.item = null; S.editSoul = false; } S.bot = id; }
/* Something new in a bot's chat. It counts as unread when you are looking at something else. */
function post(b, ...m) { CHATS[b.id].push(...m); b.when = 'now'; if (S.bot !== b.id || S.all || S.screen !== 'bots') b.unread = true; }
function goThread(n) {
  const t = T(n); goBot(t.bot); t.fresh = false;
  S.item = null; openTab('t:' + t.n);
}

/* A thread is a session of its own. Its card goes in the bot's main chat. */
function thread(b, o, at) {
  const n = Math.max(0, ...THREADS.map((t) => t.n)) + 1, t = { n, bot: b.id, st: 'planned', age: 'now', from: 'Your message', msgs: [], ...o }, l = CHATS[b.id];
  THREADS.unshift(t); l.splice(at ?? l.length, 0, { t: 'thread', n }); return t;
}
const slug = (x) => x.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 24) || 'work';
function take(b, x, at, o = {}) {
  const t = thread(b, { t: short(x), msgs: [{ t: 'brief', x: esc(x) }], ...o }, at); begin(t, x); return t;
}
function begin(t, x) {
  const b = B(t.bot); t.branch ||= 'work/' + slug(x);
  t.st = 'working'; t.time = 'now'; t.msgs.push({ t: 'bot', x: 'Looking at it now.' }); finish(t);
}
function finish(t) {
  const run = t.run = ++uid;
  after(5000, () => { if (t.run !== run || t.st !== 'working' || !T(t.n)) return; const b = B(t.bot); t.st = 'done'; const x = 'Done. Tell me if you want it changed.'; t.msgs.push({ t: 'bot', x }); if (t.own) { t.own = false; return; } t.msgs.push({ t: 'sent' }); post(b, { t: 'relay', n: t.n, w: now(), x }); think(b.id, 900, () => post(b, { t: 'bot', x: `“${t.t}” is done.` })); });
}
/* An open thread this message belongs to: one whose title shares two words with it. */
function openFor(b, x) {
  const words = (s) => new Set((s.toLowerCase().match(/[a-z]{4,}/g) || []).map((w) => w.slice(0, 5))), said = words(x);
  return threadsOf(b.id).find((t) => t.st !== 'done' && [...words(t.t)].filter((w) => said.has(w)).length > 1);
}
function think(key, ms, f) { S.typing[key] = true; const n = (S.run ||= {})[key] = ++uid; after(ms, () => { if (S.run[key] !== n) return; S.typing[key] = false; f(); }); }

/* The main chat decides: remember it, repeat it, answer in place, add to an open thread, or start one. */
function answerMain(b, x) {
  const c = { push: (...m) => post(b, ...m) };
  think(b.id, 1500, () => {
    if (!B(b.id)) return;
    const mem = /^remember (?:that )?(.+)/i.exec(x); if (mem) { remember(b, mem[1]); return; }
    if (/\b(every|each)\b/i.test(x)) return c.push({ t: 'bot', x: 'I can do that by myself from now on. Check this and turn it on:' }, { t: 'autocard', id: 'c' + ++uid, name: x.length > 34 ? x.slice(0, 32) + '…' : x, w: /hour/i.test(x) ? 'Every hour' : 'Every day at 09:00', x });
    if (/\?\s*$/.test(x)) return c.push({ t: 'bot', x: 'Nothing is stuck except what is marked “Needs you”.' });
    const old = openFor(b, x);
    if (old) { old.msgs.push({ t: 'brief', more: 1, x: esc(x) }, { t: 'bot', x: 'Noted. I will work that in.' }); c.push({ t: 'relay', out: 1, n: old.n, w: now(), x: esc(x) }); return; }
    c.push({ t: 'bot', x: 'On it, in its own thread. I will report back here.' }); take(b, x);
  });
}
function remember(b, x) { b.mem.push({ x: x[0].toUpperCase() + x.slice(1), w: 'You said this, today' }); post(b, { t: 'saved', x: b.mem.at(-1).x }); }
function sayMain(x) {
  const b = bot(); if (!x.trim() || shut(b) || S.typing[b.id]) return;
  S.drafts[b.id] = ''; delete S.starters[b.id]; b.fresh = false;
  post(b, { t: 'me', x: x.trim() }); answerMain(b, x.trim());
}
function answer(t, x) {
  t.ask.a = x; t.st = 'working'; t.fresh = false; think('t' + t.n, 900, () => t.msgs.push({ t: 'bot', x: 'Got it. I will take it from here.' }));
}

export const A = {
  noop() { return false; }, fold(k, v) { S.fold[k] = v === '1'; },
  /* Opens in place without a redraw, so the row pressed stays under the pointer. */
  relay(k, _, el) {
    const r = el.closest('.rl'), o = S.fold[k] = !S.fold[k]; r.classList.toggle('open', o); r.classList.toggle('in', o); el.setAttribute('aria-expanded', o); el.setAttribute('aria-label', el.dataset[o ? 'hide' : 'show']);
    if (o) r.scrollIntoView({ block: 'nearest' }); return false;
  }, shut() { S.dialog = null; },
  copied() { toast('Copied'); return false; }, wrap(_, __, el) { el.closest('.cb').classList.toggle('wrap'); return false; }, zoom(_, __, el) { S.dialog = { k: 'zoom', svg: el.closest('.mmd').querySelector('.dia').outerHTML }; },
  screen(k) { S.screen = k; }, today(x) { toast(`${x} stays as it is today`); return false; }, ses(n) { S.ses = n; },
  retry() { S.lost = false; toast('Connected'); }, ext(x) { toast(`Opens ${x}`); return false; }, attach() { toast('Opens the file picker'); return false; },
  bot: goBot, thread: goThread, tochat() { openTab('chat'); S.item = null; }, play(i) { step(+i); }, back() { S.item = null; }, side() { S.side = !S.side; }, page(p) { S.page = p; S.item = null; S.side = true; S.editSoul = false; },

  tab: openTab, totab(n) { S.item = null; T(n).fresh = false; openTab('t:' + n); },
  shuttab(t) { const l = S.tabs[S.bot], i = l.indexOf(t); if (tabAt() === t) S.at[S.bot] = l[i - 1]; l.splice(i, 1); },
  newtab(_, __, el) { const at = tabsOf(), r = (t, i, k, n) => ({ t: `${t}${n ? `<em class="mn">${n}</em>` : ''}`, i, on: at.includes(k), a: `tab|${k}` }); return pickMenu(el, [r('Pull requests', 'pull-request', 'prs', prsHere().length), r('Changes', 'branch', 'changes', changesHere().length)]); },
  changes(n) { S.chg = +n; openTab('changes'); },
  chgmenu(_, __, el) { const l = changesHere(), at = l.some((t) => t.n === S.chg) ? S.chg : l[0].n; return pickMenu(el, l.map((t) => ({ t: t.t, lead: stIcon(t.st), on: t.n === at, a: `changes|${t.n}` }))); },

  /* the main chat */
  send() { sayMain(S.drafts[S.bot] || ''); }, starter(i) { sayMain(STARTERS[i]); }, stop(k) { S.typing[k] = false; S.run[k] = 0; },
  slash(x) { S.drafts[S.bot] = x; S.focus = S.bot; },
  unsave(i) { const m = CHATS[S.bot][i], b = bot(); b.mem = b.mem.filter((x) => x.x !== m.x); },
  cardon(i) { const m = CHATS[S.bot][i]; S.done[m.id] = 1; AUTOS.push({ id: 'a' + ++uid, bot: S.bot, name: m.name, w: m.w, x: m.x, on: true, runs: [] }); toast('Automation is on'); },
  cardedit(i) { const m = CHATS[S.bot][i]; S.dialog = { k: 'auto', name: m.name, w: m.w, x: m.x, card: m.id }; },

  /* threads */
  comment(n) {
    const t = T(n), b = B(t.bot), key = 't' + n, x = (S.drafts[key] || '').trim(); if (!x || shut(b) || S.typing[key]) return; S.drafts[key] = '';
    if (t.ask && !t.ask.a) return answer(t, x);
    t.msgs.push({ t: 'me', x });
    const idle = ['done', 'stopped', 'planned', 'failed'].includes(t.st); /* what you ask in a thread is answered there, not in the main chat */ if (idle) { t.own = true; t.st = 'working'; t.time = 'now'; }
    think(key, 1200, () => { t.msgs.push({ t: 'bot', x: 'Noted. I will work that in.' }); if (idle) finish(t); });
  },
  answer(n, i) { answer(T(n), T(n).ask.opts[i]); }, unanswer(n) { const t = T(n); delete t.ask.a; t.st = 'needs'; }, write(n) { goThread(n); S.focus = 't' + n; },
  perm(n, v) { const t = T(n); S.done[permOf(t).id] = v; t.st = 'working'; t.fresh = false; think('t' + n, 1200, () => t.msgs.push({ t: 'bot', x: v === 'no' ? 'Understood, I will not run it. I will check the timers by reading the code.' : 'Running the tests now.' })); },
  stopt(n) { T(n).st = 'stopped'; toast('Stopped. What it changed is kept'); }, resume(n) { const t = T(n), again = t.st === 'failed'; t.st = 'working'; if (again) t.time = 'now'; if (again || t.run) finish(t); },
  threadmenu(n, _, el) { const t = T(n); return pickMenu(el, [!tabsOf().includes('t:' + n) && { t: 'Open in a tab', i: 'fullscreen', a: `totab|${n}` }, { t: 'Rename…', i: 'pencil', a: `dlg|rename|${n}` }, t.st === 'done' ? { t: 'Reopen', i: 'redo', a: `mark|${n}|stopped` } : { t: 'Mark done', i: 'check', a: `mark|${n}|done` }, '-', { t: 'Delete', i: 'trash', danger: 1, a: `delthread|${n}` }]); },
  mark(n, st) { const t = T(n), was = t.st; t.st = st; t.fresh = false; toast(st === 'done' ? 'Marked done' : 'Reopened', () => { t.st = was; draw(); }); },
  renamesave() { const d = S.dialog; if (d.name.trim()) { T(d.id).t = esc(d.name.trim()); } S.dialog = null; },
  delthread(n) { const i = THREADS.findIndex((t) => t.n === +n), t = THREADS[i]; THREADS.splice(i, 1); if (S.item === t.n) S.item = null; toast('Thread deleted. Its branch stays', () => { THREADS.splice(i, 0, t); draw(); }); },

  /* memory */
  souledit() { S.drafts.soul = bot().soul; S.editSoul = true; S.focus = 'soul'; }, soulcancel() { S.editSoul = false; }, soulsave() { bot().soul = S.drafts.soul.trim(); S.editSoul = false; toast('Saved. New threads read it'); },
  remember() { const x = (S.drafts.mem || '').trim(); if (!x) return; bot().mem.push({ x, w: 'You added this, today' }); S.drafts.mem = ''; S.focus = 'mem'; },
  forget(i) { const b = bot(), [m] = b.mem.splice(i, 1); toast('Forgotten', () => { b.mem.splice(i, 0, m); draw(); }); },

  /* automations */
  auto(id) { S.drafts[S.bot] = ''; const a = AUTOS.find((x) => x.id === id); S.dialog = a ? { k: 'auto', id, name: a.name, w: a.w, x: a.x } : { k: 'auto', name: '', w: WHEN[1], x: '' }; },
  autosave() { const d = S.dialog, o = { name: d.name.trim() || short(d.x), w: d.w, x: d.x.trim() }; if (!o.x) return; if (d.id) Object.assign(AUTOS.find((a) => a.id === d.id), o); else AUTOS.push({ id: 'a' + ++uid, bot: S.bot, on: true, runs: [], ...o }); if (d.card) S.done[d.card] = 1; S.dialog = null; toast(d.id ? 'Saved' : 'Automation is on'); },
  autosw(id) { const a = AUTOS.find((x) => x.id === id); a.on = !a.on; },
  autodel(id) { const i = AUTOS.findIndex((a) => a.id === id), [a] = AUTOS.splice(i, 1); S.dialog = null; toast('Automation deleted', () => { AUTOS.splice(i, 0, a); draw(); }); },
  runnow(id) {
    const a = AUTOS.find((x) => x.id === id), b = B(a.bot); S.dialog = null; if (offline(b) || b.paused) { toast(`${offline(b) ? `${HOSTS[b.host]} is offline` : `${b.name} is paused`}. It cannot run now`); return; }
    const run = ['running', 'Today ' + now()]; a.runs.unshift(run); post(b, { t: 'src', i: 'clock', x: esc(a.name), w: now() }); openTab('chat');
    after(2500, () => { run[0] = 'done'; post(b, { t: 'bot', x: 'Done. Nothing new since the last run.' }); });
  },
  fromrun(n) { S.dialog = null; goThread(n); },

  /* the list of bots */
  all() { S.all = !S.all; }, folder(id) { const f = FOLDERS.find((x) => x.id === id); f.open = !f.open; },
  foldermenu(id, _, el, ev) { menu(el, [{ t: 'Rename and color…', i: 'pencil', a: `dlg|folder|${id}` }, { t: 'Delete folder', i: 'trash', danger: 1, a: `folddel|${id}` }], at(ev)); return false; },
  foldsave() { const d = S.dialog, name = d.name.trim().slice(0, 32); if (!name) return; if (d.id) Object.assign(FOLDERS.find((f) => f.id === d.id), { name, color: d.color }); else { const id = 'f' + ++uid; FOLDERS.push({ id, name, color: d.color, open: true }); if (d.bot) B(d.bot).folder = id; } S.dialog = null; },
  folddel(id) { const i = FOLDERS.findIndex((f) => f.id === id), [f] = FOLDERS.splice(i, 1), l = BOTS.filter((b) => b.folder === id); l.forEach((b) => { b.folder = null; }); toast('Folder deleted. Its bots stay', () => { FOLDERS.splice(i, 0, f); l.forEach((b) => { b.folder = id; }); draw(); }); },
  movemenu(id, _, el) { const r = el.getBoundingClientRect(); setTimeout(() => menu(null, [...FOLDERS.map((f) => ({ t: esc(f.name), lead: `<i class="fdot" style="background:${f.color}"></i>`, on: B(id).folder === f.id, a: `move|${id}|${f.id}` })), { t: 'No folder', i: 'minus', on: !B(id).folder, a: `move|${id}|` }, '-', { t: 'New folder…', i: 'folder-plus', a: `dlg|folder||${id}` }], { x: r.left, y: r.top })); return false; },
  /* `over` is the bot it was dropped on; it lands just before that one. */
  move(id, f, el, ev, over) { const b = B(id); b.folder = f || null; if (f) FOLDERS.find((x) => x.id === f).open = true; if (over && over !== id) { BOTS.splice(BOTS.indexOf(b), 1); BOTS.splice(BOTS.indexOf(B(over)), 0, b); } },

  /* a bot and its settings */
  botmenu(id, _, el, ev) { const b = B(id); menu(el, [{ t: 'Settings', i: 'settings', a: `botset|${id}` }, { t: b.paused ? 'Resume' : 'Pause', i: b.paused ? 'play' : 'status-paused', a: `pause|${id}` }, { t: 'Move to folder…', i: 'folder', a: `movemenu|${id}` }, '-', { t: 'Delete…', i: 'trash', danger: 1, a: `dlg|del|${id}` }], at(ev)); return false; },
  botset(id) { goBot(id); A.page('settings'); },
  pause(id) { const b = B(id); b.paused = !b.paused; toast(`${b.name} ${b.paused ? 'is paused' : 'is back'}`); },
  agentmenu(id, _, el) { const b = B(id), h = (k, l) => l.map((m) => ({ t: m, on: b[k] === m, a: `cfg|${id}|${k}|${m}` })); return pickMenu(el, [{ h: 'Agent' }, ...Object.entries(AGENTS).map(([k, t]) => ({ t, lead: agentIcon(k, 15), on: b.agent === k, a: `cfg|${id}|agent|${k}` })), ...(D.MODELS[b.agent].length > 1 ? ['-', { h: 'Model' }, ...h('model', D.MODELS[b.agent])] : []), '-', { h: 'Effort' }, ...h('effort', ['Low', 'Medium', 'High'])]); },
  permmenu(id, _, el) { return pickMenu(el, Object.entries(D.PERMS).map(([k, [t, s]]) => ({ t, s, on: B(id).perm === k, a: `cfg|${id}|perm|${k}` }))); },
  projmenu(id, _, el) { return pickMenu(el, [...D.PROJECTS, ''].map((p) => ({ t: p || 'None', i: p ? 'folder' : 'minus', on: (B(id).project || '') === p, a: `cfg|${id}|project|${p}` }))); },
  cfg(id, k, el, ev, v) { const b = B(id); b[k] = v; if (k === 'agent') b.model = D.MODELS[v][0]; },
  notify(k) { const n = bot().notify; n[k] = !n[k]; }, rename(id, _, el) { const x = el.value.trim(); if (x && B(id)) B(id).name = x.slice(0, 24); },
  delbot(id) { const drop = (l) => { for (let i = l.length; i--;) if (l[i].bot === id) l.splice(i, 1); }; const name = B(id).name; BOTS.splice(BOTS.indexOf(B(id)), 1); drop(THREADS); drop(AUTOS); if (S.bot === id) { S.bot = BOTS[0]?.id; S.item = null; } S.dialog = null; toast(`${name} is deleted`); },

  /* dialogs */
  dlg(k, id, el, ev, bot) { const f = k === 'folder' && FOLDERS.find((x) => x.id === id); S.dialog = k === 'folder' ? { k, id: f?.id, bot, name: f?.name || '', color: f?.color || FCOLORS[FOLDERS.length % FCOLORS.length] } : k === 'newbot' ? { k, name: '', job: '', host: 'mac', project: null, agent: 'claude', perm: 'auto' } : k === 'rename' ? { k, id, name: new DOMParser().parseFromString(T(id).t, 'text/html').body.textContent } : { k, id }; },
  dset(k, v) { S.dialog[k] = v || null; },
  pick(k, _, el) {
    const o = { host: Object.entries(HOSTS).map(([v, t]) => ({ v, t, i: v === 'mac' ? 'laptop' : 'server', s: D.DOWN.includes(v) ? 'Offline' : '', off: D.DOWN.includes(v) })), project: [...D.PROJECTS, ''].map((v) => ({ v, t: v || 'None', i: v ? 'folder' : 'minus' })), agent: Object.entries(AGENTS).map(([v, t]) => ({ v, t, lead: agentIcon(v, 15) })), perm: Object.entries(D.PERMS).map(([v, [t, s]]) => ({ v, t, s })), w: WHEN.map((v) => ({ v, t: v })) }[k];
    return pickMenu(el, o.map((x) => ({ ...x, on: (S.dialog[k] || '') === x.v, a: `dset|${k}|${x.v}` })));
  },
  make() {
    const d = S.dialog, name = d.name.trim().slice(0, 24); if (!name) return;
    const id = 'b' + ++uid, job = d.job.trim();
    BOTS.unshift({ id, name, agent: d.agent, model: D.MODELS[d.agent][0], effort: 'Medium', perm: d.perm, host: d.host, project: d.project, paused: false, notify: { needs: true, done: false }, soul: job ? `You are ${name}. ${job}` : '', mem: [], fresh: true, when: 'now' });
    CHATS[id] = [{ t: 'bot', x: `Hi, I’m ${esc(name)}. Give me one real task to start with.` }]; S.starters[id] = 1; S.dialog = null; S.page = 'home'; goBot(id); S.focus = id;
  },
};
