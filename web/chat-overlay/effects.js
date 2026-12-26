// ---- effects: how a message comes in, how its words appear, how it leaves ----
// OBS before version 31 cannot follow a spring point by point: it gets the nearest plain curve.
const CAN_SPRING = CSS.supports('transition-timing-function', 'linear(0, 1)');
const spring = (z, w) => {
  if (!CAN_SPRING) return z < 0.6 ? 'cubic-bezier(.34,1.56,.64,1)' : 'cubic-bezier(.22,1.2,.36,1)';
  const q = w * Math.sqrt(1 - z * z),
    a = [];
  for (let i = 0; i <= 44; i++) {
    const t = i / 44;
    a.push(
      i === 44
        ? 1
        : +(1 - Math.exp(-z * w * t) * (Math.cos(q * t) + ((z * w) / q) * Math.sin(q * t))).toFixed(4),
    );
  }
  return `linear(${a.join(',')})`;
};
const OUT = 'cubic-bezier(.16,1,.3,1)',
  INTO = 'cubic-bezier(.5,0,.9,.4)',
  SOFT = spring(0.72, 11),
  BOUNCE = spring(0.45, 15);
const T = (transform, o = 0) => ({ transform, opacity: o }),
  CL = 'inset(-.3em 100% -.3em -.3em)',
  CR = 'inset(-.3em -.3em -.3em 100%)',
  OPEN = 'inset(-.3em -.3em -.3em -.3em)',
  // A whole message: with room for the glow around it.
  CLOSED = 'inset(-1.4em calc(100% + 1.4em) -1.4em -1.4em)',
  WIDE = 'inset(-1.4em calc(0% - 1.4em) -1.4em -1.4em)';
