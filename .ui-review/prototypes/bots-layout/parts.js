// Every surface of a bot, drawn from state. shells.js decides where each one goes.
import * as D from './data.js';
import { mine, body } from './rich.js';
import { ic, esc, face, btn, ib, sw, row, group } from './kit.js';

export const S = {
  screen: 'bots', bot: 'scout', all: false, item: null, page: 'home', side: true, tabs: {}, at: {}, chg: null, ses: 'fix/restore-handoff',
  drafts: {}, typing: {}, starters: {}, fold: {}, done: {}, dialog: null, editSoul: false, loading: false, lost: false,
};
export const { BOTS, FOLDERS, THREADS, CHATS, AUTOS, HOSTS, AGENTS } = D;
export const B = (id) => BOTS.find((b) => b.id === id);
export const T = (n) => THREADS.find((t) => t.n === +n);
export const threadsOf = (id) => THREADS.filter((t) => t.bot === id);
export const offline = (b) => D.DOWN.includes(b.host);
/* Nothing can be sent while the bot can't read it. */
export const shut = (b) => S.lost || b.paused || offline(b);
export const needs = (id) => THREADS.filter((t) => (!id || t.bot === id) && (t.st === 'needs' || t.st === 'failed')).length;

/* Each bot keeps its own row of tabs, the way a session does. The chat is always first; `t:41` is thread 41. */
export const tabsOf = () => (S.tabs[S.bot] || ['chat']).filter((t) => !t.startsWith('t:') || T(t.slice(2)));
export const tabAt = () => { const t = S.at[S.bot]; return tabsOf().includes(t) ? t : 'chat'; };

export const prOf = (n) => D.PRS.find((p) => p.n === +n);
export const prsHere = () => D.PRS.filter((p) => T(p.n)?.bot === S.bot);
export const codeOf = (n) => { const p = prOf(n), f = D.CHANGES[n] || [], sum = (i) => f.reduce((x, y) => x + y[i], 0); return { pr: p, add: p?.add ?? sum(1), del: p?.del ?? sum(2) }; };
export const changesHere = () => threadsOf(S.bot).filter((t) => D.CHANGES[t.n]);
const diff = (a, d) => `<span class="diff"><i>+${a}</i>${d ? ` <u>−${d}</u>` : ''}</span>`;
export const agentIcon = (a, s = 14) => ic(a === 'codex' ? 'openai' : a, s, 'ag-' + a);

export const ST = { needs: ['Needs you', 'status-needs'], failed: ['Stopped by an error', 'circle-x'], working: ['Working', 'status-half'], away: ['Waiting for its computer', 'clock'], stopped: ['Stopped', 'status-paused'], planned: ['Not started', 'status-todo'], done: ['Done', 'circle-check'] };
export const stIcon = (st, s = 15) => st === 'working' ? ic('spinner', s, 'spin st-working') : ic(ST[st][1], s, 'st-' + st);
export const modelChip = (b) => `<button class="cbtn" data-a="agentmenu|${b.id}">${agentIcon(b.agent, 14)}${b.model === 'Default' ? AGENTS[b.agent] : b.model}<span class="faint">${b.effort}</span>${ic('chevron-down', 12, 'faint')}</button>`;
export const stText = (t) => t.st === 'away' ? `Waiting for ${HOSTS[B(t.bot).host]}` : ST[t.st][0];

const plural = (n, one, many) => n === 1 ? `1 ${one}` : `${n} ${many}`;
const plain = (x) => { const d = new DOMParser().parseFromString(x, 'text/html').body; d.querySelectorAll('.mmd,.cb,.tw,blockquote').forEach((e) => e.remove()); d.querySelectorAll('p,li,h1,h2,h3').forEach((e) => e.append(' ')); return esc(d.textContent.trim()); };
/* What a bot says about itself in one line: what blocks it, then what runs, then the last thing said. */
export function botLine(b) {
  if (offline(b)) return `${HOSTS[b.host]} is offline`;
  if (b.paused) return 'Paused';
  const l = threadsOf(b.id), n = needs(b.id), w = l.filter((t) => t.st === 'working').length, asks = l.filter((t) => t.st === 'needs' && t.ask);
  if (n === 1 && asks.length) return `Needs your input: ${plain(asks[0].ask.q)}`;
  if (n) return `<em class="wait"><i class="wd"></i>${plural(n, 'thread needs you', 'threads need you')}</em>`;
  if (S.typing[b.id]) return '<i class="gd working"></i>Replying…';
  if (w) return `<i class="gd working"></i>${plural(w, 'thread running', 'threads running')}`;
  const m = CHATS[b.id].findLast((x) => x.t === 'bot' || x.t === 'me');
  return m ? (m.t === 'me' ? `You: ${esc(m.x)}` : plain(m.x)) : '';
}

