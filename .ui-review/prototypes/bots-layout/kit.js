import { ICONS as SHARED } from '../zoes-bot/icons.js';
import '../zoes-bot/zoe-bot.js';

/* The app has no home or open folder icon yet, so these are new. */
const ICONS = { ...SHARED, 'folder-open': [SHARED.folder[0], '<path d="M3 17V7a3 3 0 0 1 3-3h2.7a2 2 0 0 1 1.4.6l1.3 1.3a2 2 0 0 0 1.4.6H17a3 3 0 0 1 3 3v.5M3.4 18.6 6 12.2A2.7 2.7 0 0 1 8.500 10.500H20a1.500 1.500 0 0 1 1.400 2.050l-2.300 5.850A2.600 2.600 0 0 1 16.700 20H4.500a1.200 1.200 0 0 1-1.100-1.400Z"/>'], home: [SHARED.blocks[0], '<path d="M4 10.6 10.7 4.7a2 2 0 0 1 2.6 0L20 10.6V18a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 18ZM9.5 20.5V15.5a1.5 1.5 0 0 1 1.5-1.5h2a1.5 1.5 0 0 1 1.5 1.5v5"/>'] };

export const ic = (n, s = 16, c = '') => { const i = ICONS[n]; if (!i) { console.error('no icon', n); return ''; } return `<svg class="ico ${c}" width="${s}" height="${s}" ${i[0]} aria-hidden="true">${i[1]}</svg>`; };
export const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
export const $ = (s, r = document) => r.querySelector(s);
export const $$ = (s, r = document) => [...r.querySelectorAll(s)];
export const face = (b, w = 28, o = {}) => `<zoe-bot class="${b.paused ? 'dim' : ''}" body="mint" light="mint" acc="none" ${o.live ? '' : 'still'} tight poke="off" state="${b.paused ? 'sleep' : o.state || 'idle'}" style="width:${w}px"></zoe-bot>`;
export const btn = (a, t, c = 'secondary sm', i = '') => `<button class="btn ${c}" data-a="${a}">${i ? ic(i, 14) : ''}${t}</button>`;
export const ib = (a, i, tip, c = '', s = 16) => `<button class="ib ${c}" data-a="${a}" data-tip="${tip}" aria-label="${tip}">${ic(i, s)}</button>`;
export const sw = (a, on, label) => `<button class="switch ${on ? 'on' : ''}" role="switch" aria-checked="${on}" aria-label="${label}" data-a="${a}"><i></i></button>`;
export const row = (o) => { const tag = o.a ? 'button' : 'div'; return `<${tag} class="row compact ${o.a ? 'click' : ''}" ${o.a ? `data-a="${o.a}"` : ''}>${o.i ? `<span class="ric">${ic(o.i, 16)}</span>` : o.lead || ''}<span class="main"><b>${o.t}</b>${o.s ? `<span class="wrap">${o.s}</span>` : ''}</span><span class="end">${o.v ? `<span class="val">${o.v}</span>` : ''}${o.end || ''}${o.a && !o.end ? ic(o.menu ? 'chevron-down' : 'chevron-right', 14, 'faint') : ''}</span></${tag}>`; };
export const group = (title, rows, end = '', note = '') => `<section class="gsec"><h3 class="gt">${title}<span class="end">${end}</span></h3><div class="group">${rows}</div>${note ? `<p class="caption gn">${note}</p>` : ''}</section>`;

/* menus: a second press on the trigger shuts it; a press outside shuts it and lets that press through */
let menuKey = null, shutKey = null;
export const shutMenu = () => { $('.menu.root')?.remove(); menuKey = null; };
export const menuOpen = () => !!menuKey;
export function menu(el, items, at) {
  const key = el?.dataset?.a || 'ctx';
  if (!at && shutKey === key) { shutKey = null; return; }
  shutMenu(); menuKey = key;
  const m = document.createElement('div'); m.className = 'menu root'; m.setAttribute('role', 'menu');
  m.innerHTML = items.filter(Boolean).map((i) => i === '-' ? '<hr>' : i.h ? `<div class="mh">${i.h}</div>` : `<button role="menuitem" class="mi ${i.danger ? 'danger' : ''} ${i.off ? 'off' : ''} ${i.s ? 'two' : ''}" data-a="${i.a}">${i.lead || (i.i ? ic(i.i, 15) : '')}<span class="mt"><span>${i.t}</span>${i.s ? `<small>${i.s}</small>` : ''}</span>${i.k ? `<span class="kbd"><i>${i.k}</i></span>` : i.on ? ic('check', 14, 'tick') : ''}</button>`).join('');
  document.body.append(m);
  const r = at ? { left: at.x, right: at.x, bottom: at.y - 4, top: at.y } : el.getBoundingClientRect(), w = m.offsetWidth, h = m.offsetHeight;
  const up = r.bottom + 6 + h > innerHeight - 8;
  m.style.left = Math.max(8, Math.min(r.left, innerWidth - w - 8)) + 'px';
  m.style.top = Math.max(8, up ? r.top - h - 6 : r.bottom + 6) + 'px';
  m.style.transformOrigin = `${up ? 'bottom' : 'top'} left`;
}
document.addEventListener('pointerdown', (e) => {
  shutKey = null;
  if (menuKey && !e.target.closest('.menu')) { shutKey = menuKey; shutMenu(); }
}, true);

let toastT;
export function toast(x, undo) {
  $('.toast')?.remove(); clearTimeout(toastT);
  const t = document.createElement('div'); t.className = 'toast'; t.setAttribute('role', 'status');
  t.innerHTML = `${ic('circle-check', 15)}<span>${x}</span>${undo ? '<button class="btn sm ghost">Undo</button>' : ''}`;
  if (undo) $('.btn', t).onclick = () => { t.remove(); undo(); };
  document.body.append(t); toastT = setTimeout(() => t.remove(), 4200);
}
let tipT;
document.addEventListener('pointerover', (e) => {
  const el = e.target.closest('[data-tip]'); clearTimeout(tipT); $('.tooltip')?.remove(); if (!el) return;
  tipT = setTimeout(() => { if (!el.isConnected || menuKey) return; const t = document.createElement('div'); t.className = 'tooltip'; t.textContent = el.dataset.tip; document.body.append(t);
    const r = el.getBoundingClientRect(); t.style.left = Math.max(6, Math.min(r.left + r.width / 2 - t.offsetWidth / 2, innerWidth - t.offsetWidth - 6)) + 'px'; t.style.top = (r.bottom + 34 > innerHeight ? r.top - 30 : r.bottom + 6) + 'px'; }, 450);
});
document.addEventListener('pointerdown', () => { clearTimeout(tipT); $('.tooltip')?.remove(); }, true);
