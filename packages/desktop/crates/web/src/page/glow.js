// The user's own press or key fades the glow. Input the agent sends reads as trusted on some engines, so it is sent
// while `acting`, which the fade ignores.
(mode, acting, reduced, offscreen) => {
    const key = Symbol.for('zoes.browser.glow');
    const BLUE = '56,128,246', PITCH = 14, SINE = 'cubic-bezier(0.37,0,0.63,1)', DARK_BELOW = 115;
    const rnd = (a, b) => a + Math.random() * (b - a);

    function create() {
        const host = document.createElement('div');
        host.setAttribute('aria-hidden', 'true');
        host.inert = true;
        host.style.cssText = 'position:fixed!important;inset:0!important;margin:0!important;pointer-events:none!important;z-index:2147483646!important;opacity:0';
        const root = host.attachShadow({mode:'closed'});
        // Inline styles only: a page's CSP can refuse a <style>, but not the CSSOM.
        const layer = (css) => {
            const el = document.createElement('div');
            el.style.cssText = 'position:absolute;inset:0;pointer-events:none;' + css;
            root.append(el);
            return el;
        };
        const grid = layer('background-size:14px 14px');
        grid.style.maskImage = grid.style.webkitMaskImage = 'radial-gradient(ellipse at center,rgba(0,0,0,.35) 30%,#000 100%)';
        const s = {host, grid, flow: layer('overflow:hidden'), sparks: layer('overflow:hidden'), rim: layer(''), acting: false, moving: false};
        const stepIn = event => { if (event.isTrusted && !s.acting) fadeOut(s); };
        for (const name of ['pointerdown', 'keydown', 'paste']) addEventListener(name, stepIn, {capture: true, passive: true});
        // The blobs are laid out for the viewport they started in.
        addEventListener('resize', () => { if (s.moving) { stop(s); start(s); } }, {passive: true});
        return s;
    }

    function pageIsDark() {
        const ink = document.createElement('canvas').getContext('2d', {willReadFrequently: true});
        const opaque = css => {
            ink.clearRect(0, 0, 1, 1);
            ink.fillStyle = 'transparent';
            ink.fillStyle = css;
            ink.fillRect(0, 0, 1, 1);
            const [r, g, b, a] = ink.getImageData(0, 0, 1, 1).data;
            return a > 127 && [r, g, b];
        };
        // A body shorter than the viewport still paints all of it.
        for (const el of [...document.elementsFromPoint(innerWidth / 2, innerHeight / 2), document.body].filter(Boolean)) {
            const style = getComputedStyle(el);
            const rgb = opaque(style.backgroundColor) || opaque(style.backgroundImage.match(/(?:rgba?|hsla?|oklch|oklab|lab|lch|color)\([^)]*\)/)?.[0]);
            if (rgb) return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2] < DARK_BELOW;
        }
        // No background at all: the canvas takes the page's colour scheme.
        const scheme = getComputedStyle(document.documentElement).colorScheme;
        return scheme.includes('dark') && (!scheme.includes('light') || matchMedia('(prefers-color-scheme: dark)').matches);
    }

    function paint(s, still, calm) {
        s.dark = pageIsDark();
        s.spark = s.dark ? '255,255,255' : '40,104,222';
        s.grid.style.display = calm ? 'none' : '';
        s.grid.style.backgroundImage = `radial-gradient(${s.dark ? 'rgba(255,255,255,.07)' : 'rgba(56,128,246,.16)'} 1px,transparent 1.5px)`;
        s.rim.style.boxShadow = still
            ? `inset 0 0 0 1.5px rgba(${BLUE},.9),inset 0 0 18px 3px rgba(${BLUE},.6),inset 0 0 80px 14px rgba(${BLUE},.28)`
            : `inset 0 0 0 1.5px rgba(${BLUE},.9),inset 0 0 14px 2px rgba(${BLUE},.55)`;
    }

    function blob(s, edge) {
        const el = document.createElement('i');
        el.style.cssText = `position:absolute;left:0;top:0;border-radius:50%;will-change:transform;background:radial-gradient(closest-side,rgba(${BLUE},.85),rgba(${BLUE},.45) 40%,rgba(${BLUE},0))`;
        s.flow.append(el);
        const along = edge === 't' || edge === 'b';
        const W = innerWidth, H = innerHeight, len = (along ? W : H) * rnd(.35, .6), deep = Math.min(W, H) * rnd(.09, .16);
        el.style.width = (along ? len : deep * 2) + 'px';
        el.style.height = (along ? deep * 2 : len) + 'px';
        const at = () => {
            const p = rnd(-.2, 1.2) * (along ? W : H) - len / 2, k = rnd(.6, 1.15);
            return along ? `translate(${p}px,${edge === 't' ? -deep : H - deep}px) scale(1,${k})`
                : `translate(${edge === 'l' ? -deep : W - deep}px,${p}px) scale(${k},1)`;
        };
        let from = at();
        const step = () => {
            if (!s.moving || !el.isConnected) return;
            const to = at();
            el.animate([{transform: from}, {transform: to}], {duration: rnd(2600, 5200), easing: SINE, fill: 'forwards'}).onfinish = step;
            from = to;
        };
        step();
    }

    function spark(s) {
        if (document.hidden || s.host.style.display === 'none') return;
        const W = innerWidth, H = innerHeight, n = Math.round(rnd(4, 9)), size = n * PITCH, dpr = devicePixelRatio || 1;
        let x = rnd(0, W - size), y = rnd(0, H - size);
        if (Math.random() < .7) {
            const band = Math.min(W, H) * .22, side = Math.floor(rnd(0, 4));
            if (side === 0) y = rnd(0, band);
            else if (side === 1) y = rnd(H - band - size, H - size);
            else if (side === 2) x = rnd(0, band);
            else x = rnd(W - band - size, W - size);
        }
        x = Math.round(x / PITCH) * PITCH;
        y = Math.round(y / PITCH) * PITCH;
        const c = document.createElement('canvas');
        c.width = c.height = Math.round(size * dpr);
        c.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;opacity:0`;
        const g = c.getContext('2d');
        g.scale(dpr, dpr);
        for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) {
            const d = Math.hypot(i - (n - 1) / 2, j - (n - 1) / 2) / (n / 2);
            if (d > 1 || Math.random() > .5 * (1.2 - d)) continue;
            g.fillStyle = `rgba(${s.spark},${rnd(.45, 1).toFixed(2)})`;
            g.beginPath();
            g.arc(i * PITCH + PITCH / 2, j * PITCH + PITCH / 2, 1.25, 0, 7);
            g.fill();
        }
        s.sparks.append(c);
        c.animate([{opacity: 0}, {opacity: 1, offset: .35}, {opacity: 0}], {duration: rnd(1400, 2600), easing: 'ease-in-out'}).onfinish = () => c.remove();
    }

    function start(s) {
        s.moving = true;
        for (const edge of 'tblr') for (let i = 0; i < 3; i++) blob(s, edge);
        s.timer = setInterval(() => spark(s), 180);
    }

    function stop(s) {
        s.moving = false;
        clearInterval(s.timer);
        s.flow.replaceChildren();
        s.sparks.replaceChildren();
    }

    function unlight(s) {
        s.lit = false;
        const pointer = window[Symbol.for('zoes.browser.pointer')];
        if (pointer) pointer.spot.style.display = 'none';
    }

    function fadeOut(s) {
        unlight(s);
        clearTimeout(s.hide);
        s.host.style.transition = 'opacity 200ms ease-out';
        s.host.style.opacity = '0';
        s.hide = setTimeout(() => { stop(s); s.host.remove(); }, 200);
    }

    let state = window[key];
    if (!state) {
        if (mode !== 'on') return {};
        state = window[key] = create();
    }
    state.acting = acting;
    const {host} = state;
    if (mode === 'hold') {
        host.style.display = 'none';
        unlight(state);
        return {};
    }
    clearTimeout(state.hide);
    if (mode === 'off') {
        fadeOut(state);
        return {};
    }
    host.style.display = '';
    if (!host.isConnected) {
        if (!document.documentElement) return {};
        document.documentElement.append(host);
        host.getBoundingClientRect(); // Force a reflow so the fade-in transition runs.
    }
    host.style.transition = 'opacity 400ms cubic-bezier(0.23,1,0.32,1)';
    host.style.opacity = '1';
    // Reduced motion leaves only the rim and its band. Offscreen, each animated step is a frame the app redraws, so the
    // glow holds still there but keeps its grid and the pointer's light.
    const calm = reduced || matchMedia('(prefers-reduced-motion: reduce)').matches;
    const still = calm || offscreen;
    state.lit = !calm;
    paint(state, still, calm);
    if (still) stop(state);
    else if (!state.moving) start(state);
    return {};
}
