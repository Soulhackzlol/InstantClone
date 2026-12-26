// ---- the picture: 1920 by 1080, drawn at whatever size it is shown ----
// The featured message and the vote: on the picture, however long or however many answers.
const EDGE = 20,
  LEAST_WIDE = 420;
function placeCards() {
  const [fx, , , fz] = S.pos[placeOf('feature')];
  $('feature').style.maxWidth = Math.max(LEAST_WIDE, 1920 - EDGE - fx) / fz + 'px';
  for (const id of CARDS) {
    const e = $(id),
      [x, y, , z] = S.pos[placeOf(id)],
      w = e.offsetWidth * z,
      h = e.offsetHeight * z,
      left = Math.max(0, Math.min(x, 1920 - EDGE - w)),
      top = Math.max(0, Math.min(y, 1080 - EDGE - h));
    e.style.left = left / z + 'px';
    e.style.top = (id === 'feature' ? stepAside(left, top, w, h) : top) / z + 'px';
  }
}
// A chat across the screen and a featured message want the same spot: the featured one steps aside.
function stepAside(x, y, w, h) {
  const t = chat.offsetTop,
    b = t + chat.offsetHeight,
    l = chat.offsetLeft;
  if (!isWide() || x >= l + chat.offsetWidth || x + w <= l || y >= b + 18 || y + h <= t - 18) return y;
  return t - h - 26 >= EDGE ? t - h - 26 : Math.min(b + 26, Math.max(0, 1080 - EDGE - h));
}
// Everything where it goes, in the look it has now.
function drawWorld() {
  dress(chat, S);
  const [x, y, w] = S.pos[placeOf('chat')],
    top = S.flow === 'down';
  Object.assign(chat.style, {
    left: x + 'px',
    width: w + 'px',
    top: top ? y + 'px' : '',
    bottom: top ? '' : 1080 - y - 760 + 'px',
  });
  heads.className =
    'heads' +
    (S.icons ? '' : ' noicons') +
    (S.badges ? '' : ' nobadges') +
    (S.face === 'icon' ? ' iconface' : '');
  heads.style.cssText = `left:${x}px;bottom:${chat.style.bottom};width:${w}px;--s:${S.s};--hs:${S.hs};--f:${FONTS[S.font][1]}`;
  for (const id of ['feature', 'vote']) {
    $(id).style.zoom = S.pos[id][3];
    dressCard(id);
  }
  if (flow() === 'ticker')
    [...chat.children].forEach(d => {
      if (d._tick && !d.hidden) d._tick.playbackRate = S.run / TICK_SPEED;
    });
}
// Runs whenever something moved or changed size. The editor adds its handles.
let boxes = () => {
  arrange();
  goo.wake();
  placeCards();
};
function fit() {
  k = stage.clientWidth / 1920;
  $('world').style.transform = `scale(${k})`;
  stage.style.setProperty('--inv', 1 / k);
  goo.size();
  boxes();
}
