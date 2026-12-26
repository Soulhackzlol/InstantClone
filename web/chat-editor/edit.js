// ---- changing the look, and taking it back ----
const howMany = n => (S.flow === 'seats' ? cap() + '' : n + (n === 1 ? ' message' : ' messages'));
const styleTiles = () => document.querySelectorAll('.style[data-s]');
function render() {
  drawWorld();
  for (const d of [...chat.children]) if (d !== spam) stateLine(d);
  drawMine();
  for (const id of CARDS) $(id).classList.toggle('out', !S.on[id]);
  countPoll();
  styleTiles().forEach(b => b.classList.toggle('on', b.dataset.s === S.style));
  if (flow() !== shape) reshape();
  else if (S.max !== room) fill(true);
  respace();
  const box = document.querySelector('.box[data-for=chat]');
  box.dataset.flow = S.flow;
  box.querySelector('[data-h=n]').dataset.n = tr(howMany(S.max));
  drawSteps();
  boxes();
}
function drawSteps() {
  $('undo').disabled = at < 1;
  $('redo').disabled = at >= past.length - 1;
}
// The engine's own boxes(), and then the handles around them.
const settle = boxes;
boxes = () => {
  settle();
  drawHandles();
};
function drawHandles() {
  const W = stage.clientWidth,
    H = stage.clientHeight,
    GAP = 5,
    inside = (v, max) => Math.max(9, Math.min(v, max - 9)); // the handles never leave the picture
  document.querySelectorAll('.box').forEach(b => {
    const e = $(b.dataset.for),
      z = k * (+e.style.zoom || 1),
      x = inside(e.offsetLeft * z - GAP, W),
      y = inside(e.offsetTop * z - GAP, H),
      x2 = inside((e.offsetLeft + e.offsetWidth) * z + GAP, W),
      y2 = inside((e.offsetTop + e.offsetHeight) * z + GAP, H);
    b.style.cssText = `left:${x}px;top:${y}px;width:${x2 - x}px;height:${y2 - y}px`;
    b.classList.toggle('sel', b.dataset.for === sel && (b.dataset.for === 'chat' || !!S.on[b.dataset.for]));
  });
}
// ---- every step, to go back to ----
const STEPS_KEPT = 200;
let past = [JSON.stringify(S)],
  at = 0,
  sel = 'chat';
let later = 0;
function record() {
  clearTimeout(later);
  later = 0;
  const now = JSON.stringify(S);
  if (now === past[at]) return;
  past = [...past.slice(0, at + 1), now].slice(-STEPS_KEPT);
  at = past.length - 1;
  drawSteps();
  edited();
}
const val = x =>
  who !== 'all' && PART.includes(x) && S.only[who] && x in S.only[who] ? S.only[who][x] : S[x];
function change(o, soft) {
  endMood();
  if (who !== 'all' && Object.keys(o).every(x => PART.includes(x)))
    o = { only: { ...S.only, [who]: { ...S.only[who], ...o } } };
  if ('flow' in o && !('style' in o)) o = { ...o, handmade: 1 };
  if (!('move' in o) && !('only' in o) && MOVING.some(n => n in o)) o = { ...o, move: '' }; // moved by hand: the dial lets go
  // Everyone's background changed under a text colour that can't be read on it.
  if (o.col && !('ink' in o) && !('style' in o)) o = { ...o, ink: inkOn(S.ink, o.col) === S.ink ? S.ink : 'auto' };
  const next = { ...S, ...o },
    not = x => x in o && JSON.stringify(o[x]) !== JSON.stringify(S[x]);
  if (!soft) {
    // A background of its own puts room around a message, and its words may wrap elsewhere.
    const ownGround = S.bg !== 'bubble' && not('only');
    if (ownGround || ['flow', 'bg', 'font', 'up', 'fx', 'tone', 'face', 'ink', 'col', 'names'].some(not)) ghostChat();
    if (!('pos' in o)) CARDS.forEach(id => ghostCard(id, next));
  }
  const slides = !soft && ['side', 'dir', 'indent', 'hs'].some(not);
  Object.assign(S, o);
  if (LOOK.some(n => n in o) && !('style' in o)) S.style = '';
  slides ? glide(render) : render();
  if (soft) {
    clearTimeout(later);
    later = setTimeout(record, 350);
  } else record();
  sync();
}
function step(n) {
  endMood();
  if (later) record();
  if (!past[at + n]) return;
  at += n;
  const next = JSON.parse(past[at]);
  ghostAll(next);
  S = next;
  render();
  refresh();
  wave();
  edited();
}
// The chat answers a new look one message after another, with that look's own effects.
function wave() {
  if (calm || S.move === 'still') return;
  ghostChat();
  let l = visible().filter(d => !d.going);
  if (inThread()) l.sort((a, b) => a.style.order - b.style.order);
  if (inSeats()) {
    const on = l.filter(d => d.talk);
    l = on.length ? on : [places[1], places[4] || places[0]].filter(Boolean);
  }
  l.forEach((d, i) => {
    whole(d.querySelector('.tx'));
    enter(d, i * 45);
  });
}
// The looks made for mods, subs or a platform go with the style they were made on: said, with a way back.
function sayLost(was) {
  if (making || was.base === 'mix' || JSON.stringify(was.only) === JSON.stringify(styleFor(was.base).only || {})) return;
  const before = bare(was);
  host.toast('Your looks for mods, subs and others are gone', 'info', 7000, {
    label: 'Undo',
    run() {
      const n = past.findLastIndex(step => bare(JSON.parse(step)) === before);
      if (n >= 0) step(n - at);
    },
  });
}
function useStyle(n) {
  endMood();
  if (later) record();
  const was = copy(S),
    o = styleFor(n),
    move = o.move ?? (S.move || 'auto'); // your own styles keep theirs
  change({
    ...o,
    ...MOVES[move][1],
    move,
    style: n,
    base: n,
    handmade: o.flow && !n.startsWith('mine') ? 0 : S.handmade,
  });
  sayLost(was);
  refresh();
  wave();
  replay('feature');
  setTimeout(place, 350);
}
function setMove(m) {
  const own = styleFor(S.base);
  change({ ...Object.fromEntries(MOVING.map(x => [x, own[x]])), ...MOVES[m][1], move: m, style: S.style });
  refresh();
  wave();
  if (m !== 'still') replay('feature');
}
function shuffle(btn) {
  btn._r = (btn._r || 0) + 360;
  btn.querySelector('svg').style.rotate = btn._r + 'deg';
  endMood();
  if (later) record();
  const was = copy(S);
  change(randomLook());
  sayLost(was);
  refresh();
  wave();
  replay('feature');
  replay('vote');
}
let mood = null,
  moodT = 0;
function endMood() {
  if (!mood) return;
  clearTimeout(moodT);
  ghostAll(mood);
  S = mood;
  mood = null;
  render();
  wave();
}
function startMood(look, ms) {
  endMood();
  if (later) record();
  mood = S;
  const next = { ...copy(S), ...copy(look) };
  ghostAll(next);
  S = next;
  render();
  wave();
  replay('feature');
  moodT = setTimeout(endMood, ms);
}
