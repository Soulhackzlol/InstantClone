// ---- the menu, and the settings that open beside what they change ----
let seg = '';
const MENU = [
  [
    'Look',
    [
      ['layout', 'Layout', 'layout-list'],
      ['names', 'Names', 'user'],
      ['text', 'Text', 'typography'],
      ['back', 'Background', 'paint'],
      ['motion', 'Motion', 'transition-right'],
    ],
  ],
  [
    'Messages',
    [
      ['platforms', 'Platforms', 'broadcast'],
      ['msgs', 'What shows', 'filter'],
      ['events', 'Events', 'confetti'],
      ['deleted', 'Deleted messages', 'trash', 'Deleted'],
    ],
  ],
  [
    'Extras',
    [
      ['feature', 'Featured message', 'star', 'Featured'],
      ['vote', 'Chat vote', 'chart-bar', 'Votes'],
      ['auto', 'Integrations', 'bolt'],
    ],
  ],
];
const NAMED = Object.fromEntries(MENU.flatMap(g => g[1]));
let open = null,
  picking = false;
function menu() {
  const m = $('menu');
  if (!m.firstChild)
    m.innerHTML =
      '<i class="ind"></i>' +
      MENU.map(
        ([g, l]) =>
          `<div class="mg"><span>${g}</span>${l.map(([k, n, i, short]) => `<button data-go="${k}" title="${n}">${I(i)}<b>${short || n}</b></button>`).join('')}</div>`,
      ).join('');
  const ind = m.querySelector('.ind');
  let at = null;
  m.querySelectorAll('[data-go]').forEach(b => {
    const on = b.dataset.go === open;
    if (on) at = b;
    if (on && !b.classList.contains('on') && m.scrollWidth > m.clientWidth)
      m.scrollTo({
        left: b.offsetLeft - m.clientWidth / 2 + b.offsetWidth / 2,
        behavior: calm ? 'auto' : 'smooth',
      });
    b.classList.toggle('on', on);
    b.setAttribute('aria-expanded', on);
  });
  const was = ind.classList.contains('on');
  if (at) {
    if (!was) ind.style.transition = 'opacity .15s';
    ind.style.translate = `${at.offsetLeft}px ${at.offsetTop}px`;
    ind.style.width = at.offsetWidth + 'px';
    ind.style.height = at.offsetHeight + 'px';
    void ind.offsetWidth;
    ind.style.transition = '';
  }
  ind.classList.toggle('on', !!at);
}
// The title, and on the pages that allow it, who the page is about.
const pageTitle = () => (picking === 'order' ? 'Who comes first' : picking ? 'Who is this for?' : NAMED[open] || PANELS[open][0]);
const forWho = () =>
  (picking
    ? `<button class="forwho" data-done>${picking === 'order' ? 'Done' : 'Cancel'}</button>`
    : SCOPED.includes(open)
      ? `<button class="forwho${who === 'all' ? '' : ' some'}" data-pick>${WHO[who][2] || ''}<span>${WHO[who][0]}</span>${I('chevron-down')}</button>`
      : '') + '<button class="x" data-x aria-label="Close">×</button>';
const sameAs = () =>
  !picking && who !== 'all' && S.only[who] && SCOPED.includes(open)
    ? '<button class="btn wide" data-same>Same as everyone</button>'
    : '';
const body = () => (picking === 'order' ? orderList() : picking ? picker() : PANELS[open][1]()) + sameAs();
const page = () => pop.querySelector('.page:not(.was)');
function draw() {
  if (!open) return;
  const on = pop.classList.contains('on'),
    h0 = on ? pop.offsetHeight : 0,
    old = page(),
    v = document.createElement('div');
  v.className = 'page';
  v.dataset.title = pageTitle();
  v.innerHTML = `<h3><b>${pageTitle()}</b>${forWho()}</h3><div class="in">${body()}</div>`;
  pop.querySelectorAll('.was').forEach(x => x.remove());
  if (old && on && !calm) {
    old.classList.add('was');
    old.inert = true;
    pop.prepend(v);
    old.animate([{}, { opacity: 0 }], { duration: 150, easing: 'ease-out', fill: 'forwards' }).finished.then(
      () => old.remove(),
      () => old.remove(),
    );
  } else pop.replaceChildren(v);
  pop.setAttribute('aria-label', pageTitle());
  minis(true);
  sync();
  place();
  if (on && !calm) {
    v.animate([{ opacity: 0 }, {}], { duration: 200, easing: 'ease-out' });
    grow(h0);
  }
}
const grow = h0 => {
  const h = pop.offsetHeight;
  if (!calm && h !== h0)
    pop.animate([{ height: h0 + 'px' }, { height: h + 'px' }], { duration: 300, easing: OUT });
};
const narrow = () => innerWidth <= 900;
// The settings sit beside what they change and never on top of it. They stay put unless they are in the way, or you drag them.
let spotted = null,
  held = false,
  px = 0,
  py = 0;
