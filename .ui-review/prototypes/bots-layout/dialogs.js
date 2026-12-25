import * as D from './data.js';
import { S, B, T, AUTOS, HOSTS, agentIcon } from './parts.js';
import { ic, esc, face, btn, ib } from './kit.js';

export const FCOLORS = ['#3b76f6', '#e5484d', '#30a46c', '#f5a524', '#8e6cef', '#8b8d98'];
export const WHEN = ['Every hour', 'Every day at 09:00', 'Every day at 18:00', 'Weekdays at 09:00', 'Mondays at 09:00'];
const wrap = (t, sub, body, foot = '', cls = '') => `<div class="scrim" data-a="shut"><div class="dialog ${cls}" role="dialog" aria-modal="true" aria-label="${esc(t)}" data-stop><div class="dialog-h"><div><h2>${t}</h2>${sub ? `<p>${sub}</p>` : ''}</div>${ib('shut', 'x', 'Close', 'close')}</div><div class="dialog-b" data-scroll="dlg">${body}</div>${foot ? `<div class="dialog-f">${foot}</div>` : ''}</div></div>`;
const cancel = btn('shut', 'Cancel', 'ghost');
const name = (ph, enter) => `<input class="input" placeholder="${ph}" data-din="name" data-focus="d-name" data-enter="${enter}" value="${esc(S.dialog.name)}">`;
const field = (t, x, hint = '') => `<div class="field"><label>${t}</label>${x}${hint ? `<span class="hint">${hint}</span>` : ''}</div>`;
const pop = (a, i, t) => `<button class="popup" data-a="${a}">${i}<span>${t}</span>${ic('chevron-down', 13)}</button>`;

const V = {
  newbot: (d) => wrap('New bot', '', `<div class="ward">${face({}, 84, { live: 1 })}</div>${field('Name', name('Scout', 'make'))}${field('What is it for?', `<textarea class="textarea short" placeholder="Take bug reports for app-android, find the cause and fix them" data-din="job" data-focus="d-job">${esc(d.job)}</textarea>`, 'This starts its soul. You can change it later.')}
    <div class="two-f">${field('Computer', pop('pick|host', ic(d.host === 'mac' ? 'laptop' : 'server', 14), HOSTS[d.host]))}${field('Project', pop('pick|project', ic('folder', 14), d.project || 'None'))}${field('Agent', pop('pick|agent', agentIcon(d.agent, 14), D.AGENTS[d.agent]))}${field('Access', pop('pick|perm', ic('shield', 14), D.PERMS[d.perm][0]))}</div>`, `<span class="end">${cancel}${btn('make', 'Create', 'primary' + (d.name.trim() ? '' : ' disabled'))}</span>`, 'nb'),
  auto(d) {
    const a = AUTOS.find((x) => x.id === d.id), runs = a?.runs || [];
    return wrap(a ? 'Edit automation' : 'New automation', a ? '' : `For ${B(S.bot).name}. You can also just ask for it in the chat.`, `${field('Name', name('Morning bug digest', 'autosave'))}${field('When', pop('pick|w', ic('clock', 14), d.w))}${field('Do', `<textarea class="textarea short" placeholder="Read the new bug reports and tell me which ones matter" data-din="x" data-focus="d-x">${esc(d.x)}</textarea>`)}${runs.length ? field('Last runs', `<div class="group">${runs.map(([st, w, n]) => `<${T(n) ? `button data-a="fromrun|${n}"` : 'div'} class="row compact ${T(n) ? 'click' : ''}"><span class="ric">${st === 'running' ? ic('spinner', 15, 'spin st-working') : ic(st === 'failed' ? 'circle-x' : 'circle-check', 15, st === 'failed' ? 'st-failed' : 'st-done')}</span><span class="main"><b>${w}</b></span><span class="end">${T(n) ? `<span class="val">${T(n).t}</span>${ic('chevron-right', 14, 'faint')}` : ''}</span></${T(n) ? 'button' : 'div'}>`).join('')}</div>`) : ''}`,
      `${a ? btn(`autodel|${a.id}`, 'Delete', 'ghost') + btn(`runnow|${a.id}`, 'Run now', 'ghost', 'play') : ''}<span class="end">${cancel}${btn('autosave', a ? 'Save' : 'Turn on', 'primary' + (d.x.trim() ? '' : ' disabled'))}</span>`, 'nb');
  },
  folder: (d) => wrap(d.id ? 'Folder' : 'New folder', '', `${field('Name', name('Product', 'foldsave'))}<div class="face-colors fcs">${FCOLORS.map((c) => `<button class="face-c ${d.color === c ? 'on' : ''}" style="--c:${c}" data-a="dset|color|${c}" aria-label="Color ${c}"></button>`).join('')}</div>`, `<span class="end">${cancel}${btn('foldsave', d.id ? 'Save' : 'Create', 'primary' + (d.name.trim() ? '' : ' disabled'))}</span>`, 'sm'),
  zoom: (d) => wrap('Diagram', '', d.svg, '', 'zoomed'),
  rename: (d) => wrap('Rename thread', '', name('', 'renamesave'), `<span class="end">${cancel}${btn('renamesave', 'Rename', 'primary')}</span>`, 'sm'),
  del: (d) => wrap(`Delete ${B(d.id).name}?`, `Its chat, threads, memory and automations go. Branches and pull requests stay.`, '', `<span class="end">${cancel}${btn('delbot|' + d.id, 'Delete', 'danger')}</span>`, 'sm bare'),
};
export const dialog = (d) => V[d.k](d);
