// ---- the styles strip ----
$('foot').addEventListener('click', e => {
  const b = e.target.closest('button');
  if (!b) return;
  if ('reset' in b.dataset) useStyle(S.base);
  else {
    closePop();
    keepLook();
  }
});
pop.addEventListener('click', e => {
  const m = e.target.closest('[data-move]');
  if (m) setMove(m.dataset.move);
});
// The order styles are listed in: the ones most people want first, then the loud and the odd ones.
const ORDERED =
  'Bubbles Clean Panel Liquid Seats Thread Neon Aura VIP Platforms Sticker Loud Cozy Hacker Broadcast Stripe Toasts Subtitles Ticker LED Strip'
    .split(' ')
    .filter(n => STYLES[n]);
const GPU = '<i class="gpu" title="Uses the graphics card, only while something moves">GPU</i>';
let artN = 0;
const ART = {
    Liquid:
      '<path d="M12 30a11 11 0 0 1 11-11h66a10 10 0 0 1 8 5c4 5 0 9-4 11 6 1 12 4 12 11a11 11 0 0 1-11 11H23a11 11 0 0 1-11-11c0-5 2-7 5-8-3-1-5-4-5-8z" fill="url(#lq)"/><defs><linearGradient id="lq" x1="0" y1="0" x2="0" y2="1"><stop offset=".25" stop-color="#ff7a59"/><stop offset=".6" stop-color="#5ee787"/></linearGradient></defs><path d="M26 29.500h40M26 46h26" stroke="#0d1014" stroke-width="5" stroke-linecap="round"/>',
    Seats:
      '<rect x="58" y="10" width="44" height="22" rx="8" fill="#fff"/><path d="m74 31 6 7 6-7z" fill="#fff"/><path d="M67 21h26" stroke="#12151a" stroke-width="4.500" stroke-linecap="round"/><circle cx="38" cy="54" r="12" fill="#ff7a59"/><circle cx="80" cy="54" r="12" fill="#5ee787"/><circle cx="122" cy="54" r="12" fill="#b9a0ff"/>',
    Thread:
      '<rect x="12" y="14" width="84" height="20" rx="7" fill="#101319"/><rect x="46" y="42" width="70" height="20" rx="7" fill="#101319"/><path d="M26 37v8q0 7 7 7h9" fill="none" stroke="#ffcf4a" stroke-width="3" stroke-linecap="round"/><path d="M22 24h18" stroke="#ffcf4a" stroke-width="5" stroke-linecap="round"/><path d="M48 24h36M82 52h22" stroke="#fff" stroke-width="5" stroke-linecap="round"/><path d="M56 52h16" stroke="#45d6cb" stroke-width="5" stroke-linecap="round"/>',
  },
  kindArt = n =>
    `<svg class="kindly" viewBox="0 0 160 76" preserveAspectRatio="xMinYMid meet">${ART[n].replaceAll('lq', 'lq' + ++artN)}</svg>`;
$('gallery').innerHTML =
  `<div class="shead"><button class="style" id="dice" title="Surprise me"><span class="dicey">${I('dice-5')}</span><span>Surprise me</span></button><button class="btn sq" id="tuck" aria-controls="styles">${I('chevron-down')}</button></div><div class="shelf" id="styles"><section><div class="two" id="mine"></div></section><section><div class="two">${ORDERED.map(n => `<button class="style" data-s="${n}">${ART[n] ? kindArt(n) : '<div class="chat"></div>'}<span>${n}${n === 'Liquid' ? GPU : ''}</span></button>`).join('')}</div></section></div>`;
