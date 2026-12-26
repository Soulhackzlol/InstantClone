// ---- coming, staying and going ----
// cut short by a new look: it still fades
const lookFor = d => ({ ...S, ...ownLook(d.l, S) }),
  leave = d => {
    const o = lookFor(d);
    goo.wake(1200);
    return playOut(d, o.goes, o.pace).then(ok =>
      ok === false && d.going && !d.hidden
        ? settled([d.animate([{}, { opacity: 0 }], { duration: 180, easing: 'ease-out', fill: 'forwards' })])
        : ok,
    );
  };
const enter = (d, late = 0) => {
  const o = lookFor(d);
  quiet(d);
  const wait = late + (/^(up|down|thread|row)$/.test(flow()) ? 110 : inSeats() && say(d) ? 190 : 0);
  if (o.comes === 'none' && !calm && S.move !== 'still')
    d.animate([{ opacity: 0 }, {}], { duration: 120, delay: wait, fill: 'backwards' });
  playIn(d, o.comes, o.pace, wait);
  if (inSeats()) d.style.transformOrigin = (d.style.getPropertyValue('--tx') || '50%') + ' 100%';
  goo.wake(wait + 2200);
  if (d.l.ev === 'raid') setTimeout(() => goo.splash(d), wait + 120);
  playReveal(d.querySelector('.tx'), o.reveal, o.pace, o.comes === 'none' ? 0 : 140 + wait);
};
// Two animations of one place keep both off the graphics card, for good: once a slide is over it is taken
// off its message, and what floats is started again from where it is.
const backToGpu = (d, slide) => {
  slide.effect = null;
  d.getAnimations().forEach(a => {
    if (a instanceof CSSAnimation && a.startTime !== null) a.startTime = +a.startTime;
  });
};
// Whatever fn does to the list, the messages that stay glide to their new place.
function glide(fn) {
  const f = flow();
  if (f === 'ticker') {
    fn();
    boxes();
    return;
  }
  const at = (x, now) => {
    const left = now && x._gl?.playState === 'running' ? 1 - x._gl.effect.getComputedTiming().progress : 0,
      [bx, by] = x._from || [0, 0];
    return [x.offsetLeft + bx * left, x.offsetTop - (f === 'down' ? 0 : chat.offsetHeight) + by * left];
  };
  const all = () => visible().filter(x => x.offsetHeight),
    h0 = chat.offsetHeight,
    was = new Map(all().map(x => [x, at(x, 1)]));
  fn();
  boxes();
  if (calm || S.move === 'still') return;
  const h = chat.offsetHeight,
    d = h - h0;
  if (d && S.bg === 'panel')
    chat.animate(
      [{ [f === 'down' ? 'bottom' : 'top']: d + 'px' }, { [f === 'down' ? 'bottom' : 'top']: '0px' }],
      { duration: 520, easing: OUT, pseudoElement: '::before' },
    );
  all().forEach(x => {
    const a = was.get(x),
      b = at(x),
      bx = a ? a[0] - b[0] : 0,
      by = a ? a[1] - b[1] : 0;
    x._gl?.cancel();
    x._from = [bx, by];
    // Added to whatever its idle motion does, which goes on underneath.
    if (Math.abs(bx) < 0.5 && Math.abs(by) < 0.5) return;
    const slide = (x._gl = x.animate([{ translate: `${bx}px ${by}px` }, { translate: '0px 0px' }], {
        duration: 520,
        easing: OUT,
        composite: 'add',
      })),
      over = () => backToGpu(x, slide);
    slide.finished.then(over, over);
  });
  goo.wake();
}
// Goes the way the overlay does it, and only then gives its place away. The rest closes the gap.
function goAway(d) {
  if (d.going || d.hidden) return;
  d.going = true;
  leave(d).then(() => {
    if (!d.going) return;
    d.going = false;
    glide(() => park(d));
    quiet(d);
    whole(d.querySelector('.tx'));
  });
}
// How many messages fit: S.max of them, or fewer when the chat would leave the top of the picture.
const shownNow = () => [...chat.children].filter(d => !d.hidden && !d.going && !d.extra);
let park = d => {
  clearTimeout(d._s);
  d.remove();
};
const tall = () =>
    shownNow().reduce((n, d) => n + d.offsetHeight + S.s * 0.3, S.bg === 'panel' ? S.s * 1.5 : 0),
  tooTall = () => {
    const f = flow();
    return f === 'up' || f === 'thread'
      ? chat.offsetTop + chat.offsetHeight - tall() < 8
      : f === 'down'
        ? chat.offsetTop + tall() > 1072
        : f === 'row' && shownNow().reduce((n, d) => n + d.offsetWidth + S.s * 0.4, 0) > chat.clientWidth;
  };
function fits(go = park) {
  if (flow() === 'ticker') return;
  let s;
  while ((s = shownNow()).length > 1 && (s.length > cap() || tooTall())) go(s[0]);
}
