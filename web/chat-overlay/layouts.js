// ---- the shape: a list, newest on top, side by side, a ticker, one at a time, a thread, seats ----
// Without `translate` (OBS before version 31) nothing could cross the screen: the ticker stands as a row.
const CAN_CROSS = CSS.supports('translate', '1px');
const flow = () => (S.flow === 'ticker' && (calm || !CAN_CROSS) ? 'row' : S.flow),
  isWide = () => /row|ticker|one|seats/.test(S.flow),
  placeOf = id => (id !== 'chat' ? id : S.flow === 'seats' ? 'seats' : isWide() ? 'wide' : id),
  cap = () => (S.flow === 'one' ? 1 : S.flow === 'seats' ? Math.max(2, Math.min(10, S.max)) : S.max);
const heads = $('heads'),
  inSeats = () => flow() === 'seats',
  inThread = () => flow() === 'thread',
  liquid = () => S.bg === 'liquid',
  clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const visible = () => [...chat.children].filter(d => !d.hidden);
// Seats: everyone keeps a place, and what they say is a bubble above it.
let places = [];
function seat() {
  const on = inSeats() ? visible() : [],
    W = chat.clientWidth,
    em = S.s;
  places = places.map(d => (on.includes(d) ? d : null));
  for (const d of on)
    if (!places.includes(d)) {
      const i = places.indexOf(null);
      if (i < 0) places.push(d);
      else places[i] = d;
    }
  places = places.filter(Boolean);
  for (const h of [...heads.children])
    if (!h.gone && !places.includes(h.d)) {
      h.gone = true;
      h.d.hd = null;
      calm
        ? h.remove()
        : h
            .animate([{}, { transform: 'translateY(130%)', opacity: 0 }], {
              duration: 360,
              easing: INTO,
              fill: 'forwards',
            })
            .finished.then(() => h.remove());
    }
  const n = places.length;
  if (!n) return;
  const gap = n > 1 ? Math.min(em * 6.2, (W - em * 5) / (n - 1)) : 0,
    wide = gap * (n - 1),
    x0 = { left: em * 2.5, middle: (W - wide) / 2, right: W - wide - em * 2.5 }[S.side];
  places.forEach((d, i) => {
    const x = x0 + i * gap,
      o = { ...S, ...ownLook(d.l, S) },
      w = d.offsetWidth;
    let h = d.hd;
    d._w = w;
    if (!h) {
      h = d.hd = document.createElement('div');
      h.d = d;
      h.l = d.l;
      h.dataset.t = 'names';
      h.innerHTML = `<span class="fc"><b>${esc(initial(d.l.u))}</b>${mark('p', d.l.p)}</span><span class="hn">${d.l.b ? `<span class="ic bi">${mark('r', d.l.b)}</span>` : ''}${esc(d.l.u)}</span>`;
      h.style.left = x + 'px';
      heads.append(h);
      if (!calm)
        h.animate([{ transform: 'translateY(130%)', opacity: 0 }, {}], { duration: 620, easing: SOFT });
    }
    h.className = 'hd names-' + o.names + (d.classList.contains('dim') ? ' dim' : '');
    h.style.cssText = `left:${x}px;--nc:${d.l.c};--pc:${MARKS.p[d.l.p][0]};--one:${o.one};--room:${n > 1 ? gap - em * 0.4 : W}px`;
    const left = clamp(x - w / 2, 0, Math.max(0, W - w));
    d.style.left = left + 'px';
    d.style.setProperty('--tx', x - left + 'px');
  });
}
// A picture that came in after its bubble was placed made it wider: it goes back over its seat.
const recentre = d => {
  if (d && inSeats() && d._w && d.offsetWidth !== d._w) boxes();
};
// The seat to hand over: someone silent, and next to whoever has been talking the longest, so a new bubble does not cut off a fresh one.
const freeSeat = l => {
  const now = performance.now(),
    age = d =>
      Math.min(
        ...places.map((p, j) =>
          p !== d && p.talk && Math.abs(j - places.indexOf(d)) < 3 ? now - p.since : 1e6,
        ),
      );
  return l.filter(d => !d.talk).sort((a, b) => age(b) - age(a))[0];
};
function shush(d) {
  clearTimeout(d._s);
  if (!d.talk) return Promise.resolve();
  d.talk = false;
  return leave(d).then(() => {
    if (d.talk) return;
    d.classList.add('mute');
    quiet(d);
    whole(d.querySelector('.tx'));
  });
}
function say(d) {
  clearTimeout(d._s);
  d.talk = true;
  d.since = performance.now();
  d.classList.remove('mute');
  const at = x => parseFloat(x.style.left) || 0;
  d.style.zIndex = say.z = (say.z || 1) + 1;
  const over = places.filter(
    p => p !== d && p.talk && at(p) < at(d) + d.offsetWidth + 8 && at(p) + p.offsetWidth > at(d) - 8,
  );
  over.forEach(p => {
    shush(p);
    if (!calm && S.move !== 'still')
      p.animate([{}, { opacity: 0 }], { duration: 200, easing: 'ease-out', fill: 'forwards' });
  }); // out of the way before the new bubble opens
  d._s = setTimeout(() => shush(d), (S.stay <= 60 ? S.stay : 6) * 1000);
  if (!calm && S.move !== 'still')
    d.hd?.firstChild.animate(
      [
        { transform: 'none' },
        { transform: 'scale(1.1,.86)', offset: 0.2 },
        { transform: 'translateY(-32%) scale(.95,1.07)', offset: 0.5 },
        { transform: 'scale(1.06,.93)', offset: 0.82 },
        { transform: 'none' },
      ],
      { duration: 560, easing: 'ease-out' },
    );
  return over.length > 0;
}
// Thread: an answer sits under what it answers, with a line between them.
function braid() {
  const on = inThread() ? visible() : [],
    up = new Map(),
    kids = new Map(on.map(d => [d, []])),
    roots = [];
  for (const d of chat.children)
    if (!on.includes(d) && d.deep !== undefined) {
      d.deep = undefined;
      d.style.order = d.style.marginLeft = d.style.maxWidth = '';
      d.classList.remove('answer');
      d.querySelector('.elbow')?.remove();
    }
  if (!on.length) return;
  on.forEach((d, i) => {
    // What they said last before this: nothing answers a message still to come.
    const p = d.l.re && on.slice(0, i).findLast(x => x.l.u === d.l.re);
    if (p) {
      up.set(d, p);
      kids.get(p).push(d);
    } else roots.push(d);
  });
  const newest = d => Math.max(on.indexOf(d), ...kids.get(d).map(newest)),
    list = [],
    walk = (d, n) => {
      d.deep = n;
      list.push(d);
      kids.get(d).forEach(x => walk(x, n + 1));
    };
  roots.sort((a, b) => newest(a) - newest(b)).forEach(d => walk(d, 0));
  const step = S.s * S.indent;
  list.forEach((d, i) => {
    const m = Math.min(d.deep, 4) * step;
    d.style.order = i;
    d.style.marginLeft = m + 'px';
    d.style.maxWidth = `calc(100% - ${m}px)`;
    d.classList.toggle('answer', up.has(d));
  });
  for (const d of list) {
    const p = up.get(d);
    let e = d.querySelector('.elbow');
    if (!p) {
      if (e) e.style.opacity = 0;
      continue;
    }
    if (!e) {
      e = document.createElement('i');
      e.className = 'elbow';
      e.style.height = '0px';
      d.prepend(e);
      void e.offsetWidth;
    }
    e.style.cssText = `left:${-step * 0.72}px;width:${step * 0.72 - 5}px;height:${Math.max(6, d.offsetTop + d.offsetHeight / 2 - p.offsetTop - p.offsetHeight - 3)}px;--ec:${S.names === 'one' ? S.one : S.names === 'platform' ? MARKS.p[p.l.p][0] : p.l.c}`;
  }
}
const arrange = () => {
  chat.classList.toggle('empty', !visible().length);
  seat();
  braid();
};
