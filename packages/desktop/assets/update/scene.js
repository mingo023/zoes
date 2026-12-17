const sprites = document.querySelector("#sprites");

function sprite(ctx, id, size, happy, blink) {
  id += happy ? 12 : blink ? 24 : 0;
  ctx.drawImage(sprites, id % 6 * 160, Math.floor(id / 6) * 160, 160, 160, -size / 2, -.54 * size, size, size);
}

function shower(w, h) {
  const size = Math.min(w / 7, h / 7.4, 108);
  const count = Math.min(72, Math.round(.35 * w * h / (size * size)));
  const bots = Array.from({ length: count }, (_, i) => {
    const id = i % 11;
    const r = size * (.34 + Math.random() * .28);
    return {
      id: id < 7 ? id : id + 1, blink: .7 + Math.random(),
      r, x: r + Math.random() * (w - 2 * r), y: -2 * r,
      vx: (Math.random() - .5) * size * 3, vy: h * .5,
      angle: Math.random() - .5, spin: Math.random() * 4 - 2, squash: 0,
    };
  });
  let elapsed = 0;
  const dt = 1 / 120;
  function step() {
    elapsed += dt;
    const n = Math.min(count, Math.ceil(elapsed * count / .98));
    for (let i = 0; i < n; i++) {
      const a = bots[i];
      a.vy += h * 6.4 * dt;
      a.vx *= .993;
      a.x += a.vx * dt;
      a.y += a.vy * dt;
      a.angle += a.spin * dt;
      a.spin += (-a.angle * 19 - a.spin * 4) * dt;
      a.squash *= .86;
      for (let j = 0; j < i; j++) {
        const b = bots[j];
        const dx = a.x - b.x, dy = a.y - b.y;
        const d = Math.sqrt(dx * dx + dy * dy);
        const overlap = a.r + b.r - d;
        if (overlap <= 0 || !d) continue;
        const nx = dx / d, ny = dy / d;
        const share = b.r ** 2 / (a.r ** 2 + b.r ** 2);
        const impulse = Math.max(0, (b.vx - a.vx) * nx + (b.vy - a.vy) * ny) * 1.32;
        a.x += nx * overlap * share;
        a.y += ny * overlap * share;
        b.x -= nx * overlap * (1 - share);
        b.y -= ny * overlap * (1 - share);
        a.vx += nx * impulse * share;
        a.vy += ny * impulse * share;
        b.vx -= nx * impulse * (1 - share);
        b.vy -= ny * impulse * (1 - share);
        const turn = nx * Math.max(0, impulse / h - .33) * .78;
        a.spin += turn;
        b.spin -= turn;
      }
      if (a.x < a.r || a.x > w - a.r) {
        a.x = Math.max(a.r, Math.min(w - a.r, a.x));
        a.vx *= -.5;
      }
      if (a.y > h - a.r) {
        a.y = h - a.r;
        a.squash = Math.max(a.squash, Math.min(.21, a.vy / (h * 15)));
        a.vy *= -.38;
        a.vx *= .9;
      }
    }
  }
  return (ctx, time, sweep, sinceReady) => {
    while (elapsed < Math.min(2, time)) step();
    for (const bot of bots) {
      if (bot.y < -bot.r) continue;
      const { r, x, y, angle, squash } = bot;
      ctx.save();
      const cheer = Math.min(1, Math.max(0, (sinceReady - 190 * x / w) / 280));
      const happy = cheer > 0 || squash > .04;
      const blink = time >= bot.blink && time < bot.blink + .09;
      ctx.translate(x, y + squash * r - Math.sin(cheer * Math.PI) * r * .33);
      if (sweep > 0) {
        const side = x < w / 2 ? -1 : 1;
        const delay = .52 * Math.hypot(x - w / 2, h - y) / Math.hypot(w / 2, h);
        const p = progress((sweep - delay) / .56);
        ctx.translate(side * (w / 2 + 2 * r) * p, -Math.sin(p * Math.PI) * (.52 * h - Math.abs(x / w - .5) * h));
        ctx.rotate(side * p * 4);
      }
      ctx.rotate(angle);
      ctx.scale(1 + squash, 1 - squash);
      sprite(ctx, bot.id, 2.68 * r, happy, blink);
      ctx.restore();
    }
  };
}

