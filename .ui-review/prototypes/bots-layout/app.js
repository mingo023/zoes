import { S, B, T, BOTS, FOLDERS, THREADS } from './parts.js';
import { A, onDraw } from './actions.js';
import { shell } from './shells.js';
import { dialog } from './dialogs.js';
import { step, playBar } from './play.js';
import { $, $$, shutMenu, menuOpen } from './kit.js';

const stage = $('#stage'), dlg = $('#dialogs'), scrolls = {}, q = new URLSearchParams(location.search);
document.documentElement.dataset.theme = q.get('theme') || 'dark';
let dlgKey = null;

/* Redraws from state, keeping scroll, focus and the caret. */
export function render() {
  const f = document.activeElement, fk = S.focus || f?.dataset?.focus, sel = f?.dataset?.focus && !S.focus ? [f.selectionStart, f.selectionEnd] : null; S.focus = null;
  $$('[data-scroll]').forEach((e) => { scrolls[e.dataset.scroll] = 'bottom' in e.dataset && e.scrollHeight - e.scrollTop - e.clientHeight < 40 ? 'end' : e.scrollTop; });
  if (S.item && !T(S.item)) S.item = null;
  stage.innerHTML = shell() + playBar();
  const k = S.dialog && S.dialog.k + (S.dialog.id || ''); dlg.innerHTML = S.dialog ? dialog(S.dialog) : ''; if (k && k === dlgKey) $('.scrim', dlg).classList.add('still'); dlgKey = k;
  $$('[data-scroll]').forEach((e) => { const p = scrolls[e.dataset.scroll]; if ('bottom' in e.dataset && (p === undefined || p === 'end')) e.scrollTop = e.scrollHeight; else if (p && p !== 'end') e.scrollTop = p; });
  const t = fk && $$(`[data-focus="${CSS.escape(fk)}"]`).at(-1);
  if (t) { t.focus({ preventScroll: true }); sel ? t.setSelectionRange(...sel) : t.setSelectionRange(t.value.length, t.value.length); }
  else if (S.dialog && !dlg.contains(document.activeElement)) ($('input,textarea', dlg) || $('.btn.primary', dlg) || $('.btn', dlg))?.focus({ preventScroll: true });
}
onDraw(render);
export function run(spec, el, ev) { const [k, a, b, c] = spec.split('|'); if (!A[k]) return console.error('no action', spec); if (A[k](a, b, el, ev, c) !== false) render(); }

document.addEventListener('click', (e) => {
  const url = e.target.closest('a.lnk'); if (url) { e.preventDefault(); return run(`ext|${url.getAttribute('href')}`); }
  const el = e.target.closest('[data-a]'); if (!el) return; const stop = e.target.closest('[data-stop]'); if (stop && el.contains(stop)) return;
  const inMenu = el.closest('.menu.root'); run(el.dataset.a, el, e); if (inMenu?.isConnected) shutMenu();
});
document.addEventListener('contextmenu', (e) => { const el = e.target.closest('[data-ctx]'); if (!el) return; e.preventDefault(); run(el.dataset.ctx, el, e); });
document.addEventListener('input', (e) => { const d = e.target.dataset; if (d.draft) { S.drafts[d.draft] = e.target.value; if (e.target.closest('.composer2')) render(); } else if (d.din) { S.dialog[d.din] = e.target.value; render(); } });
document.addEventListener('focusout', (e) => { const b = e.target.dataset?.blur; if (b) { A.rename(b.split('|')[1], null, e.target); setTimeout(render); } });
document.addEventListener('keydown', (e) => {
  const d = e.target.dataset || {};
  if (e.key === 'Escape') { if (menuOpen()) shutMenu(); else if (S.dialog) run('shut'); else if (S.item) run('back'); return; }
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { if (d.send) { e.preventDefault(); const p = e.target.closest('.composer2')?.querySelector('.pop button'); p ? run(p.dataset.a, p, e) : run(d.send); } else if (d.enter) { e.preventDefault(); run(d.enter); } else if (d.blur) e.target.blur(); }
  if (S.dialog && e.key === 'Tab') { const l = $$('button:not(.disabled),input,textarea', dlg), at = l.indexOf(document.activeElement); if (e.shiftKey ? at <= 0 : at === l.length - 1) { e.preventDefault(); l.at(e.shiftKey ? -1 : 0).focus(); } }
});

/* Drag a bot onto a folder, or onto another bot to land before it. */
let drag = null; const unmark = () => $$('.drop').forEach((x) => x.classList.remove('drop'));
document.addEventListener('dragstart', (e) => { const el = e.target.closest?.('[data-drag]'); if (el) { drag = el.dataset.drag; e.dataTransfer.effectAllowed = 'move'; } });
document.addEventListener('dragover', (e) => { if (!drag) return; unmark(); const to = e.target.closest('[data-drop]'); if (!to) return; e.preventDefault(); (e.target.closest('[data-drag]') || to).classList.add('drop'); });
document.addEventListener('drop', (e) => { const to = drag && e.target.closest('[data-drop]'); if (!to) return; e.preventDefault(); run(`move|${drag}|${to.dataset.drop}|${e.target.closest('[data-drag]')?.dataset.drag || ''}`); drag = null; });
document.addEventListener('dragend', () => { drag = null; unmark(); });

/* ?state=empty|loading|lost, ?bot=, ?thread=, ?screen=home, ?theme=light, ?do=<action>,…, ?play */
const st = q.get('state');
if (st === 'empty') { BOTS.length = THREADS.length = FOLDERS.length = 0; S.bot = null; } if (st === 'loading') S.loading = true; if (st === 'lost') S.lost = true;
if (B(q.get('bot'))) A.bot(q.get('bot')); if (T(q.get('thread'))) A.thread(q.get('thread')); if (q.get('screen') === 'home') S.screen = 'home';
if (q.has('play')) for (let i = 0; i <= +q.get('play'); i++) step(i);
q.get('do')?.split(',').forEach((x) => run(x));
render();
window.__proto = { S, A, run, render };
