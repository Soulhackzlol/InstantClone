// ---- hands on the picture: point, drag, resize ----
const LABEL = {
  names: 'Name',
  platforms: 'Platform',
  text: 'Text',
  replies: 'Reply',
  bots: 'Bot message',
  cmds: 'Command',
  deleted: 'Deleted message',
  back: 'Background',
  kind: 'Chat',
  feature: 'Featured message',
  vote: 'Chat vote',
  links: 'Message with a link',
  events: 'Event',
  layout: 'Layout',
  motion: 'Motion',
  msgs: 'Messages',
};
const spot = $('spot'),
  hide = () => spot.classList.remove('on');
function show(t, el) {
  if (making) return;
  const s = stage.getBoundingClientRect(),
    r = el.getBoundingClientRect(),
    g = 3;
  spot.style.transform = `translate(${r.left - s.left - g}px,${r.top - s.top - g}px)`;
  spot.style.width = r.width + g * 2 + 'px';
  spot.style.height = r.height + g * 2 + 'px';
  spot.firstChild.textContent = tr(LABEL[t]);
  spot.classList.add('on');
}
const partId = e => (e.closest('.hd') ? 'chat' : e.closest('.part').id);
function hit(e) {
  // what is under the pointer: a word's kind, its line, or the part
  const hd = e.target.closest('.hd');
  if (hd) return ['names', hd];
  const el = e.target.closest('[data-t]'),
    part = e.target.closest('.part');
  if (!part) return null;
  if (part.id !== 'chat') return [part.id, part];
  const ln = e.target.closest('.ln');
  if (ln && ln.l.ev && !e.target.closest('.nm')) return ['events', ln];
  if (ln && ln.l.k) return [ln.l.k === 'deleted' ? 'deleted' : 'bots', ln];
  if (el) return [el.dataset.t, el];
  return ['back', ln || chat];
}
stage.addEventListener('pointermove', e => {
  if (busy) return;
  const h = hit(e);
  over = !!h;
  stage.style.cursor = h ? 'pointer' : '';
  document
    .querySelectorAll('.box')
    .forEach(b => b.classList.toggle('hov', !!h && partId(h[1]) === b.dataset.for));
  if (h) show(...h);
  else hide();
});
stage.addEventListener('pointerleave', () => {
  over = false;
  hide();
});
stage.addEventListener('pointerdown', e => {
  if (e.button) return;
  const grip = e.target.closest('.box i'),
    h = grip ? null : hit(e),
    id = grip ? grip.parentNode.dataset.for : h && partId(h[1]);
  if (!id) {
    closePop();
    return;
  }
  e.preventDefault();
  endMood();
  if (document.activeElement) document.activeElement.blur();
  stage.setPointerCapture(e.pointerId);
  busy = true;
  sel = id;
  boxes();
  const x0 = e.clientX,
    y0 = e.clientY,
    p = [...S.pos[placeOf(id)]].map((v, i) =>
      id === 'feature' && i === 1 ? $(id).offsetTop * S.pos[placeOf('feature')][3] : v,
    ),
    size = S.s,
    el = $(id),
    rows0 = Math.max(1, shownNow().length),
    rowH = chat.offsetHeight / rows0,
    w = el.offsetWidth,
    hgt = el.offsetHeight;
  let moved = false;
  const move = m => {
    let dx = (m.clientX - x0) / k,
      dy = (m.clientY - y0) / k;
    if (!moved && Math.hypot(dx, dy) * k < 4) return;
    moved = true;
    hide();
    $('tip').classList.add('gone');
    // The frame sticks to the hand. Pulling for more messages goes row by row, and the frame glides there.
    $('world').classList.toggle('drag', grip?.dataset.h !== 'n');
    if (grip) {
      const pull = (dx - dy) / 2;
      if (grip.dataset.h === 'n')
        S.max = Math.max(1, Math.min(15, Math.round(rows0 - (S.flow === 'down' ? -dy : dy) / rowH)));
      else if (grip.dataset.h === 'e')
        S.pos[placeOf(id)] = [
          p[0],
          p[1],
          Math.max(260, Math.min(isWide() ? 1900 - p[0] : 1500, p[2] + dx)),
          1,
        ];
      else if (id === 'chat') {
        const z = Math.max(0.5, Math.min(2, 1 + pull / 360));
        S.s = Math.round(Math.max(18, Math.min(64, size * z)));
        if (S.s !== size) S.style = ''; // the size is part of the look
        S.pos[placeOf(id)] = [p[0], p[1], isWide() ? p[2] : (p[2] * S.s) / size, 1];
      } else {
        const z = Math.max(0.6, Math.min(2, p[3] + pull / 360));
        S.pos[placeOf(id)] = [p[0], p[1], 0, z];
      }
      render();
      return;
    }
    let x = p[0] + dx,
      y = p[1] + dy;
    const zoom = id === 'chat' ? 1 : p[3],
      W = w * (id === 'chat' ? 1 : zoom),
      top = id === 'chat' && S.flow !== 'down' ? y + 760 - hgt : y,
      H = hgt * (id === 'chat' ? 1 : zoom),
      cx = Math.abs(x + W / 2 - 960) < 14,
      cy = Math.abs(top + H / 2 - 540) < 14;
    if (cx) x = 960 - W / 2;
    if (cy) y += 540 - (top + H / 2);
    x = Math.max(20, Math.min(x, 1900 - W));
    const t2 = id === 'chat' && S.flow !== 'down' ? y + 760 - hgt : y;
    if (t2 < 20) y += 20 - t2;
    if (t2 + H > 1060) y -= t2 + H - 1060;
    document.querySelector('.gv').classList.toggle('on', cx);
    document.querySelector('.gh').classList.toggle('on', cy);
    S.pos[placeOf(id)] = [x, y, p[2], p[3]];
    render();
  };
  const up = () => {
    stage.removeEventListener('pointermove', move);
    stage.removeEventListener('pointerup', up);
    stage.removeEventListener('pointercancel', up);
    busy = false;
    $('world').classList.remove('drag');
    document.querySelectorAll('.guide').forEach(g => g.classList.remove('on'));
    if (moved) {
      record();
      place();
      sync();
    } else if (h && !making) openPop(h[0], false, h[1].closest('.ln,.hd')?.l);
  };
  stage.addEventListener('pointermove', move);
  stage.addEventListener('pointerup', up);
  stage.addEventListener('pointercancel', up);
});
const PARTS = ['names', 'text', 'back', 'platforms'],
  targetOf = t =>
    [
      ...chat.querySelectorAll(t === 'back' ? '.ln:not([hidden])' : `.ln:not([hidden]) [data-t="${t}"]`),
    ].pop();
$('menu').addEventListener('pointerover', e => {
  const k = e.target.closest('[data-go]')?.dataset.go,
    el = PARTS.includes(k) && targetOf(k);
  el ? show(k, el) : hide();
});
$('menu').addEventListener('pointerleave', hide);
$('menu').addEventListener('click', e => {
  const b = e.target.closest('[data-go]');
  if (!b) return;
  if (b.dataset.go === open) return closePop();
  openPop(b.dataset.go);
  // Opened with the keyboard: the keys go on in it.
  if (!e.detail) page().querySelector(':is(button,input)')?.focus({ preventScroll: true });
});
$('menu').addEventListener('keydown', e => {
  const by = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 }[e.key];
  if (!by) return;
  e.preventDefault();
  const l = [...$('menu').querySelectorAll('button')];
  l[(l.indexOf(document.activeElement) + by + l.length) % l.length].focus();
});