const progress = t => Math.min(1, Math.max(0, t));

function peek(ctx, x, top, size, ms, sinceReady, exit) {
  const rise = progress((ms - 960) / 310);
  if (!rise || exit >= 1) return;
  const hop = Math.sin(Math.PI * progress(sinceReady / 350));
  const blink = ms % 2200 > 1430 && ms % 2200 < 1530;
  ctx.save();
  ctx.translate(x, top);
  ctx.beginPath();
  ctx.rect(-size, -size * 1.2, size * 2, size * 1.2 + 1);
  ctx.clip();
  ctx.translate(0, ((1 - rise) ** 2 + exit ** 2 - .18 - hop * .26) * size);
  ctx.rotate(-.1 + .13 * Math.sin(ms / 220));
  sprite(ctx, 7, size, sinceReady >= 0, blink);
  ctx.restore();
}

const bridge = window.webkit.messageHandlers.update;
const badge = document.querySelector("#status");
const veil = document.querySelector("#veil");
const reduced = window.reduced || matchMedia("(prefers-reduced-motion: reduce)").matches;
const start = performance.now();
let readyAt = Infinity;

function dither() {
  const bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
  veil.width = Math.ceil(innerWidth / 2);
  veil.height = Math.ceil(innerHeight / 2);
  const { width: w, height: h } = veil;
  const ctx = veil.getContext("2d");
  ctx.fillStyle = "#ac94ff68";
  for (let x = 0; x < w; x++) {
    const u = x / w;
    const crest = .47 + .15 * Math.sin(7 * u - 1) + .09 * Math.sin(12 * u + .9);
    for (let y = 0; y < h; y++) {
      const distance = Math.abs(y / h - crest);
      const density = (.21 + .5 * Math.abs(u - .5)) * Math.exp(-distance * 8);
      const coverage = density * 16 - bayer[(y % 4) * 4 + x % 4];
      if (coverage <= 0) continue;
      ctx.globalAlpha = Math.min(1, coverage);
      ctx.fillRect(x, y, 1, 1);
    }
  }
}

function finishUpdate() {
  if (reduced) {
    bridge.postMessage("done");
    return;
  }
  readyAt = Math.max(start + 1450, performance.now());
}

function run() {
  const w = innerWidth, h = innerHeight;
  const scale = Math.min(2, devicePixelRatio);
  const ctx = document.querySelector("#rain").getContext("2d");
  const stars = document.querySelector("#stars");
  for (const canvas of [stars, ctx.canvas]) {
    canvas.width = w * scale;
    canvas.height = h * scale;
  }
  ctx.scale(scale, scale);
  const burst = starfield(stars, scale);
  const draw = shower(w, h);
  document.body.classList.add("animate");
  function tick(now) {
    const sinceReady = now - readyAt;
    const sweep = progress((sinceReady - 280) / 1100);
    if (sinceReady >= 0 && !badge.classList.contains("done")) {
      badge.classList.add("done");
      badge.textContent = "Zoes updated";
    }
    const exit = progress((sweep - .12) / .22);
    badge.style.opacity = 1 - exit;
    ctx.clearRect(0, 0, w, h);
    draw(ctx, (now - start) / 1000, sweep, sinceReady);
    peek(ctx, w / 2, h * .33 - 21, Math.min(h * .16, 98), now - start, sinceReady, exit);
    if (sweep > 0) {
      const radius = Math.hypot(w / 2, h) * 1.4 * sweep ** 1.55;
      veil.style.webkitMaskImage = `radial-gradient(circle at 50% 100%, transparent ${radius - 80}px, black ${radius + 50}px)`;
      burst?.(sweep);
    }
    if (sweep < 1) requestAnimationFrame(tick);
    else bridge.postMessage("done");
  }
  requestAnimationFrame(tick);
}

window.addEventListener("load", () => {
  dither();
  if (!reduced) run();
  bridge.postMessage("ready");
});
