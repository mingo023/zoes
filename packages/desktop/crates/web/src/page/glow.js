// The user's own press or key fades the glow. Input the agent sends reads as trusted on some engines, so it is sent
// while `acting`, which the fade ignores.
(mode, acting, reduced) => {
    const key = Symbol.for('zoes.browser.glow');
    const fadeOut = ({host}) => {
        host.style.transition = 'opacity 200ms ease-out';
        host.style.opacity = '0';
        state.hide = setTimeout(() => host.remove(), 200);
    };
    let state = window[key];
    if (!state) {
        if (mode !== 'on') return {};
        const host = document.createElement('div');
        host.setAttribute('aria-hidden', 'true');
        host.inert = true;
        host.style.cssText = 'position:fixed!important;inset:0!important;margin:0!important;pointer-events:none!important;z-index:2147483646!important;opacity:0';
        const root = host.attachShadow({mode:'closed'});
        const layer = (css) => {
            const el = document.createElement('div');
            el.style.cssText = 'position:absolute;inset:0;pointer-events:none;' + css;
            root.append(el);
            return el;
        };
        const dots = layer('background-image:radial-gradient(rgba(120,170,255,.38) 1px,transparent 1.4px);background-size:14px 14px;opacity:.55');
        const vignette = 'radial-gradient(ellipse at center,transparent 58%,#000 100%)';
        dots.style.maskImage = dots.style.webkitMaskImage = vignette;
        layer('box-shadow:inset 0 0 14px 3px rgba(56,128,246,.6),inset 0 0 56px 8px rgba(40,104,222,.22)');
        const blue = 'rgba(52,124,240,.4)', depth = 'min(80px,11vmin)';
        const edges = [['top', 'left:0;right:0;top:0;height:'], ['right', 'top:0;bottom:0;right:0;width:'],
            ['bottom', 'left:0;right:0;bottom:0;height:'], ['left', 'top:0;bottom:0;left:0;width:']]
            .map(([side, box]) => {
                const el = document.createElement('div');
                el.style.cssText = 'position:absolute;pointer-events:none;' + box + depth + ';background:linear-gradient(to ' +
                    {top:'bottom', right:'left', bottom:'top', left:'right'}[side] + ',' + blue + ',transparent)';
                root.append(el);
                return el;
            });
        state = window[key] = {host, edges, breaths: [], acting: false};
        const stepIn = event => { if (event.isTrusted && !state.acting) fadeOut(state); };
        for (const name of ['pointerdown', 'keydown', 'paste']) addEventListener(name, stepIn, {capture: true, passive: true});
    }
    state.acting = acting;
    const {host, edges} = state;
    clearTimeout(state.hide);
    if (mode === 'hold') {
        host.style.display = 'none';
        return {};
    }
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
    if (reduced || matchMedia('(prefers-reduced-motion: reduce)').matches) {
        state.breaths.forEach(b => b.cancel());
        state.breaths = [];
    } else if (!state.breaths.length) {
        state.breaths = edges.map((el, i) => el.animate([{opacity:.35}, {opacity:1}, {opacity:.35}],
            {duration: 3200, delay: -800 * i, iterations: Infinity, easing: 'ease-in-out'}));
    }
    return {};
}
