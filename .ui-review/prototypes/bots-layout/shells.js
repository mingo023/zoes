// The window: the rail, then either today's sessions screen (Home) or the bots module.
import { SESSIONS } from './data.js';
import { S, B, T, BOTS, FOLDERS, PAGES, needs, botLine, tabsOf, tabAt, chatView, prsView, changesView, threadView, stIcon, modelChip } from './parts.js';
import { ic, esc, face, btn, ib } from './kit.js';

const lights = '<div class="lights"><i></i><i></i><i></i></div>';
const slot = (a, i, t, on, dot) => `<button class="slot ${on ? 'on' : ''}" data-a="${a}" data-tip="${t}" aria-label="${t}">${ic(i, 18)}${dot ? '<i class="bd wait"></i>' : ''}</button>`;
const rail = () => `<nav class="rail" aria-label="Pages">${slot('screen|home', 'home', 'Home', S.screen === 'home')}${slot('today|Activity', 'radar', 'Activity')}${slot('today|Board', 'blocks', 'Board')}${slot('today|Automations', 'bolt', 'Automations')}${slot('screen|bots', 'bot', 'Bots', S.screen === 'bots', !S.loading && needs())}<span class="grow"></span>${slot('today|Settings', 'settings', 'Settings')}</nav>`;
const lost = () => S.lost ? `<div class="banner bad flat">${ic('circle-x', 15)}<span>Lost the connection to Zoes on this Mac. Trying again…</span>${btn('retry', 'Try now')}</div>` : '';

/* ── home: the sessions screen as it is today ────────────── */
function home() {
  const at = S.ses, proj = SESSIONS.find(([, l]) => l.some((s) => s[0] === at))?.[0];
  const list = SESSIONS.map(([p, l]) => `<div class="pj">${ic('folder', 15)}<span>${p}</span></div>${l.map(([n, st, a, d]) => `<div class="ses ${at === n && proj === p ? 'on' : ''}"><button class="hit" data-a="ses|${n}"><i class="gd ${st}"></i><span class="t">${n}</span>${a ? `<span class="diff"><i>+${a}</i> <u>−${d}</u></span>` : ''}</button></div>`).join('')}`).join('');
  return `<aside class="sb"><div class="sb-top"><button class="mach" data-a="today|All machines">All machines${ic('chevron-down', 12)}</button>${ib('today|Inbox', 'inbox', 'Inbox')}</div><button class="nav" data-a="today|New session">${ic('compose', 15)}<span>New session</span><kbd>⌘N</kbd></button><div class="sb-s" data-scroll="sb-h"><div class="sh"><span>Sessions</span></div>${list}</div></aside>
  <main class="mc"><div class="tbar"><div class="tbs"><div class="tb on"><button data-a="noop">${ic('claude', 15, 'ag-claude')}<span>${at}</span></button></div></div></div>${lost()}<section class="cc"><div class="scroll"><div class="thread"><div class="m me"><div class="bubble">Keep the handoff when the app restores from the background</div></div><div class="m tx">The restore path reads the cached state before the handoff arrives. I moved the read behind it and added a test.</div></div></div><div class="composer2"><div class="cbox"><textarea rows="1" placeholder="Message Claude Code" data-draft="home" data-focus="home">${esc(S.drafts.home || '')}</textarea><div class="crow"><span class="cbtn">${ic('claude', 14, 'ag-claude')}Opus 5.6</span><span class="grow"></span><button class="send" data-a="today|Sending" aria-label="Send">${ic('arrow-up', 15)}</button></div></div></div></section></main>`;
}