// [name, keyframes, ms, easing, the point it turns around]
const COMES = {
  melt: ['Melt out', [T('translateY(-.75em) scale(.28,.5)')], 760, SOFT, '18% 0'],
  lift: ['Lift', [T('translateY(.7em)')], 520, OUT],
  soft: ['Soft', [T('scale(.93)')], 460, OUT, '10% 100%'],
  push: ['Push', [T('translateX(-1.5em)')], 480, OUT],
  settle: ['Settle', [T('translateY(-1.1em) scale(.97)')], 620, OUT, '50% 0'],
  stick: [
    'Stick on',
    [
      { ...T('scale(1.32) rotate(4deg)') },
      { transform: 'scale(.98) rotate(0)', opacity: 1, offset: 0.6 },
      { transform: 'none' },
    ],
    360,
    'cubic-bezier(.3,0,.2,1)',
    '40% 50%',
  ],
  fold: ['Fold down', [T('perspective(14em) rotateX(-88deg)')], 520, OUT, '50% 0'],
  print: ['Print', [{ clipPath: 'inset(0 0 100% 0)' }, { clipPath: 'inset(0 0 0% 0)' }], 520, 'steps(7)'],
  rise: ['Rise', [T('translateY(1.3em)')], 620, SOFT],
  slide: ['Slide', [T('translateX(-2.6em)')], 620, SOFT],
  pop: ['Pop', [T('scale(.3)')], 700, BOUNCE, '0 100%'],
  drop: ['Drop', [T('translateY(-1.8em)')], 760, BOUNCE],
  whip: ['Whip', [T('translateX(-5em) skewX(24deg)')], 760, SOFT],
  swing: ['Swing', [T('rotate(-24deg)')], 900, BOUNCE, '0 0'],
  unfold: ['Unfold', [T('perspective(14em) rotateX(-95deg)')], 760, SOFT, '50% 0'],
  open: ['Open up', [{ clipPath: CLOSED }, { clipPath: WIDE }], 620, OUT],
  zoom: ['Zoom', [{ ...T('scale(1.6)'), filter: 'blur(.35em)' }, { filter: 'blur(0)' }], 560, OUT, '20% 50%'],
  jelly: [
    'Jelly',
    [
      T('scale(1.35,.5)'),
      { transform: 'scale(.9,1.14)', opacity: 1, offset: 0.35 },
      { transform: 'scale(1.05,.95)', offset: 0.62 },
      { transform: 'scale(1)' },
    ],
    680,
    'ease-out',
    '0 100%',
  ],
  fade: ['Fade', [{ opacity: 0 }], 520, 'ease-out'],
  none: ['Just appear', null],
};
const GOES = {
  melt: [
    'Melt in',
    [{ transform: 'scale(1.03,.94)', offset: 0.25 }, T('translateY(.8em) scale(.25,.45)')],
    460,
    INTO,
    '18% 100%',
  ],
  push: ['Push', [T('translateX(-1.5em)')], 300, INTO],
  peel: ['Peel off', [T('translateY(-.8em) rotate(7deg) scale(1.08)')], 360, INTO, '0 100%'],
  fade: ['Fade', [{ opacity: 0 }], 380, 'ease-out'],
  slide: ['Slide', [T('translateX(-3em)')], 360, INTO],
  shrink: ['Shrink', [T('scale(.3)')], 340, INTO, '0 50%'],
  blur: ['Blur away', [{ opacity: 0, filter: 'blur(.5em)' }], 440, 'ease-in'],
  puff: ['Puff', [{ ...T('scale(1.35)'), filter: 'blur(.4em)' }], 420, OUT, '20% 50%'],
  fall: [
    'Fall',
    [{ transform: 'rotate(5deg)', offset: 0.25 }, T('translateY(3em) rotate(16deg)')],
    560,
    INTO,
    '0 0',
  ],
  fold: ['Fold up', [T('perspective(14em) rotateX(95deg)')], 400, INTO, '50% 0'],
  close: ['Close', [{ clipPath: WIDE }, { clipPath: CLOSED }], 420, INTO],
  whip: [
    'Whip',
    [{ transform: 'translateX(.7em)', offset: 0.3 }, T('translateX(-6em) skewX(-20deg)')],
    440,
    INTO,
  ],
  strike: [
    'Strike',
    [
      { backgroundSize: '0% .13em' },
      { backgroundSize: '100% .13em', opacity: 1, offset: 0.42 },
      { backgroundSize: '100% .13em', opacity: 1, offset: 0.68 },
      { backgroundSize: '100% .13em', opacity: 0 },
    ],
    760,
    'ease-out',
  ],
  bonk: [
    'Bonk',
    [
      { transform: 'scale(1.02,1.1)', opacity: 1, offset: 0.18 },
      { transform: 'scale(1.16,.14)', opacity: 1, offset: 0.42 },
      { transform: 'scale(1.1,.2)', opacity: 1, offset: 0.68 },
      T('scale(1.16,.1)'),
    ],
    620,
    'ease-out',
    '20% 100%',
  ],
  zap: [
    'Zap',
    [
      { transform: 'translateX(.3em) skewX(14deg)', filter: 'brightness(1.5)', offset: 0.12 },
      { transform: 'translateX(-.25em) skewX(-10deg)', filter: 'brightness(1.8)', offset: 0.26 },
      { transform: 'none', filter: 'brightness(2)', offset: 0.4 },
      { transform: 'scale(1,.06)', filter: 'brightness(3)', opacity: 1, offset: 0.66 },
      { transform: 'scale(0,.03)', filter: 'brightness(3)', opacity: 1 },
    ],
    520,
    'ease-in-out',
  ],
  burn: [
    'Burn',
    [
      {
        filter: 'brightness(1.5) sepia(1) saturate(5) hue-rotate(-18deg)',
        transform: 'none',
        opacity: 1,
        offset: 0.45,
      },
      {
        filter: 'brightness(.5) sepia(1) saturate(6) hue-rotate(-30deg) blur(.3em)',
        transform: 'translateY(-.7em) scale(.97)',
        opacity: 0,
      },
    ],
    820,
    'ease-in',
  ],
  scatter: ['Scatter', 'chars'],
  erase: ['Erase', 'chars'],
  none: ['Just go', null],
};
const DECODE = '#%&/=+*<>?01XZ$';
// [name, split by, keyframes for piece i, ms, easing, ms between pieces]
const REVEALS = {
  none: ['All at once'],
  type: [
    'Typing',
    'c',
    () => [
      { opacity: 0 },
      { opacity: 1, boxShadow: '.14em 0 0 currentColor', offset: 0.01 },
      { opacity: 1, boxShadow: '.14em 0 0 currentColor', offset: 0.99 },
      { opacity: 1, boxShadow: '0 0 0 transparent' },
    ],
    45,
    'linear',
    34,
  ],
  words: ['Words', 'w', () => [T('translateY(.55em)')], 520, OUT, 70],
  rise: ['Rise up', 'c', () => [{ transform: 'translateY(1.25em)' }], 620, OUT, 18],
  blur: [
    'Focus',
    'c',
    () => [
      { opacity: 0, filter: 'blur(.35em)' },
      { opacity: 1, filter: 'blur(0)' },
    ],
    560,
    'ease-out',
    20,
  ],
  wave: ['Wave', 'c', () => [T('translateY(.8em)')], 800, BOUNCE, 24],
  rain: ['Rain', 'c', i => [T(`translateY(-1.3em) rotate(${i % 2 ? 22 : -22}deg)`)], 760, BOUNCE, 22],
  flip: ['Flip', 'c', () => [T('perspective(5em) rotateX(-100deg)')], 640, SOFT, 22],
  slam: [
    'Slam',
    'w',
    () => [{ ...T('translateY(-.5em) scale(1.7)'), filter: 'blur(.12em)' }, { filter: 'blur(0)' }],
    300,
    OUT,
    110,
  ],
  stretch: ['Stretch', 'c', () => [T('scaleX(3.2)')], 620, OUT, 18],
  wipe: ['Wipe', 'w', () => [{ clipPath: CL }, { clipPath: OPEN }], 460, OUT, 75],
  blocks: [
    'Blocks',
    'w',
    () => [
      { clipPath: CL, backgroundColor: 'currentColor' },
      { clipPath: OPEN, backgroundColor: 'currentColor', offset: 0.45 },
      { clipPath: OPEN, backgroundColor: 'currentColor', offset: 0.5 },
      { clipPath: CR, backgroundColor: 'currentColor', offset: 0.98 },
      { clipPath: OPEN, backgroundColor: 'transparent' },
    ],
    620,
    'ease-in-out',
    80,
  ],
  colours: [
    'Colors',
    'c',
    i => [
      { ...T('translateY(.3em)'), color: `hsl(${i * 24} 95% 65%)` },
      { opacity: 1, transform: 'none', color: `hsl(${i * 24 + 60} 95% 65%)`, offset: 0.5 },
    ],
    900,
    'ease-out',
    26,
  ],
  glitch: [
    'Glitch',
    'w',
    i => [
      { opacity: 0 },
      {
        opacity: 1,
        transform: 'translateX(-.25em)',
        textShadow: '.12em 0 #ff2a5f,-.12em 0 #21e6ff',
        offset: 0.15,
      },
      { transform: 'translateX(.18em)', textShadow: '-.14em 0 #ff2a5f,.14em 0 #21e6ff', offset: 0.4 },
      {
        transform: 'translateX(-.06em) skewX(12deg)',
        textShadow: '.06em 0 #ff2a5f,-.06em 0 #21e6ff',
        offset: 0.65,
      },
      { opacity: 1, transform: 'none' },
    ],
    420,
    'steps(6)',
    50,
  ],
  flicker: [
    'Flicker',
    'w',
    () => [
      { opacity: 0 },
      { opacity: 1, offset: 0.12 },
      { opacity: 0.1, offset: 0.22 },
      { opacity: 0.9, offset: 0.38 },
      { opacity: 0.25, offset: 0.5 },
      { opacity: 1, offset: 0.66 },
    ],
    620,
    'linear',
    110,
  ],
  decode: ['Decode', 'c', null, 420, '', 24],
};
// Stops what a script started. What the styles run (a glow, an idle motion) would not start again by itself.
const isStyled = a => a instanceof CSSTransition || a instanceof CSSAnimation;
const quiet = el => {
  el.getAnimations({ subtree: true }).forEach(a => isStyled(a) || a.id === 'tick' || a.cancel());
  el.style.backgroundImage = '';
};
const settled = a =>
  Promise.all(a.map(x => x.finished)).then(
    () => true,
    () => false,
  );