function thumb(b, look) {
  const c = b.querySelector('.chat'),
    // (Lined up to the right, a message would leave the tile.)
    o = { ...copy(BASE), ...look, ...(look.side === 'right' ? { side: 'left' } : {}) },
    wide = /row|ticker/.test(o.flow),
    z = b.classList.contains('sm') ? 9.5 : 12.5;
  [0, 1].forEach(i => {
    const l = o.only.vip && !i ? { ...LINES[4], t: 'gg!!' } : LINES[i],
      d = lineEl(l);
    d.querySelector('.tx').textContent = l.t.length > 9 ? (i ? 'gg' : 'clutch!') : l.t;
    c.append(d);
  });
  dress(c, { ...o, r: (o.r * z) / o.s }, z * Math.min(1.15, Math.max(0.86, o.s / 33)) * (o.up ? 0.8 : 1));
  b.addEventListener('pointerenter', () => {
    if (!calm && !wide)
      [...c.children].forEach((d, i) => {
        quiet(d);
        setTimeout(() => {
          const m = { ...o, ...ownLook(d.l, o), ...MOVES[S.move || 'auto'][1] };
          playIn(d, m.comes);
          playReveal(d.querySelector('.tx'), m.reveal, 1, 120);
        }, i * 130);
      });
  });
}
document.querySelectorAll('.style[data-s]').forEach(b => ART[b.dataset.s] || thumb(b, lookOf(b.dataset.s)));
// Your own styles, first in the list. They remember everything, each platform's own look included.
let drawn = '';
function drawMine() {
  const now = JSON.stringify(S.mine),
    box = $('mine');
  if (now !== drawn) {
    drawn = now;
    turnInto(
      box,
      S.mine
        .map(
          m =>
            `<div role="button" tabindex="0" class="style" data-mine="${m.id}"><div class="chat"></div><span><b translate="no" contenteditable="plaintext-only" spellcheck="false" aria-label="Style name">${esc(m.name)}</b></span><button class="bin" aria-label="Delete this style">×</button></div>`,
        )
        .join(''),
    );
    S.mine.forEach(m => {
      const b = box.querySelector(`[data-mine="${m.id}"]`);
      if (!b.querySelector('.ln')) thumb(b, m.look);
    });
  }
  box.querySelectorAll('.style').forEach(b => b.classList.toggle('on', S.style === 'mine' + b.dataset.mine));
}
function keepLook() {
  const id = Math.max(0, ...S.mine.map(m => m.id)) + 1,
    look = copy(Object.fromEntries([...LOOK, 'move'].map(x => [x, S[x]])));
  change({ mine: [{ id, name: tr('My style') + ' ' + id, look }, ...S.mine], style: 'mine' + id, base: 'mine' + id });
  $('styles').scrollTo({ top: 0 });
  const b = $('mine').firstChild;
  if (!calm)
    b.animate(
      [
        { scale: 0.7, opacity: 0 },
        { scale: 1, opacity: 1 },
      ],
      { duration: 520, easing: BOUNCE },
    );
  const t = b.querySelector('b');
  t.focus();
  getSelection().selectAllChildren(t);
}
async function dropStyle(id) {
  const { name } = S.mine.find(m => m.id === id),
    ok = await host.askFirst({
      title: `Delete ${name}?`,
      text: 'It goes from the styles of every chat overlay. What already looks like it stays as it is.',
      yes: 'Delete',
    });
  if (!ok) return;
  const its = 'mine' + id;
  change({
    mine: S.mine.filter(m => m.id !== id),
    style: S.style === its ? '' : S.style,
    base: S.base === its ? 'Bubbles' : S.base,
  });
}
$('mine').addEventListener('focusout', e => {
  if (!e.target.isContentEditable) return;
  const id = +e.target.closest('.style').dataset.mine,
    name = e.target.textContent.trim().slice(0, 24);
  change({ mine: S.mine.map(m => (m.id === id ? { ...m, name: name || m.name } : m)) });
});
$('mine').addEventListener('keydown', e => {
  const naming = e.target.isContentEditable;
  if (naming && e.key === 'Escape') {
    const id = +e.target.closest('.style').dataset.mine;
    e.target.textContent = S.mine.find(m => m.id === id).name;
  }
  if (e.key === 'Enter' || (naming ? e.key === 'Escape' : e.key === ' ')) {
    e.preventDefault();
    naming ? e.target.blur() : e.target.click();
  }
});
$('dice').onclick = e => shuffle(e.currentTarget);
// The styles tucked away, for a bigger picture. A choice of this browser.
const TUCKED_KEY = 'ic-chat-styles';
const NARROW = matchMedia('(max-width: 900px)');
NARROW.addEventListener('change', () => drawTucked());
let tucked = localStorage.getItem(TUCKED_KEY) === 'tucked';
function drawTucked() {
  const b = $('tuck');
  document.body.classList.toggle('tucked', tucked);
  $('styles').inert = tucked && !NARROW.matches; // a phone has no rail: they are always there
  b.title = tr(tucked ? 'Show the styles' : 'Hide the styles');
  b.setAttribute('aria-label', b.title);
  b.setAttribute('aria-expanded', !tucked);
}
$('tuck').onclick = () => {
  tucked = !tucked;
  localStorage.setItem(TUCKED_KEY, tucked ? 'tucked' : '');
  work.classList.add('moving');
  drawTucked();
  fitPage();
  setTimeout(() => {
    work.classList.remove('moving');
    place();
  }, 450);
};
drawTucked();
$('styles').addEventListener('click', e => {
  const b = e.target.closest('.style');
  if (!b || b.leaving || b.id === 'dice') return;
  $('tip').classList.add('gone');
  if (b.dataset.mine) {
    const id = +b.dataset.mine;
    if (e.target.closest('.bin')) {
      dropStyle(id);
      return;
    }
    if (e.target.closest('[contenteditable]')) return;
    useStyle('mine' + id);
  } else useStyle(b.dataset.s);
});
// What the picture stands on. A choice of this browser, not of the overlay.
const SCENE_KEY = 'ic-chat-scene';
function setScene(v) {
  stage.dataset.scene = v;
  $('scenes')
    .querySelectorAll('button')
    .forEach(b => {
      b.classList.toggle('on', b.dataset.v === v);
      b.setAttribute('aria-pressed', b.dataset.v === v);
    });
}
$('scenes').addEventListener('click', e => {
  const v = e.target.closest('button')?.dataset.v;
  if (!v) return;
  setScene(v);
  localStorage.setItem(SCENE_KEY, v);
});
const TRY = {
  msg: ['Message', 'message'],
  reply: ['Reply', 'arrow-back-up'],
  subev: ['New sub', 'star'],
  raid: ['Raid', 'swords'],
  gone: ['Deleted', 'trash'],
  vote: ['Vote ends', 'chart-bar'],
};
$('try').innerHTML = Object.entries(TRY)
  .map(([v, [l, i]]) => `<button data-try-it="${v}">${I(i)}${l}</button>`)
  .join('');
// While making one, a question's page stays on the screen.
const isOff = () => host.toast('That is switched off in this overlay', 'info');
$('try').addEventListener('click', e => {
  const v = e.target.closest('button')?.dataset.tryIt;
  if (!v) return;
  endMood();
  over = false;
  if (v === 'msg') arrive('in', l => !l.ev && !l.k && !l.re && !l.is);
  if (v === 'reply') arrive('in', l => !!l.re);
  if (v === 'gone' && open !== 'deleted') moderate(true);
  if (v === 'vote') {
    if (S.on.vote) win();
    else if (making) isOff();
    else openPop('vote');
  }
  if (EVENTS[v]) {
    if (!S.ev[v]) {
      making ? isOff() : openPop('events');
      return;
    }
    arrive('in', l => l.ev === v);
  }
});
