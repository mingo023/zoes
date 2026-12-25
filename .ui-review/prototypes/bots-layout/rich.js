// What a message can hold besides plain words. The samples in data.js are written with these; the app gets them from markdown.
import { ic, esc } from './kit.js';

/* A link is led by what it opens: a pull request in its state's colour, GitHub, or the web. */
const PR = { merged: ['merge', 'st-merged'], open: ['pull-request', 'st-done'], draft: ['pull-request-draft', 'faint'] };
const lead = (url) => /github\.com\/[^/]+\/[^/]+\/pull\//.test(url) ? 'pull-request' : /github\.com/.test(url) ? 'github-mark' : 'globe';
const short = (url) => { const u = url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, ''), p = u.split('/'); return u.length <= 44 || p.length < 3 ? u : `${p[0]}/…/${p.at(-1)}`; };
/* The icon never ends a line on its own, and a long address still breaks. */
export const link = (url, text, st) => { const [i, c] = PR[st] || [lead(url), ''], t = text || short(url), n = Math.min(t.length, t.search(/ |$/), 8); return `<a class="lnk" href="${esc(url)}" data-tip="${esc(url)}"><span class="nb">${ic(i, 13, c)}${esc(t.slice(0, n))}</span>${esc(t.slice(n))}</a>`; };
export const pr = (n, st, repo = 'usezoes/zoes') => link(`https://github.com/${repo}/pull/${n}`, `#${n}`, st);

/* What you type stays as you typed it; only addresses, `code` and > lines are drawn. */
export const mine = (x) => esc(x).split('\n').map((l) => l.startsWith('&gt; ') ? `<blockquote>${l.slice(5)}</blockquote>` : l + '\n').join('').trimEnd()
  .replace(/`([^`\n]+)`/g, '<code>$1</code>').replace(/https?:\/\/[^\s<]+[^\s<.,)]/g, (u) => link(u.replace(/&amp;/g, '&')));

const KEY = /\b(func|fun|val|class|return|if|else|data|import|const|let|function|await|for|in|when)\b/g;
const paint = (x) => esc(x).replace(/(\/\/[^\n]*)|(&quot;.*?&quot;)|\b(\d+)\b/g, (m, c, s) => `<i class="${c ? 'c' : s ? 's' : 'n'}">${m}</i>`).replace(/(<i.*?<\/i>)|([^<]+)/g, (m, t) => t || m.replace(KEY, '<i class="kw">$1</i>'));
export const code = (lang, x) => `<div class="cb"><div class="cb-h"><span>${lang}</span><button class="ib sm" data-a="wrap" data-tip="Wrap lines" aria-label="Wrap lines">${ic('text-wrap', 13)}</button><button class="ib sm" data-a="copied" data-tip="Copy" aria-label="Copy">${ic('copy', 13)}</button></div><pre>${lang === 'text' ? esc(x) : paint(x)}</pre></div>`;
export const table = (head, rows, num = []) => { const r = (l, t) => `<tr>${l.map((c, i) => `<${t}${num.includes(i) ? ' class="num"' : ''}>${c}</${t}>`).join('')}</tr>`; return `<div class="tw"><table><thead>${r(head, 'th')}</thead><tbody>${rows.map((x) => r(x, 'td')).join('')}</tbody></table></div>`; };
export const tasks = (l) => `<ul class="tasks">${l.map(([on, x]) => `<li class="${on ? 'on' : ''}"><i role="checkbox" aria-checked="${!!on}" aria-disabled="true">${on ? ic('check', 11) : ''}</i><span>${x}</span></li>`).join('')}</ul>`;

/* Mermaid: the card the session chat draws. Press it to see it large. */
const card = (svg, name) => `<div class="mmd"><button class="mmd-b" data-a="zoom" aria-label="Open the diagram: ${name}">${svg}</button><span class="mmd-t"><button class="ib sm" data-a="copied" data-tip="Copy source" aria-label="Copy source">${ic('copy', 13)}</button><button class="ib sm" data-a="zoom" data-tip="Open large" aria-label="Open large">${ic('fullscreen', 13)}</button></span></div>`;
export const broken = (why, src) => `<div class="mmd bad"><b>${why}</b><pre>${esc(src)}</pre></div>`;
const svg = (w, h, x) => `<svg class="dia" viewBox="0 0 ${w} ${h}" width="${w}" role="img">${x}</svg>`;
const box = (x, y, w, h, t) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="5"/><text x="${x + w / 2}" y="${y + h / 2 + 4}">${t}</text>`;
const tip = (x, y, d) => `<path class="tip" d="${{ r: `M${x} ${y}l-8 -4v8z`, l: `M${x} ${y}l8 -4v8z`, d: `M${x} ${y}l-4 -8h8z` }[d]}"/>`;
/* Lines are [from, to, words, dashed]. */
export function sequence(name, who, lines, step = 150) {
  const w = who.length * step, h = 104 + lines.length * 38, cx = (i) => step * i + step / 2, end = h - 36;
  return card(svg(w, h, who.map((t, i) => `<path class="life" d="M${cx(i)} 35V${end}"/>${box(cx(i) - 48, 1, 96, 34, t)}${box(cx(i) - 48, end, 96, 34, t)}`).join('')
    + lines.map(([a, b, t, dash], i) => { const y = 72 + i * 38, r = b > a; return `<path class="arr ${dash ? 'dash' : ''}" d="M${cx(a)} ${y}H${cx(b) + (r ? -7 : 7)}"/>${tip(cx(b), y, r ? 'r' : 'l')}<text x="${(cx(a) + cx(b)) / 2}" y="${y - 7}">${t}</text>`; }).join('')), name);
}
export function flow(name, l) {
  let x = 1; const out = l.map((t, i) => { const w = t.length * 6.9 + 26, at = x; x += w + 34; return box(at, 1, w, 34, t) + (i < l.length - 1 ? `<path class="arr" d="M${at + w} 18H${x - 7}"/>${tip(x, 18, 'r')}` : ''); }).join('');
  return card(svg(x - 33, 36, out), name);
}

/* Bare words around a list are paragraphs, as markdown makes them. */
export const body = (x) => x.replace(/^(?!<(?:p|h\d|ul|ol|div|blockquote)\b)[\s\S]+?(?=<ul>|$)/, '<p>$&</p>').replace(/<\/ul>([^<][\s\S]*)$/, '</ul><p>$1</p>');