/* ── questions and approvals ─────────────────────────────── */
const letter = (i, c = '') => `<i class="lt ${c}">${String.fromCharCode(65 + i)}</i>`;
function askCard(t, head) {
  const k = t.ask, at = k.opts.indexOf(k.a), title = head ? `<button class="card-h lk" data-a="thread|${t.n}">${k.a ? '' : stIcon('needs', 14)}<span>${t.t}</span>${ic('chevron-right', 12)}</button>` : '';
  if (k.a) return `<div class="card q-done">${title}<div class="q">${k.q}</div><div class="ans">${at < 0 ? ic('pencil', 13) : letter(at, 'on')}<span>${esc(k.a)}</span><span class="grow"></span>${btn(`unanswer|${t.n}`, 'Change', 'ghost sm')}</div></div>`;
  return `<div class="card">${title}<div class="q">${k.q}</div><div class="meta">${k.why}</div>
    <div class="opts">${k.opts.map((x, i) => `<button data-a="answer|${t.n}|${i}">${letter(i)}<span>${x}</span>${i === k.rec ? '<span class="rec">Suggested</span>' : ''}</button>`).join('')}${head ? `<button data-a="write|${t.n}"><i class="lt">${ic('pencil', 12)}</i><span>Write an answer</span></button>` : ''}</div></div>`;
}
const permCard = (m, n, head) => S.done[m.id] ? `<div class="act">${ic(S.done[m.id] === 'no' ? 'circle-x' : 'circle-check', 14)}<span>You ${S.done[m.id] === 'no' ? 'refused' : 'allowed'} <code>${m.x}</code></span></div>`
  : `<div class="card">${head ? `<button class="card-h lk" data-a="thread|${n}">${stIcon('needs', 14)}<span>${head.t}</span>${ic('chevron-right', 12)}</button>` : ''}<div class="card-h">${ic('shield', 15)}<b>${m.tool}</b></div><pre class="cmd">${m.x}</pre><div class="actions">${btn(`perm|${n}|yes`, 'Allow', 'primary sm')}${btn(`perm|${n}|always`, 'Allow in this thread')}${btn(`perm|${n}|no`, 'Refuse', 'ghost sm')}</div></div>`;
export const permOf = (t) => t.msgs.find((m) => m.t === 'perm' && !S.done[m.id]);

/* ── threads ─────────────────────────────────────────────── */
const threadRow = (t) => `<div class="it ${S.item === t.n || tabAt() === 't:' + t.n ? 'on' : ''} ${t.st === 'done' ? 'past' : ''}"><button class="hit" data-a="thread|${t.n}"><span class="g">${stIcon(t.st)}</span><span class="t">${t.t}</span>${t.fresh ? '<i class="unread"></i>' : ''}<span class="age">${t.age}</span></button><span class="ha">${ib(`threadmenu|${t.n}`, 'more', 'More', 'sm', 14)}</span></div>`;
function threadsPage(b) {
  const l = threadsOf(b.id), sec = (k, name, sts) => { const x = l.filter((t) => sts.includes(t.st)), o = S.fold[k] ?? true; return x.length ? `<section class="fs"><div class="fh"><button data-a="fold|${k}|${o ? 0 : 1}" aria-expanded="${o}">${ic('chevron-down', 12, o ? '' : 'shut')}${name}<span class="n">${x.length}</span></button></div>${o ? x.map(threadRow).join('') : ''}</section>` : ''; };
  return `${l.length ? sec('needs', 'Needs you', ['needs', 'failed']) + sec('working', 'Working', ['working']) + sec('later', 'Not running', ['away', 'planned', 'stopped']) + sec('done', 'Done', ['done'])
    : `<div class="empty">${ic('conversation', 20)}<b>No threads yet</b><span>Ask for something in the chat. Work that takes a while gets its own thread.</span></div>`}`;
}
const prIcon = (p) => [{ open: 'pull-request', draft: 'pull-request-draft', merged: 'merge' }[p.st], 16, { open: 'st-done', draft: 'faint', merged: 'st-merged' }[p.st]];