/* ── bots ────────────────────────────────────────────────── */
const sk = (w, c = '') => `<i class="sk ${c}" style="width:${w}"></i>`;
const waiting = () => `<aside class="sb bots"><div class="sb-top"><b class="ttl">Bots</b></div>${['58%', '44%', '66%'].map((w) => `<div class="br"><span class="hit">${sk('30px', 'rd')}<span class="two">${sk(w)}${sk('38%', 'lo')}</span></span></div>`).join('')}</aside><main class="mc" aria-busy="true" aria-label="Loading"><div class="tbar"></div><div class="thread skl">${sk('46%', 'me')}${sk('88%')}${sk('74%')}${sk('100%', 'cd')}${sk('62%')}</div></main>`;
const none = () => `<div class="empty big">${face({}, 84)}<b>Make your first bot</b><span>Give it a job. You talk to it in one chat, and it starts a thread for each piece of work.</span><div class="actions">${btn('dlg|newbot', 'New bot', 'primary sm', 'plus')}</div></div>`;
const tabFace = (t, b) => t === 'chat' ? face(b, 18) + `<span>${b.name}</span>` : t === 'prs' ? ic('pull-request', 15) + '<span>Pull requests</span>' : t === 'changes' ? ic('branch', 15) + '<span>Changes</span>' : stIcon(T(t.slice(2)).st, 14) + `<span>${T(t.slice(2)).t}</span>`;
const botRow = (b) => { const on = b.id === S.bot && !S.all; return `<div class="br ${on ? 'on' : ''}" draggable="true" data-drag="${b.id}" data-ctx="botmenu|${b.id}"><button class="hit" data-a="bot|${b.id}">${face(b, 32)}<span class="two"><span class="l1"><b>${esc(b.name)}</b><time>${b.when}</time></span><span class="l2"><span class="ln">${botLine(b)}</span>${b.unread ? '<i class="unread" role="img" aria-label="Unread"></i>' : ''}</span></span></button><span class="ha">${ib(`botmenu|${b.id}`, 'more', 'More', 'sm', 14)}</span></div>`; };
function folder(f) {
  const l = BOTS.filter((b) => b.folder === f.id);
  return `<section class="fold" data-drop="${f.id}"><div class="fold-h" data-ctx="foldermenu|${f.id}"><button data-a="folder|${f.id}" aria-expanded="${f.open}"><span class="fi ${f.open ? '' : 'shut'}" style="color:${f.color}">${ic(f.open ? 'folder-open' : 'folder', 16)}</span><b>${esc(f.name)}</b>${ic(f.open ? 'chevron-down' : 'chevron-right', 13, 'faint')}<span class="grow"></span>${f.open ? '' : `${l.some((b) => needs(b.id)) ? '<i class="wd"></i>' : ''}<span class="n">${l.length}</span>`}</button><span class="ha">${ib(`foldermenu|${f.id}`, 'more', 'Folder', 'sm', 14)}</span></div>${f.open ? l.map(botRow).join('') || '<p class="drophint">Drag bots here</p>' : ''}</section>`;
}
function allBots() {
  const card = (b) => `<button class="bc" data-a="bot|${b.id}">${face(b, 44)}<span class="two"><span class="l1"><b>${esc(b.name)}</b><time>${b.when}</time></span><span class="l2"><span class="ln">${botLine(b)}</span>${b.unread ? '<i class="unread"></i>' : ''}</span></span></button>`;
  const sec = (t, l) => l.length ? `<section class="gsec">${t ? `<h3 class="gt">${esc(t)}<span class="n">${l.length}</span></h3>` : ''}<div class="bcs">${l.map(card).join('')}</div></section>` : '';
  return `<div class="scroll" data-scroll="all"><div class="allb">${FOLDERS.map((f) => sec(f.name, BOTS.filter((b) => b.folder === f.id))).join('')}${sec(FOLDERS.length ? 'Not in a folder' : '', BOTS.filter((b) => !b.folder))}</div></div>`;
}
function bots() {
  if (S.loading) return waiting();
  const b = B(S.bot), at = tabAt();
  const side = `<aside class="sb bots"><div class="sb-top"><b class="ttl">Bots</b>${b ? ib('all', 'layout-grid', 'All bots', S.all ? 'on' : '') + ib('dlg|folder', 'folder-plus', 'New folder') : ''}${ib('dlg|newbot', 'plus', 'New bot')}</div><div class="sb-s" data-scroll="sb" data-drop="">${BOTS.length ? FOLDERS.map(folder).join('') + BOTS.filter((x) => !x.folder).map(botRow).join('') : '<p class="caption pad">No bots yet</p>'}</div></aside>`;
  if (!b) return `${side}<main class="mc"><div class="tbar"></div>${lost()}${none()}</main>`;
  if (S.all) return `${side}<main class="mc"><div class="tbar"><span class="tt">All bots</span></div>${lost()}${allBots()}</main>`;
  const tabs = tabsOf().map((t) => `<div class="tb ${at === t ? 'on' : ''}"><button data-a="tab|${t}">${tabFace(t, b)}</button>${t === 'chat' ? '' : ib('shuttab|' + t, 'x', 'Close', 'sm', 12)}</div>`).join('') + ib('newtab', 'plus', 'Open a tab', 'sm nt', 15);
  const main = at === 'prs' ? prsView(b) : at === 'changes' ? changesView() : at === 'chat' ? chatView(b) : `<div class="tv">${threadView(+at.slice(2), true)}</div>`;
  const panel = S.item ? threadView(S.item)
    : `<header class="pnh">${Object.entries(PAGES).map(([k, [t]]) => `<button class="${S.page === k ? 'on' : ''}" data-a="page|${k}">${t}</button>`).join('')}<span class="grow"></span>${ib('side', 'x', 'Close panel', 'sm', 14)}</header><div class="pb" data-scroll="p-${b.id}-${S.page}">${PAGES[S.page][1](b)}</div>`;
  return `${side}<main class="mc"><div class="tbar"><div class="tbs">${tabs}</div><span class="grow"></span>${at === 'chat' ? modelChip(b) : ''}${ib('side', 'sidebar', S.side ? 'Hide panel' : 'Show panel', S.side ? 'on flip' : 'flip')}</div>${lost()}<section class="cc">${main}</section></main>${S.side ? `<aside class="pn ${S.item ? 'wide' : ''}">${panel}</aside>` : ''}`;
}
export const shell = () => `<div class="window w1">${lights}${rail()}${S.screen === 'home' ? home() : bots()}</div>`;
