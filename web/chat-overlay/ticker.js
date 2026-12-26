// ---- the ticker: every message crosses by itself, the next one follows at a fixed gap ----
const TICK_SPEED = 100,
  GAP = 26;
// the ticker: every message crosses by itself, the next one follows at a fixed gap
let shape = '',
  next = null;
function launch(d, x) {
  d.wait = false;
  d.want = true;
  d.hidden = false;
  dressLine(d, S);
  const far = chat.clientWidth + 90,
    w = d.offsetWidth + 90,
    a = d.animate([{ translate: far + 'px' }, { translate: -w + 'px' }], {
      duration: ((far + w) / TICK_SPEED) * 1000,
      easing: 'linear',
      fill: 'both',
    });
  d._far = far;
  d._tick = a;
  a.id = 'tick';
  a.currentTime = ((far - x) / TICK_SPEED) * 1000;
  a.playbackRate = S.run / TICK_SPEED;
  a.onfinish = () => {
    a.cancel();
    park(d);
  };
}
// (Not while it is out of sight: nothing has a width then, and they would all start in one place.)
function tick(seed) {
  if (flow() !== 'ticker' || document.hidden || !chat.clientWidth) return;
  const on = [...chat.children].filter(d => !d.hidden && d._tick),
    W = chat.clientWidth;
  let edge = on.length
    ? Math.max(W + 4 - GAP, ...on.map(d => d._far - (d._tick.currentTime * TICK_SPEED) / 1000 + d.offsetWidth))
    : seed
      ? 40 - GAP
      : W + 4 - GAP;
  for (let n = 0; n < 20 && edge + GAP <= W + 50; n++) {
    const d = next || [...chat.children].find(d => d.wait && allowed(d.l));
    next = null;
    if (!d) break;
    chat.append(d);
    launch(d, edge + GAP);
    edge += GAP + d.offsetWidth;
  }
}
// A new font or size makes messages wider: they keep off each other, from the left. A gap is left as it is,
// or everything behind it would jump.
function respace() {
  if (flow() !== 'ticker' || !chat.clientWidth) return;
  const at = d => d._far - (d._tick.currentTime * TICK_SPEED) / 1000,
    on = [...chat.children].filter(d => !d.hidden && d._tick).sort((a, b) => at(a) - at(b));
  on.forEach((d, i) => {
    if (!i) return;
    const p = on[i - 1],
      x = at(p) + p.offsetWidth + GAP;
    if (x - at(d) > 1) d._tick.currentTime = ((d._far - x) / TICK_SPEED) * 1000;
  });
}
function startTicker(seed) {
  clearInterval(startTicker.timer);
  if (flow() !== 'ticker') return;
  tick(seed);
  startTicker.timer = setInterval(() => {
    if (document.hidden || !chat.firstChild) return;
    respace();
    tick();
  }, 150);
}