/* The one line a thread shows about its work: how it is going, its pull request, and what it changed. */
function codeLine(t) {
  const k = codeOf(t.n), run = t.st === 'working', idle = ['stopped', 'failed'].includes(t.st);
  const err = t.st === 'failed' ? `<div class="banner bad">${ic('circle-x', 15)}<span><b>${t.err[0]}</b>${t.err[1]}</span>${btn(`resume|${t.n}`, 'Try again', 'secondary sm')}</div>` : '';
  if (!k.pr && !k.add && !run && t.st !== 'stopped') return err;
  const lead = t.st === 'stopped' ? `${ic('status-paused', 14, 'faint')}<b>Stopped</b>` : k.pr ? ic(...prIcon(k.pr)) : ic('branch', 14, 'faint');
  const inner = `${lead}${k.pr ? `<span class="id">${k.pr.id}</span>` : ''}${t.branch ? `<span class="br">${t.branch}</span>` : ''}${k.add ? diff(k.add, k.del) : ''}<span class="grow"></span>${k.pr && !run && !idle ? `<span class="say ${k.pr.say[1]}">${k.pr.say[0]}</span>` : ''}`;
  return `${err}<div class="code">${D.CHANGES[t.n] ? `<button class="hit" data-a="changes|${t.n}" data-tip="See the changes">${inner}${ic('chevron-right', 14, 'faint')}</button>` : `<div class="hit">${inner}</div>`}${run ? btn(`stopt|${t.n}`, 'Stop', 'secondary sm', 'stop') : t.st === 'stopped' ? btn(`resume|${t.n}`, 'Carry on', 'secondary sm') : ''}</div>`;
}
export function threadView(n, tab) {
  const t = T(n), b = B(t.bot), key = 't' + n;
  return `<header class="iv-h">
    <div class="iv-top">${tab ? '' : btn('back', 'Threads', 'ghost sm', 'arrow-left')}<span class="grow"></span>${tab ? '' : ib(`totab|${n}`, 'fullscreen', 'Open in a tab', 'sm', 15)}${ib(`threadmenu|${n}`, 'more', 'More', 'sm', 15)}${tab ? '' : ib('side', 'x', 'Close panel', 'sm', 14)}</div>
    <h2 class="iv-t">${t.t}</h2>
    <div class="iv-bar"><span class="chip flat">${stIcon(t.st, 14)}${stText(t)}${t.st === 'working' && t.time ? ` · ${t.time}` : ''}</span></div>
    ${codeLine(t)}
  </header><div class="iv" data-scroll="iv-${n}" data-bottom>${stream(t.msgs, b, t)}${S.typing[key] || t.st === 'working' ? typing(b, t.now) : ''}</div>
  <div class="ivc"><div class="cbox pill">${ib('attach', 'plus', 'Add files')}<textarea rows="1" placeholder="${t.ask && !t.ask.a ? 'Write your answer' : 'Reply in this thread'}" data-draft="${key}" data-focus="${key}" data-send="comment|${n}">${esc(S.drafts[key] || '')}</textarea>${S.typing[key] ? `<button class="send" data-a="stop|${key}" aria-label="Stop">${ic('stop', 13)}</button>` : `<button class="send ${shut(b) ? 'off' : ''}" data-a="comment|${n}" aria-label="Send">${ic('arrow-up', 15)}</button>`}</div></div>`;
}
/* Threads started together share a card. It stays where they were started and shows how each is going. */
function threadCards(ns) {
  const line = (t) => { const k = codeOf(t.n), sub = t.st === 'failed' ? `<em class="bad">${t.err[0]}</em>` : stText(t);
    const ask = t.msgs.find((m) => m.t === 'brief'), key = `c${t.n}`, o = !!S.fold[key];
    return `<div class="rl trw ${o ? 'open' : ''}"><div class="trh"><button class="tr" data-a="thread|${t.n}">${stIcon(t.st, 15)}<span class="two"><b>${t.t}</b><span>${sub}${t.st === 'done' ? '' : ` · ${t.age}`}</span></span>${k.add ? diff(k.add, k.del) : ''}</button>${ask ? `<button class="rtog" data-a="relay|${key}" data-tip="What it was asked" data-show="Show what it was asked" data-hide="Hide what it was asked" aria-label="${o ? 'Hide' : 'Show'} what it was asked" aria-expanded="${o}">${ic('chevron-down', 13)}</button>` : ''}</div>${ask ? `<div class="rb tx">${body(ask.x)}</div>` : ''}</div>`; };
  const l = ns.map(T).filter(Boolean);
  return l.length ? `<div class="card trs">${l.map(line).join('')}</div>` : '';
}
/* What a thread needs from you comes to the chat as a message of its own, and can be answered here or in the thread. */
function threadNeeds(n) {
  const t = T(n), p = t?.msgs.find((m) => m.t === 'perm');
  return !t ? '' : t.ask ? askCard(t, true) : p ? permCard(p, n, t) : '';
}