const partOf = () => $(open === 'feature' || open === 'vote' ? open : 'chat');
function place(from) {
  if (!open) return;
  if (making) {
    pop.classList.add('on'); // it has its own column
    return;
  }
  if (narrow()) {
    if (!pop.classList.contains('on')) {
      pop.classList.add('on');
      if (!calm)
        pop.animate([{ height: '0px', opacity: 0 }, { height: pop.offsetHeight + 'px' }], {
          duration: 320,
          easing: OUT,
        });
    }
    return;
  }
  const box = pop.parentNode.getBoundingClientRect();
  pop.style.setProperty('--mh', Math.min(472, box.height - 20) + 'px');
  const s = stage.getBoundingClientRect(),
    el = partOf(),
    p = el.getBoundingClientRect(),
    w = pop.offsetWidth,
    h = pop.offsetHeight,
    first = !pop.classList.contains('on'),
    g = 14;
  const low = h + 20 > s.height ? box.bottom : s.bottom,
    fit = ([x, y], wide) => [
      Math.max(s.left + 10, Math.min(x, (wide ? box.right : s.right) - w - 10)),
      Math.max(s.top + 10, Math.min(y, low - h - 10)),
    ],
    cost = ([x, y], r = p) =>
      Math.max(0, Math.min(x + w, r.right + 6) - Math.max(x, r.left - 6)) *
      Math.max(0, Math.min(y + h, r.bottom + 6) - Math.max(y, r.top - 6));
  const a = from || { x: p.right, y: p.top + p.height / 2 },
    near = a.y - 70,
    best = (l, wide) => l.map(c => fit(c, wide)).reduce((b, c) => (cost(c) < cost(b) - 1 ? c : b)),
    now = fit([box.left + px, box.top + py], held);
  let at = now;
  if (first || (!held && (spotted !== el || cost(now) > 0))) {
    const l = [
      [p.right + g, near],
      [p.left - g - w, near],
      [p.left, p.top - g - h],
      [p.left, p.bottom + g],
    ];
    at = best(l);
    if (cost(at) > (inSeats() || isWide() ? 6000 : 0)) {
      const o = best(l, true);
      if (cost(o) < cost(at)) at = o;
    }
  }
  spotted = el;
  px = at[0] - box.left;
  py = at[1] - box.top;
  if (first) {
    pop.style.transition = 'none';
    pop.style.transformOrigin = `${Math.max(0, Math.min(w, a.x - at[0]))}px ${Math.max(0, Math.min(h, a.y - at[1]))}px`;
  }
  pop.style.translate = `${px}px ${py}px`;
  if (first) {
    void pop.offsetWidth;
    pop.style.transition = '';
  }
  pop.classList.add('on');
}
function closePop() {
  if (!open || making) return;
  if (narrow() && !calm) {
    const h = pop.offsetHeight;
    pop.animate(
      [
        { height: h + 'px', opacity: 1 },
        { height: '0px', opacity: 0 },
      ],
      { duration: 220, easing: 'ease', fill: 'forwards', id: 'shut' },
    );
    clearTimeout(closePop.t);
    closePop.t = setTimeout(() => {
      if (!open) pop.classList.remove('on');
      pop.getAnimations().forEach(a => a.id === 'shut' && a.cancel());
    }, 215);
    open = null;
    pop.classList.add('on');
  }
  endMood();
  who = 'all';
  open = null;
  picking = false;
  held = false;
  spotted = null;
  sel = 'chat';
  if (!narrow() || calm) pop.classList.remove('on');
  menu();
  render();
  sync();
}
pop.addEventListener('pointerdown', e => {
  if (e.button || narrow() || !e.target.closest('h3') || e.target.closest('button')) return;
  e.preventDefault();
  const x0 = e.clientX - px,
    y0 = e.clientY - py,
    box = pop.parentNode.getBoundingClientRect();
  pop.setPointerCapture(e.pointerId);
  pop.classList.add('held');
  const move = m => {
      held = true;
      px = Math.max(0, Math.min(m.clientX - x0, box.width - pop.offsetWidth));
      py = Math.max(0, Math.min(m.clientY - y0, box.height - pop.offsetHeight));
      pop.style.translate = `${px}px ${py}px`;
    },
    up = () => {
      pop.classList.remove('held');
      for (const [n, f] of [
        ['pointermove', move],
        ['pointerup', up],
        ['pointercancel', up],
      ])
        pop.removeEventListener(n, f);
    };
  for (const [n, f] of [
    ['pointermove', move],
    ['pointerup', up],
    ['pointercancel', up],
  ])
    pop.addEventListener(n, f);
});
const shut = () => {
  if (picking) {
    picking = false;
    draw();
    render();
  }
};
// Small copies of the real card, in every shape.
const mini = m => {
  const id = m.dataset.id,
    e = $(id).cloneNode(true);
  e.removeAttribute('id');
  e.querySelectorAll('[id]').forEach(x => x.removeAttribute('id'));
  e.className = 'card ' + id;
  e.style.cssText = '';
  if (id === 'feature') e.querySelector('.tx').textContent = 'New best!';
  m.replaceChildren(e);
  e._id = id;
  dressCard(id, e, m.dataset.v);
};
// A panel that opens draws one of them per frame, so the opening never stalls.
function minis(slow) {
  const l = [...(page()?.querySelectorAll('.mk') || [])].filter(m => !m.firstChild),
    next = () => {
      l.splice(0, 1).forEach(m => {
        if (m.isConnected) {
          mini(m);
          m.firstChild.animate([{ opacity: 0 }, {}], { duration: 220, easing: 'ease-out' });
        }
      });
      if (l.length) requestAnimationFrame(next);
    };
  if (slow && !calm) requestAnimationFrame(next);
  else l.forEach(mini);
}
const redressMinis = () =>
  page()
    ?.querySelectorAll('.mk .card')
    .forEach(e => dressCard(e._id, e, e.parentNode.dataset.v));