// What a reader counts as one letter: an emoji made of several parts stays whole.
const segmenter = window.Intl?.Segmenter && new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const letters = text => (segmenter ? [...segmenter.segment(text)].map(s => s.segment) : [...text]);
// Read from right to left: split into pieces, it would come out backwards.
const RTL = /[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc]/;
// Japanese and Chinese have no spaces: a line may break after any letter (and what closes it).
const BITS = /[\u3040-\u30ff\u3400-\u9fff\uf900-\ufaff][\u3001-\u303f\u30fc\uff01-\uff1f]*|[^\u3040-\u30ff\u3400-\u9fff\uf900-\ufaff]+/g,
  NO_SPACES = /^[\u3040-\u30ff\u3400-\u9fff\uf900-\ufaff]/;
const LONG = 150; // letters: more than this and a blur on each one stutters
const initial = name => letters(name || '?')[0].toUpperCase();
function pieces(tx, by) {
  // words stay whole, so a line never breaks in the middle of one
  const words = [],
    chars = [],
    full = [...tx.childNodes];
  tx._full = full;
  tx.textContent = '';
  let word = null;
  const box = (cls, what) => {
      const e = document.createElement('span');
      e.className = cls;
      e.append(what);
      return e;
    },
    wordNow = () => {
      if (!word) {
        word = box('w', '');
        words.push(word);
        tx.append(word);
      }
      return word;
    };
  const put = what => {
    if (by === 'c') {
      const e = box('c', what);
      chars.push(e);
      wordNow().append(e);
    } else wordNow().append(what);
  };
  for (const n of full) {
    if (n.nodeType !== 3) {
      const pic = n.cloneNode(true);
      pic.onerror = () => pic.replaceWith(pic.alt);
      put(pic);
      continue;
    }
    n.data.split(/(\s+)/).forEach(part => {
      if (!part) return;
      if (!part.trim()) {
        word = null;
        tx.append(' ');
        return;
      }
      for (const bit of part.match(BITS)) {
        if (NO_SPACES.test(bit)) word = null;
        if (by === 'c') letters(bit).forEach(put);
        else put(bit);
        if (NO_SPACES.test(bit)) word = null;
      }
    });
  }
  return by === 'c' ? chars : words;
}
function whole(tx) {
  if (!tx._full) return;
  quiet(tx);
  // (A picture that failed while its copy was on show is its name now.)
  tx.replaceChildren(...tx._full.map(n => (n.failed ? n.alt : n)));
  tx._full = null;
  tx.classList.remove('mask');
}
async function playReveal(tx, kind, pace = 1, wait = 0) {
  whole(tx);
  let [, by, frames, ms, easing, gap] = REVEALS[kind];
  if (calm || !by) return;
  const text = tx.textContent;
  if (RTL.test(text)) {
    tx.animate([{ opacity: 0 }, {}], { duration: 420 / pace, delay: wait / pace, easing: 'ease-out', fill: 'backwards' });
    return;
  }
  if (kind === 'blur' && text.length > LONG) by = 'w';
  const run = (tx._run = (tx._run || 0) + 1),
    list = pieces(tx, by);
  if (!list.length) {
    whole(tx);
    return;
  }
  const step = Math.min(gap, (by === 'c' ? 620 : 480) / list.length);
  tx.classList.toggle('mask', kind === 'rise');
  if (kind === 'decode') {
    const real = list.map(e => e.textContent);
    list.forEach(e => {
      e.style.width = e.offsetWidth + 'px';
      e.style.opacity = 0;
    });
    const t0 = performance.now() + wait / pace;
    await new Promise(done => {
      const tick = now => {
        if (tx._run !== run) return done();
        const t = (now - t0) * pace;
        let left = 0;
        list.forEach((e, i) => {
          const a = t - i * step;
          if (a < 0) {
            left++;
            return;
          }
          e.style.opacity = 1;
          if (a < ms && real[i]) {
            left++;
            const n = Math.floor(a / 55);
            if (e._n !== n) {
              e._n = n;
              e.textContent = DECODE[(i * 7 + n * 5) % DECODE.length];
            }
          } else if (real[i] && e.textContent !== real[i]) e.textContent = real[i];
        });
        left ? requestAnimationFrame(tick) : done();
      };
      requestAnimationFrame(tick);
    });
  } else
    await settled(
      list.map((e, i) => {
        const f = frames(i);
        return e.animate(f.length === 1 ? [f[0], {}] : f, {
          duration: ms / pace,
          delay: (wait + i * step) / pace,
          easing,
          fill: 'backwards',
        });
      }),
    );
  if (tx._run === run) whole(tx);
}
function playIn(el, kind, pace = 1, wait = 0) {
  const [, frames, ms, easing, at] = COMES[kind];
  if (calm || !frames) return Promise.resolve();
  el.style.transformOrigin = at || '0 50%';
  return settled([
    el.animate(frames.length === 1 ? [frames[0], {}] : frames, {
      duration: ms / pace,
      delay: wait / pace,
      easing,
      fill: 'backwards',
    }),
  ]);
}
// Ends hidden: the caller takes the message away, then calls quiet().
function playOut(el, kind, pace = 1) {
  const [, frames, ms, easing, at] = GOES[kind];
  if (calm || !frames) return Promise.resolve();
  const tx = el.querySelector('.tx');
  if (frames === 'chars' && RTL.test(tx.textContent)) return playOut(el, 'fade', pace);
  if (frames === 'chars') {
    whole(tx);
    const c = pieces(tx, 'c'),
      n = c.length,
      erase = kind === 'erase',
      step = Math.min(22, 300 / Math.max(1, n));
    const a = c.map((e, i) =>
      erase
        ? e.animate([{ opacity: 1 }, { opacity: 0 }], {
            duration: 1,
            delay: ((n - i) * step) / pace,
            fill: 'forwards',
          })
        : e.animate(
            [
              {},
              {
                transform: `translate(${Math.sin(i * 2.4) * 2.2}em,${-0.6 - Math.abs(Math.cos(i * 1.7)) * 1.6}em) rotate(${Math.sin(i * 3) * 120}deg) scale(.4)`,
                opacity: 0,
              },
            ],
            {
              duration: 560 / pace,
              delay: (i * step * 0.5) / pace,
              easing: 'cubic-bezier(.3,0,.7,1)',
              fill: 'forwards',
            },
          ),
    );
    a.push(
      el.animate([{ opacity: 1 }, { opacity: 0 }], {
        duration: 240 / pace,
        delay: (erase ? n * step : 260) / pace,
        fill: 'both',
      }),
    );
    return settled(a);
  }
  if (kind === 'strike')
    Object.assign(el.style, {
      backgroundImage: 'linear-gradient(currentColor,currentColor)',
      backgroundRepeat: 'no-repeat',
      backgroundPosition: '0 56%',
      backgroundSize: '0% 0',
    });
  el.style.transformOrigin = at || '0 50%';
  return settled([
    el.animate([...(kind === 'strike' ? [] : [{}]), ...frames], {
      duration: ms / pace,
      easing,
      fill: 'forwards',
    }),
  ]);
}