/* ── chat ────────────────────────────────────────────────── */
const typing = (b, now = 'Working on it…') => `<div class="now">${face(b, 22, { live: 1, state: 'think' })}<span class="shine">${now}</span></div>`;
/* What the bot and its threads write to each other: one row, and the message itself when you open it. The name goes to the thread. */
function relay(key, { glyph, label, n, x, w }) {
  const t = n && T(n), o = !!S.fold[key], say = `${label}${t ? ` ${t.t}` : ''}`;
  return `<div class="rl ${o ? 'open' : ''}"><div class="rh">${glyph}<span class="rk">${label}</span>${t ? `<button class="rn" data-a="thread|${n}" data-tip="Open the thread">${t.t}</button>` : ''}<span class="rp">${plain(x)}</span>${w ? `<time>${w}</time>` : ''}<button class="rtog" data-a="relay|${key}" data-show="Show: ${esc(say)}" data-hide="Hide: ${esc(say)}" aria-label="${o ? 'Hide' : 'Show'}: ${esc(say)}" aria-expanded="${o}">${ic('chevron-down', 13)}</button></div><div class="rb tx">${body(x)}</div></div>`;
}
const passed = (m, at) => relay(`r${S.bot}-${at}`, { glyph: ic(m.out ? 'corner-down-right' : 'reply', 14), label: m.out ? 'Passed to' : 'Answer from', n: m.n, x: m.x, w: m.w });
/* Three or more in a row become one. */
function answers(l) {
  const key = `g${S.bot}-${l[0].at}`, o = !!S.fold[key], what = `${l.length} answers from threads`;
  return `<div class="rl many ${o ? 'open' : ''}"><div class="rh">${ic('reply', 14)}<span class="rk">${what}</span><span class="rp">${l.map((m) => T(m.n)?.t).filter(Boolean).join(', ')}</span><time>${l.at(-1).w}</time><button class="rtog" data-a="relay|${key}" data-show="Show ${what}" data-hide="Hide ${what}" aria-label="${o ? 'Hide' : 'Show'} ${what}" aria-expanded="${o}">${ic('chevron-down', 13)}</button></div><div class="rb">${l.map((m) => passed(m, m.at)).join('')}</div></div>`;
}
/* `at` is the message's place in the main chat; a thread has none. */
function msg(m, b, t, at) {
  switch (m.t) {
    case 'day': return `<div class="day">${m.x}</div>`;
    case 'me': return `<div class="m me"><div class="bubble">${mine(m.x)}</div></div>`;
    case 'bot': { const k = `w${t ? t.n : b.id}-${at}`, o = S.fold[k];
      return `<div class="m it2"><div class="line"><div class="bubble tx">${body(m.x)}</div><span class="ma">${ib('copy', 'copy', 'Copy', 'sm', 14)}${m.steps ? `<button class="btn ghost sm" data-a="fold|${k}|${o ? 0 : 1}" aria-expanded="${!!o}">${m.steps.length} steps</button>` : ''}</span></div>${m.steps && o ? `<ul class="steps"><li class="faint">${m.took}</li>${m.steps.map((s) => `<li>${ic('check', 12)}${s}</li>`).join('')}</ul>` : ''}</div>`; }
    case 'src': return `<div class="act">${ic(m.i, 14)}<span>${m.x}</span><time>${m.w}</time></div>`;
    case 'thread': return threadCards(m.ns);
    case 'needs': return threadNeeds(m.n);
    case 'brief': return relay(`b${t.n}-${at}`, { glyph: face(b, 16), label: `${b.name} ${m.more ? 'added' : 'asked'}`, x: m.x, w: m.w });
    case 'sent': return `<div class="act">${ic('arrow-up', 13)}<button class="lkb" data-a="tochat">Sent to the main chat</button></div>`;
    case 'relay': return m.all ? answers(m.all) : T(m.n) ? passed(m, at) : '';
    case 'saved': return `<div class="act">${ic('bulb', 14)}<span>Remembered: ${esc(m.x)}</span>${b.mem.some((y) => y.x === m.x) ? btn(`unsave|${at}`, 'Undo', 'ghost sm') : '<span class="faint">Undone</span>'}</div>`;
    case 'perm': return permCard(m, t.n);
    case 'autocard': return `<div class="card"><div class="card-h">${ic('bolt', 15)}<b>${esc(m.name)}</b>${S.done[m.id] ? '<span class="tag ok">On</span>' : ''}</div><dl class="facts"><dt>When</dt><dd>${m.w}</dd><dt>Do</dt><dd>${esc(m.x)}</dd></dl>${S.done[m.id] ? '' : `<div class="actions">${btn(`cardon|${at}`, 'Turn on', 'primary sm')}${btn(`cardedit|${at}`, 'Edit first')}</div>`}</div>`;
  } return '';
}
/* What the agent did sits behind the message it led to, and neighbours by one speaker close up. */
const HERS = ['bot', 'thread', 'needs', 'ask', 'perm', 'autocard'];
function stream(msgs, b, t) {
  const out = []; let work = null;
  msgs.forEach((m, at) => {
    const last = out.at(-1);
    if (m.t === 'work') { work = m; return; }
    if (m.t === 'thread' && last?.t === 'thread') { last.ns.push(m.n); return; }
    if (m.t === 'relay' && !m.out && last?.t === 'relay' && !last.out) (last.run ||= [{ ...last }]).push({ ...m, at });
    else out.push({ ...m, at, ...(m.t === 'thread' && { ns: [m.n] }), ...(m.t === 'bot' && work && { steps: work.steps, took: work.x }) }); work = null;
  });
  for (let i = out.length; i--;) if (out[i].run) out.splice(i, 1, ...(out[i].run.length > 2 ? [{ t: 'relay', all: out[i].run }] : out[i].run));
  const who = (m) => m && (m.t === 'me' ? 'me' : HERS.includes(m.t) ? 'bot' : null);
  return out.map((m, i) => `<div class="sp ${out[i - 1]?.t === 'relay' && !out[i - 1].out && ['bot', 'relay'].includes(m.t) ? 'after' : ''} ${who(m) && who(m) === who(out[i - 1]) ? 'near' : ''}">${m.t === 'ask' ? askCard(t) : msg(m, b, t, m.at)}</div>`).join('');
}
export const STARTERS = ['Each morning, tell me what changed overnight', 'Look through my open pull requests', 'Find the flakiest test and fix it'];
function composer(b) {
  const d = S.drafts[b.id] || '', sl = /^\/(\w*)$/.exec(d);
  const cmds = sl ? [['remember', 'Save something to memory', `slash|Remember that `], ['automate', 'Set something up to repeat', `auto|`]].filter((x) => x[0].startsWith(sl[1])) : [];
  return `<div class="composer2">${S.starters[b.id] ? `<div class="suggest">${STARTERS.map((x, i) => `<button class="chip" data-a="starter|${i}">${x}</button>`).join('')}</div>` : ''}${cmds.length ? `<div class="pop"><div class="ph">Commands</div>${cmds.map((x) => `<button data-a="${x[2]}">${ic('prompt', 15)}<span>/${x[0]}</span><span>${x[1]}</span></button>`).join('')}</div>` : ''}
  <div class="cbox pill">${ib('attach', 'plus', 'Add files')}<textarea rows="1" placeholder="Message ${b.name}" data-draft="${b.id}" data-focus="${b.id}" data-send="send">${esc(d)}</textarea>${S.typing[b.id] ? `<button class="send" data-a="stop|${b.id}" aria-label="Stop">${ic('stop', 13)}</button>` : `<button class="send ${shut(b) ? 'off' : ''}" data-a="send" aria-label="Send">${ic('arrow-up', 15)}</button>`}</div></div>`;
}
export function chatView(b) {
  const note = offline(b) ? `<div class="banner">${ic('laptop', 15)}<span>${HOSTS[b.host]} is offline. You can write to ${b.name} when it is back.</span></div>` : b.paused ? `<div class="banner">${ic('status-paused', 15)}<span>${b.name} is paused. Its automations wait.</span>${btn(`pause|${b.id}`, 'Resume', 'secondary sm')}</div>` : '';
  return `${note}<div class="scroll" data-scroll="chat-${b.id}" data-bottom><div class="thread">${b.fresh ? `<div class="hello">${face(b, 96, { live: 1, state: 'hello' })}<h2>${b.name}</h2><p>Runs ${AGENTS[b.agent]} on ${HOSTS[b.host]}</p></div>` : ''}${stream(CHATS[b.id], b)}${S.typing[b.id] ? typing(b) : ''}</div></div>${composer(b)}`;
}