// The same page again, for what is picked now.
function redraw() {
  const p = page();
  if (!open) return;
  if (!p || p.dataset.title !== pageTitle()) return draw();
  turnInto(p.querySelector('h3'), `<b>${pageTitle()}</b>${forWho()}`);
  turnInto(p.querySelector('.in'), body());
  minis(true);
  sync();
  place();
  clearTimeout(redraw.t);
  redraw.t = setTimeout(() => place(), 330);
}
const refresh = () => {
  menu();
  open ? redraw() : sync();
};
const get = p => p.split('.').reduce((o, x) => o[x], S);
function sync() {
  // what is on, written into the open panel
  document.querySelectorAll('[data-move]').forEach(b => {
    const on = b.dataset.move === S.move;
    b.classList.toggle('on', on);
    b.setAttribute('aria-pressed', on);
  });
  document.querySelectorAll('[data-out=move]').forEach(e => (e.textContent = S.move ? '' : 'your own'));
  pop.style.setProperty('--one', val('one'));
  pop.style.setProperty('--fill', `rgb(${val('col')})`);
  const gl = val('glow');
  pop.style.setProperty('--gc', { platform: '#a970ff', name: '#ff8a5c', rainbow: '#b18cff' }[gl] || gl);
  pop.style.setProperty('--gp', val('gpow'));
  pop.style.setProperty('--ac', open === 'vote' ? S.vcol : S.fcol);
  pop.style.setProperty('--chat', `rgb(${S.col})`);
  pop.style.setProperty('--chatink', inkOf(S));
  pop.querySelectorAll('[data-set]').forEach(b => {
    const o = JSON.parse(b.dataset.set),
      on =
        'tone' in o
          ? val('tone') === o.tone
          : Object.keys(o).every(x => val(x) === o[x]) &&
            (!('one' in o) || val('names') === 'one') &&
            (!('col' in o) || val('tone') === 'one');
    b.classList.toggle('on', on);
    b.setAttribute('aria-pressed', on);
  });
  pop.querySelectorAll('[data-spot]').forEach(b => {
    b.classList.toggle('on', b.dataset.spot === spotNow());
    b.setAttribute('aria-pressed', b.dataset.spot === spotNow());
  });
  pop.querySelectorAll('[data-plat]').forEach(b => {
    b.classList.toggle('on', !S.off[b.dataset.plat]);
    b.setAttribute('aria-pressed', !S.off[b.dataset.plat]);
  });
  // A platform left out takes its channels with it.
  pop.querySelectorAll('[data-chan]').forEach(b => {
    const key = b.dataset.chan;
    b.disabled = !!S.off[key.split(':')[0]];
    b.classList.toggle('on', !b.disabled && !S.off[key]);
    b.setAttribute('aria-checked', !b.disabled && !S.off[key]);
  });
  pop.querySelectorAll('[data-also]').forEach(b => {
    b.classList.toggle('on', !!S.also[b.dataset.also]);
    b.setAttribute('aria-checked', !!S.also[b.dataset.also]);
  });
  pop.querySelectorAll('[data-flip]').forEach(b => {
    b.classList.toggle('on', !!get(b.dataset.flip));
    b.setAttribute('aria-checked', !!get(b.dataset.flip));
  });

  const mix = S.style === 'mix';
  const f = $('foot'),
    on = mix || !S.style;
  f.classList.toggle('on', on);
  f.inert = !on;
  if (on) f.querySelector('span').textContent = mix ? 'A surprise' : `${lookName(S.base)}, changed`;
  if (open in S.on) page().querySelector('.in').classList.toggle('asleep', !S.on[open]);
  redressMinis();
  pop.querySelectorAll('[data-who]').forEach(b => b.classList.toggle('has', !!S.only[b.dataset.who]));
  pop
    .querySelectorAll('[data-each]')
    .forEach(b => b.classList.toggle('on', hasEach({ tint: TINT, entry: ENTRY }[b.dataset.each])));
  pop.querySelectorAll('[data-key]').forEach(r => {
    r.value = val(r.dataset.key);
    r.style.setProperty('--v', ((r.value - r.min) / (r.max - r.min)) * 100 + '%');
  });
  pop.querySelectorAll('[data-ev]').forEach(b => {
    b.classList.toggle('on', !!S.ev[b.dataset.ev]);
    b.setAttribute('aria-pressed', !!S.ev[b.dataset.ev]);
  });
  const mx = pop.querySelector('[data-out=max]');
  if (mx) mx.textContent = howMany(S.max);
  pop.querySelectorAll('[data-num]').forEach(e => {
    const x = e.dataset.num,
      v = val(x);
    e.textContent =
      x === 'op'
        ? Math.round(v * 100) + '%'
        : x === 'run' ||
            x === 'pace' ||
            x === 'gpow' ||
            x === 'w' ||
            x === 'melt' ||
            x === 'indent' ||
            x === 'hs'
          ? ''
          : v;
  });
  pop.querySelectorAll('[data-mo]').forEach(e => (e.textContent = moName(e.dataset.mo)));
  const o = pop.querySelector('[data-out=stay]');
  if (o) o.textContent = S.stay > 60 ? 'only when new ones push it out' : S.stay + ' seconds';
}
function openPop(t, still, line) {
  t = PANEL_OF[t] || t;
  endMood();
  if (!still)
    ctx = line
      ? [line.p, line.b, line.re && 'reply', ...(line.is || []), line.k, line.ev].filter(w => w && WHO[w])
      : [];
  const same = open === t && !picking;
  open = t;
  picking = false;
  sel = t === 'feature' || t === 'vote' ? t : 'chat';
  $('tip').classList.add('gone');
  if (!SCOPED.includes(t) || (line && who !== 'all' && !isFor(line, who))) who = 'all';
  menu();
  if (same) redraw();
  else draw();
  hide();
  render();
  if (same) return;
  setTimeout(place, 300);
  if (t === 'motion' || t === 'feature' || t === 'moves') showOff();
  if (t === 'deleted') {
    showOff();
    moderate();
  }
}
// Each tile plays its own effect: one after another when the panel opens, then under the pointer.
async function playTile(b) {
  if (!b.dataset.set) return;
  const [key, v] = Object.entries(JSON.parse(b.dataset.set))[0],
    el = b.querySelector('.stub');
  if (!el || calm) return;
  const lit = +getComputedStyle(el).opacity;
  quiet(el);
  if (lit < 0.9) el.animate([{ opacity: lit }, {}], { duration: 160 });
  if (!/goes|gone/.test(key)) {
    const run = (b._run = (b._run || 0) + 1);
    await el
      .animate([{ opacity: lit }, { opacity: 0 }], {
        duration: 110 * lit + 1,
        easing: 'ease-in',
        fill: 'forwards',
      })
      .finished.catch(() => {});
    if (b._run !== run) return;
    quiet(el);
    if (key === 'reveal') el.animate([{ opacity: 0 }, {}], { duration: 90 });
  }
  if (el.querySelector('.tx')) whole(el.querySelector('.tx'));
  if (key === 'reveal') return playReveal(el.querySelector('.tx'), v);
  if (key === 'comes' || key === 'fcomes') return playIn(el, v);
  if ((key === 'goes' || key === 'gone') && (await playOut(el, v))) {
    await new Promise(r => setTimeout(r, 260));
    if (el.isConnected) {
      quiet(el);
      whole(el.querySelector('.tx'));
      el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260 });
    }
  }
}
function showOff() {
  pop
    .querySelectorAll('.fxs .tile')
    .forEach((b, i) => setTimeout(() => b.isConnected && playTile(b), 180 + i * 55));
}
pop.addEventListener('pointerover', e => {
  const b = e.target.closest('.fxs .tile');
  if (b && !b.contains(e.relatedTarget)) playTile(b);
});
pop.addEventListener('click', e => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.seg) {
    seg = seg === b.dataset.seg ? '' : b.dataset.seg;
    redraw();
    showOff();
    pop.querySelector(`[data-seg=${b.dataset.seg}]`).focus({ preventScroll: true });
    const m = [...pop.querySelectorAll('.page:not(.was) .mob')].find(x => !x.leaving);
    if (m) {
      const p = page(),
        d = m.previousElementSibling.offsetTop - 60;
      if (m.offsetTop + m.offsetHeight > p.scrollTop + p.clientHeight)
        setTimeout(
          () =>
            p.scrollTo({
              top: Math.min(d, m.previousElementSibling.offsetTop - 60),
              behavior: calm ? 'auto' : 'smooth',
            }),
          270,
        );
    }
    return;
  }
  if ('order' in b.dataset) {
    picking = 'order';
    who = 'all';
    render();
    draw();
    return;
  }
  if ('done' in b.dataset) {
    shut();
    return;
  }
  if ('x' in b.dataset) {
    const k = open;
    closePop();
    $('menu').querySelector(`[data-go=${k}]`)?.focus({ preventScroll: true });
    return;
  }

  if ('default' in b.dataset) {
    change({ order: [...ORDER] });
    redraw();
    return;
  }
  if ('pick' in b.dataset) {
    picking = true;
    draw();
    return;
  }
  if (b.dataset.ev) {
    const w = b.dataset.ev;
    change({ ev: { ...S.ev, [w]: S.ev[w] ? 0 : 1 } });
    redraw();
    if (S.ev[w]) arrive('in', l => l.ev === w);
    return;
  }
  if (b.dataset.own) {
    const w = b.dataset.own;
    arrive('in', l => l.ev === w);
    openPop('back', true);
    who = w;
    render();
    draw();
    return;
  }
  if (b.dataset.never) {
    change({ never: S.never.filter((w, i) => i !== +b.dataset.never) });
    redraw();
    return;
  }
  if (b.dataset.who) {
    who = b.dataset.who;
    const deep = picking;
    picking = false;
    if (who !== 'all' && ![...chat.children].some(d => !d.hidden && isFor(d.l, who))) arrive('in');
    render();
    if (deep) draw();
    else redraw();
    [...chat.children]
      .filter(d => !d.hidden && who !== 'all' && isFor(d.l, who))
      .forEach(
        d =>
          !calm && d.animate([{ scale: 1 }, { scale: 1.05 }, { scale: 1 }], { duration: 380, easing: OUT }),
      );
    return;
  }
  if ('same' in b.dataset) {
    const only = { ...S.only };
    delete only[who];
    change({ only });
    redraw();
    return;
  }
  if (b.dataset.each) {
    const set = { tint: TINT, entry: ENTRY }[b.dataset.each],
      on = hasEach(set),
      only = { ...S.only };
    for (const p in set) {
      const mine = { ...only[p] };
      for (const x in set[p])
        if (on) delete mine[x];
        else mine[x] = set[p][x];
      if (Object.keys(mine).length) only[p] = mine;
      else delete only[p];
    }
    change({ only });
    wave();
    return;
  }
  if (b.dataset.set) {
    const o = JSON.parse(b.dataset.set);
    if ('one' in o) o.names = 'one';
    if ('col' in o) {
      o.tone = 'one';
      if (S.ink === 'auto' && who === 'all') o.ink = 'auto';
    }
    if (('col' in o || (o.tone && o.tone !== 'one')) && S.bg === 'none' && who === 'all') o.bg = 'bubble';
    if (o.bg === 'liquid' && S.bg !== 'liquid') {
      o.op = 1;
      o.r = Math.max(S.r, 22);
      if (S.tone === 'one') {
        o.tone = 'name';
        o.ink = 'auto';
      }
    }
    const card = ['flook', 'fcol', 'fcomes'].some(x => x in o)
      ? 'feature'
      : ['vlook', 'vcol', 'vwin'].some(x => x in o)
        ? 'vote'
        : '';
    if (card && !S.on[card]) o.on = { ...S.on, [card]: 1 };
    change(o);
    if (['deleted', 'fx', 'glow', 'popc', 'tagc', 'bg', 'tone', 'names'].some(x => x in o)) redraw();
    if (o.fx && page().querySelector('.glows'))
      page().scrollTo({
        top: page().querySelector('.glows').offsetTop - 90,
        behavior: calm ? 'auto' : 'smooth',
      });
    if ('flow' in o) {
      redraw();
      wave();
    }
    if (o.comes || o.reveal) arrive('in');
    if (o.goes) arrive('out');
    if (o.deleted || o.gone) moderate(making);
    if ('replies' in o) poke('replies');
    if ('font' in o) wave();
    if (o.flook || o.fcomes) replay('feature');
    if (o.vlook) replay('vote');
    if (o.vwin) win();
  }
  const flipped = (map, key) => {
    const { [key]: was, ...rest } = map;
    return was ? rest : { ...rest, [key]: 1 };
  };
  if (b.dataset.plat) change({ off: flipped(S.off, b.dataset.plat) });
  if (b.dataset.chan) change({ off: flipped(S.off, b.dataset.chan) });
  if (b.dataset.also) change({ also: flipped(S.also, b.dataset.also) });
  if (b.dataset.flip) {
    const [x, y] = b.dataset.flip.split('.');
    change(y ? { [x]: { ...S[x], [y]: S[x][y] ? 0 : 1 } } : { [x]: S[x] ? 0 : 1 });
    if (S[x] && ['bots', 'cmds', 'links'].includes(x)) arrive('in', l => l.k === x);
    if (x === 'big') arrive('in', l => !!l.is?.includes('emotes'));
    if (x === 'on' && S.on[y]) replay(y);
  }
});
// Someone got a look of their own: the way back to everyone's shows at once.
function offerSame() {
  if (open && who !== 'all' && S.only[who] && !page().querySelector('[data-same]')) redraw();
}
pop.addEventListener('click', offerSame);
pop.addEventListener('change', offerSame);
// A word typed is kept with Enter, or by going on to something else.
function banTyped() {
  const w = $('ban').value.trim();
  if (!w) return;
  $('ban').value = '';
  change({ never: [...S.never.filter(x => x !== w), w].slice(-12) });
}
pop.addEventListener('keydown', e => {
  if (e.target.id !== 'ban' || e.key !== 'Enter') return;
  banTyped();
  redraw();
  $('ban').focus();
});
pop.addEventListener('change', e => {
  if (e.target.id !== 'ban') return;
  banTyped();
  setTimeout(() => open && !picking && redraw(), 200); // (once what was clicked has had its click)
});
pop.addEventListener('input', e => {
  const { key, color } = e.target.dataset;
  if (key) change({ [key]: +e.target.value }, true);
  if (color)
    change(
      {
        [color]: color === 'col' ? rgbOf(e.target.value) : e.target.value,
        ...(color === 'one' ? { names: 'one' } : color === 'col' ? { tone: 'one' } : {}),
      },
      true,
    );
});
