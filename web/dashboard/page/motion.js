// - Motion helpers ----------------------------------------
// Content eases in card by card when a tab or sub-tab opens, so the eye
// lands on the first thing and follows down. The first STAGGER_MAX cards
// stagger; the rest come in with the last so long lists never make you wait.
const STAGGER_SELECTOR = '.dcard, .dest-starter, .stat-card, .metric-mini, .obs-section, .overlay-section, '
  + '.sub-pane > :is(.sys-section, .set-list, .sys-reset, .sys-about-grid)';
const STAGGER_STEP_MS = 40;
const STAGGER_MAX = 8;
const prefersReducedMotion = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;
// The trail: sparks that arc from one thing to the next, saying "this leads
// to that": a profile into the button it sets, a finished step into the one
// to do now. `land` runs as the lead spark arrives (at once without motion).
// `ms` is the flight; `warm` gives the profile's amber, else the accent.
// Either end can be an element or a box (a DOMRect) where something was.
// Without `ms`, the flight takes longer the farther it goes, within these.
const TRAIL_MS_MIN = 380, TRAIL_MS_MAX = 720;
// A comet: a bright head and a tail of smaller sparks, each a beat behind.
const TRAIL_TAIL = [1, .8, .65, .52, .42, .33, .26];
const TRAIL_TAIL_GAP_MS = 18;
function flyTrail(fromEl, toEl, land, {ms, warm = false} = {}){
  const box = x => x && (x.getBoundingClientRect ? x.getBoundingClientRect() : x);
  const from = box(fromEl), to = box(toEl);
  if (!from || !to || !to.width || !motionOK()){ if (land) land(); return; }
  const sx = from.left + from.width / 2, sy = from.top + from.height / 2;
  const ex = to.left + to.width / 2, ey = to.top + to.height / 2;
  const far = Math.hypot(ex - sx, ey - sy);
  const duration = ms || Math.min(TRAIL_MS_MAX, Math.max(TRAIL_MS_MIN, 260 + far * .35));
  // A quadratic arc that lifts more the farther it goes, then drops in.
  const cx = (sx + ex) / 2, cy = Math.min(sy, ey) - Math.min(140, 26 + far * .16);
  const path = [];
  for (let i = 0; i <= 16; i++){
    const t = i / 16, u = 1 - t;
    path.push(`translate(${u * u * sx + 2 * u * t * cx + t * t * ex}px,${u * u * sy + 2 * u * t * cy + t * t * ey}px)`);
  }
  const kind = warm ? ' warm' : '';
  TRAIL_TAIL.forEach((scale, i) => {
    const spark = document.createElement('span');
    spark.className = 'trail-spark' + kind;
    spark.style.opacity = String(1 - i * .12);
    document.body.appendChild(spark);
    // The head swells on the way and shrinks as it lands; the tail just follows.
    const frames = path.map((p, k) => ({ transform: `${p} scale(${i ? scale : scale * (1 + .5 * Math.sin(Math.PI * k / 16))})` }));
    const flight = spark.animate(frames, { duration, delay: i * TRAIL_TAIL_GAP_MS, easing: 'cubic-bezier(.55,0,.25,1)', fill: 'both' });
    // Settled through the promise, not the finish event, which waits for a
    // painted frame; a cancel rejects it, and either way the spark goes.
    flight.finished.then(() => { if (i === 0){ trailLand(ex, ey, kind); if (land) land(); } }, () => {}).finally(() => spark.remove());
  });
}
function trailLand(x, y, kind){
  const ring = document.createElement('span');
  ring.className = 'trail-land' + kind;
  document.body.appendChild(ring);
  ring.animate([{ transform: `translate(${x}px,${y}px) scale(.3)`, opacity: 1 }, { transform: `translate(${x}px,${y}px) scale(1.9)`, opacity: 0 }],
    { duration: 460, easing: 'cubic-bezier(.2,.7,.3,1)' }).finished.catch(() => {}).then(() => ring.remove());
}
// The pill under a strip's chosen tab moves to `tab` from wherever it is on
// screen, so a click half way there turns it around. Its box changes once
// and the glide is a transform: no layout per frame. Its first place, or a
// resize (`glide` false), has nothing to glide from.
const INDICATOR_MS = 320;
function moveIndicator(ind, tab, glide = true){
  if (!tab.offsetWidth) return;   // a hidden strip has no size
  const place = {left: tab.offsetLeft + 'px', top: tab.offsetTop + 'px', width: tab.offsetWidth + 'px', height: tab.offsetHeight + 'px'};
  const placed = ind.style.width !== '';
  if (placed && Object.keys(place).every(side => ind.style[side] === place[side])) return;
  const from = ind.getBoundingClientRect();
  if (ind._glide) ind._glide.cancel();
  Object.assign(ind.style, place);
  if (!placed || !glide || !from.width || !motionOK()) return;
  const to = ind.getBoundingClientRect();
  if (!to.width) return;
  ind._glide = ind.animate([
    {transformOrigin: '0 0', transform: `translate(${from.left - to.left}px,${from.top - to.top}px) scale(${from.width / to.width},${from.height / to.height})`},
    {transformOrigin: '0 0', transform: 'none'},
  ], {duration: INDICATOR_MS, easing: 'cubic-bezier(.22,1,.36,1)'});
}
// Change a list, and what stays glides from where it was on screen to its
// new place, also from half way through the last glide. A row drawn again
// is known by its data-key.
const GLIDE_MS = 340;
function glideList(box, change){
  const keyOf = el => el.dataset.key || el;
  const was = motionOK() ? new Map([...box.children].map(el => [keyOf(el), el.getBoundingClientRect()])) : new Map();
  change();
  const moved = [];
  for (const el of box.children){
    if (el._glide) el._glide.cancel();
    const from = was.get(keyOf(el));
    if (from && from.width) moved.push([el, from]);
  }
  for (const [el, from, to] of moved.map(([el, from]) => [el, from, el.getBoundingClientRect()])){
    const dx = from.left - to.left, dy = from.top - to.top;
    if (!to.width || Math.abs(dx) + Math.abs(dy) < 1) continue;
    el._glide = el.animate([{translate: `${dx}px ${dy}px`}, {translate: '0 0'}], {duration: GLIDE_MS, easing: 'cubic-bezier(.22,1,.36,1)'});
  }
}
// Something that just opened glides into view once it has grown, when it
// would end below what its scroll box shows: whole when it fits, else its
// top. Never scrolls its top out of sight.
const REVEAL_MARGIN = 16;
const REVEAL_WAIT_MAX = 450;
function revealOpened(el){
  if (!el) return;
  const growing = el.getAnimations({subtree:true})
    .filter(a => a.effect && isFinite(a.effect.getComputedTiming().endTime))
    .map(a => a.finished.catch(() => {}));
  const settled = new Promise(done => setTimeout(done, REVEAL_WAIT_MAX));
  Promise.race([Promise.all(growing), settled]).then(() => {
    if (!el.isConnected) return;
    let box = el.parentElement;
    while (box && !(box.scrollHeight > box.clientHeight && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement;
    const view = box ? box.getBoundingClientRect() : {top:0, bottom:window.innerHeight};
    const r = el.getBoundingClientRect();
    const below = r.bottom + REVEAL_MARGIN - view.bottom;
    const room = r.top - view.top - REVEAL_MARGIN;
    const by = Math.min(below, room);
    if (by > 0) (box || window).scrollBy({top:by, behavior:prefersReducedMotion() ? 'auto' : 'smooth'});
  });
}
// A <details> the user opens shows what it opened. The spring-driven
// .ic-disclose ones are pinned open and reveal from their own toggle.
document.addEventListener('click', (e) => {
  const summary = e.target.closest && e.target.closest('summary');
  const det = summary && summary.parentElement;
  if (!(det instanceof HTMLDetailsElement) || det.open || det.classList.contains('disc-ready')) return;
  setTimeout(() => { if (det.open) revealOpened(det); });
});
// Entrances replayed on demand, and one-shot classes taken off when they end.
function staggerIn(root){
  if (!root || prefersReducedMotion()) return;
  const items = [...root.querySelectorAll(STAGGER_SELECTOR)].filter(el => el.offsetParent !== null);
  items.forEach(el => el.classList.remove('stagger-in'));
  void root.offsetWidth; // one reflow restarts every item's animation
  items.forEach((el, i) => {
    el.style.setProperty('--stagger', Math.min(i, STAGGER_MAX) * STAGGER_STEP_MS + 'ms');
    el.classList.add('stagger-in');
  });
}
// Play a one-shot animation class again even if it's still on.
function restartAnimation(el, cls){
  if (prefersReducedMotion()) return;
  el.classList.remove(cls);
  void el.offsetWidth;
  el.classList.add(cls);
}
// One-shot classes come off when they finish: their end state must not pin
// transforms that hover effects use.
document.addEventListener('animationend', e => {
  if (e.animationName === 'staggerIn') e.target.classList.remove('stagger-in');
  else if (e.animationName === 'wentLive') e.target.classList.remove('went-live');
  else if (e.animationName === 'aurora-bloom') e.target.classList.remove('bloom');
  else if (e.animationName === 'cta-bloom') e.target.classList.remove('cp-cta-bloom');
  else if (e.animationName === 'cap-flash') e.target.classList.remove('flash');
  else if (e.animationName === 'step-deny') e.target.classList.remove('deny');
});