/* ── pull requests and changes ───────────────────────────── */
const prRow = (p) => `<div class="pr ${S.item === p.n ? 'on' : ''}"><button class="hit" data-a="thread|${p.n}">${ic(...prIcon(p))}<span class="two"><b>${p.t}</b><span>${p.id} · ${p.branch}${p.by ? ` · by ${p.by}` : ''}</span></span><span class="say ${p.say[1]}">${p.say[0]}</span>${diff(p.add, p.del)}<time>${p.age}</time></button>${ib(`ext|${p.id} on GitHub`, 'external', 'Open on GitHub', 'sm', 14)}</div>`;
export function prsView(b) {
  const l = prsHere(), sec = (t, x) => x.length ? `<section class="gsec"><h3 class="gt">${t}<span class="n">${x.length}</span></h3><div class="prs">${x.map(prRow).join('')}</div></section>` : '';
  if (!l.length) return `<div class="empty big">${ic('pull-request', 24)}<b>No pull requests yet</b><span>The ones ${b.name} opens or reviews show up here.</span></div>`;
  return `<div class="scroll" data-scroll="prs-${b.id}"><div class="thread prl">${sec('Opened', l.filter((x) => x.st !== 'merged' && !x.by))}${sec('To review', l.filter((x) => x.st !== 'merged' && x.by))}${sec('Merged', l.filter((x) => x.st === 'merged'))}</div></div>`;
}
export function changesView() {
  const l = changesHere(), t = l.find((x) => x.n === S.chg) || l[0];
  if (!t) return `<div class="empty big">${ic('branch', 24)}<b>No changes yet</b><span>Code a thread changes shows up here.</span></div>`;
  const k = codeOf(t.n), files = D.CHANGES[t.n];
  const file = ([path, add, del, lines]) => { const f = `f${t.n}${path}`, o = S.fold[f] ?? true, rest = add + del - lines.filter((x) => /^[+-]/.test(x)).length; return `<section class="dfile"><button data-a="fold|${f}|${o ? 0 : 1}" aria-expanded="${o}">${ic('chevron-down', 12, o ? '' : 'shut')}<b>${path.split('/').at(-1)}</b><span>${path.split('/').slice(0, -1).join('/')}</span>${diff(add, del)}</button>${o ? `<pre>${lines.map((x) => `<span class="${{ '+': 'a', '-': 'd', '@': 'h' }[x[0]] || ''}">${esc(x) || ' '}</span>`).join('')}${rest > 0 ? `<span class="h">${rest} more changed lines</span>` : ''}</pre>` : ''}</section>`; };
  return `<div class="wbar"><button class="chip" data-a="chgmenu">${stIcon(t.st, 14)}<span class="ct">${t.t}</span>${ic('chevron-down', 12)}</button><span class="faint">${files.length} ${files.length === 1 ? 'file' : 'files'}</span>${diff(k.add, k.del)}<span class="grow"></span>${k.pr ? btn(`ext|${k.pr.id} on GitHub`, k.pr.id, 'secondary sm', 'external') : ''}${S.item === t.n ? '' : btn(`thread|${t.n}`, 'Open thread', 'secondary sm', 'conversation')}</div><div class="scroll" data-scroll="chg-${t.n}"><div class="files">${files.map(file).join('')}</div></div>`;
}

/* ── memory, automations, settings ───────────────────────── */
function memoryPage(b) {
  return `<section class="gsec"><h3 class="gt">Soul<span class="end">${S.editSoul ? btn('soulcancel', 'Cancel', 'ghost sm') + btn('soulsave', 'Save', 'primary sm') : btn('souledit', 'Edit', 'ghost sm', 'pencil')}</span></h3>${S.editSoul ? `<textarea class="textarea soul-in" data-draft="soul" data-focus="soul">${esc(S.drafts.soul)}</textarea>` : `<div class="group soul">${esc(b.soul).replace(/\n/g, '<br>') || '<span class="faint">Nothing yet. Say who it is and how it should work.</span>'}</div>`}<p class="caption gn">Who ${b.name} is and how it works. Every thread starts by reading it.</p></section>
  ${group('Memory', b.mem.map((m, i) => `<div class="row compact mem"><span class="main"><span class="wrap body">${esc(m.x)}</span><span>${m.w}</span></span><span class="end">${ib(`forget|${i}`, 'x', 'Forget', 'sm', 14)}</span></div>`).join('') + `<label class="row compact">${ic('plus', 15, 'faint')}<input class="bare" placeholder="Add something to remember" data-draft="mem" data-focus="mem" data-enter="remember" value="${esc(S.drafts.mem || '')}"></label>`, '', `${b.name} adds to this as you work together.`)}`;
}
const runText = { done: '', failed: ' · last run failed', running: ' · running now' };
const autoRow = (a) => `<div class="row compact au"><button class="hit2" data-a="auto|${a.id}"><span class="ric">${ic('clock', 16)}</span><span class="main"><b>${esc(a.name)}</b><span>${a.w}${runText[a.runs[0]?.[0]] || ''}</span></span></button><span class="end">${sw(`autosw|${a.id}`, a.on, esc(a.name))}</span></div>`;
function autosPage(b) {
  const l = AUTOS.filter((a) => a.bot === b.id);
  return `<div>${btn('auto|', 'New automation', 'secondary sm', 'plus')}</div>${l.length ? `<div class="group">${l.map(autoRow).join('')}</div><p class="caption gn">Each run reports in the main chat.</p>` : `<div class="empty">${ic('bolt', 20)}<b>Nothing on a schedule</b><span>Tell ${b.name} what to do and when, or set it up here.</span></div>`}`;
}
function settingsPage(b) {
  const id = b.id;
  return `<div class="who-card">${face(b, 60, { live: 1 })}<input class="nm-in" aria-label="Name" value="${esc(b.name)}" data-blur="rename|${id}"></div>
  ${group('Runs on', row({ lead: `<span class="ric">${agentIcon(b.agent, 16)}</span>`, t: 'Agent', v: `${AGENTS[b.agent]}${b.model === 'Default' ? '' : `, ${b.model}`}`, a: `agentmenu|${id}`, menu: 1 }) + row({ i: 'shield', t: 'Access', s: D.PERMS[b.perm][1], v: D.PERMS[b.perm][0], a: `permmenu|${id}`, menu: 1 }) + row({ i: 'folder', t: 'Project', v: b.project || 'None', a: `projmenu|${id}`, menu: 1 }) + row({ i: 'laptop', t: 'Computer', s: 'Fixed once a bot is made', v: HOSTS[b.host] }))}
  ${group('Tell me', row({ t: 'When it needs me', end: sw('notify|needs', b.notify.needs, 'When it needs me') }) + row({ t: 'When a thread is done', end: sw('notify|done', b.notify.done, 'When a thread is done') }))}
  <div class="line">${btn(`pause|${id}`, b.paused ? 'Resume' : 'Pause')}${btn(`dlg|del|${id}`, `Delete ${b.name}`, 'danger-soft sm')}</div>`;
}
export const PAGES = { home: ['Threads', threadsPage], memory: ['Memory', memoryPage], autos: ['Automations', autosPage], settings: ['Settings', settingsPage] };
