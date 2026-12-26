// The chat overlay's engine: one page's worth of chat, a featured message and
// a vote, in the look the streamer made. The overlay in OBS runs it on real
// chat (live.js); the editor (web/chat-editor/) runs it on a sample one.

// ---- looks: everything that can be chosen, and the styles made from it ----
// The overlay itself carries its look in the page; the editor has none there.
const LIVE = !!document.getElementById('ic-look');
const MARKS = {
  p: {
    twitch: [
      '#a970ff',
      'M4.3 3 3 6.4V19h4.4v2.4h2.4L12.2 19h3.6l4.9-4.9V3zm14.8 10.4-2.8 2.8h-4.4l-2.4 2.4v-2.4H5.8V4.6h13.3zM15.2 7.3h1.6v4.8h-1.6zm-4.4 0h1.6v4.8h-1.6z',
    ],
    kick: ['#53fc18', 'M4 3h5v5h2V6h2V4h2V3h5v6h-2v2h-2v2h2v2h2v6h-5v-1h-2v-2h-2v-2H9v5H4z'],
    youtube: [
      '#ff4e45',
      'M21.6 7.2a2.5 2.5 0 0 0-1.8-1.8C18.2 5 12 5 12 5s-6.2 0-7.8.4A2.5 2.5 0 0 0 2.4 7.2 26 26 0 0 0 2 12c0 1.7.1 3.3.4 4.8a2.5 2.5 0 0 0 1.8 1.8c1.6.4 7.8.4 7.8.4s6.2 0 7.8-.4a2.5 2.5 0 0 0 1.8-1.8c.3-1.5.4-3.1.4-4.8s-.1-3.3-.4-4.8zM10 15.1V8.9l5.3 3.1z',
    ],
    tiktok: [
      '#25f4ee',
      'M12.53.02C13.84 0 15.14.01 16.44 0c.08 1.53.63 3.09 1.75 4.17 1.12 1.11 2.7 1.62 4.24 1.79v4.03c-1.44-.05-2.89-.35-4.2-.97-.57-.26-1.1-.59-1.62-.93-.01 2.92.01 5.84-.02 8.75-.08 1.4-.54 2.79-1.35 3.94-1.31 1.92-3.58 3.17-5.91 3.21-1.43.08-2.86-.31-4.08-1.03-2.02-1.19-3.44-3.37-3.65-5.71-.02-.5-.03-1-.01-1.49.18-1.9 1.12-3.72 2.58-4.96 1.66-1.44 3.98-2.13 6.15-1.72.02 1.48-.04 2.96-.04 4.44-.99-.32-2.15-.23-3.02.37-.63.41-1.11 1.04-1.36 1.75-.21.51-.15 1.07-.14 1.61.24 1.64 1.82 3.02 3.5 2.87 1.12-.01 2.19-.66 2.77-1.61.19-.33.4-.67.41-1.06.1-1.79.06-3.57.07-5.36.01-4.03-.01-8.05.02-12.07z',
    ],
  },
  r: {
    broadcaster: [
      '#ff6b6b',
      'M2 7.5A1.5 1.5 0 0 1 3.5 6h10A1.5 1.5 0 0 1 15 7.5v9a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 2 16.5zM16 10.2l5-3v9.6l-5-3z',
    ],
    mod: ['#3ddc84', 'M12 2 4 5v6.1c0 5 3.4 9.4 8 10.9 4.6-1.5 8-5.9 8-10.9V5z'],
    vip: ['#ff7ad1', 'M12 2.5 21.5 12 12 21.5 2.5 12z'],
    sub: ['#b99aff', 'm12 2 3.1 6.3 6.9 1-5 4.9 1.2 6.8L12 17.8 5.8 21l1.2-6.8-5-4.9 6.9-1z'],
  },
};
document.getElementById('world').innerHTML =
  `<canvas id="goo"></canvas><div class="part chat" id="chat"></div><div class="heads" id="heads"></div>
<div class="part card out" id="feature"><span class="av"></span><div class="who"></div><div class="tx"></div></div>
<div class="part card vote out" id="vote"><b class="ask"><span class="q"></span><i id="clock"></i></b><div class="pie"></div><div class="rows"></div></div><div id="fly"></div>`;
// On stream it always moves: Windows' "animation effects" setting is about this PC's windows, not the picture.
const $ = id => document.getElementById(id),
  stage = $('stage'),
  chat = $('chat'),
  calm = !LIVE && matchMedia('(prefers-reduced-motion: reduce)').matches;
const esc = t => String(t).replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);
const mark = (set, k) =>
  `<svg viewBox="0 0 24 24" fill="${MARKS[set][k][0]}"><path fill-rule="evenodd" d="${MARKS[set][k][1]}"/></svg>`;
const PLATS = [
  ['twitch', 'Twitch'],
  ['kick', 'Kick'],
  ['youtube', 'YouTube'],
  ['tiktok', 'TikTok'],
];
const FONTS = [
  ['Clean', '"Segoe UI Variable Text","Segoe UI",system-ui,sans-serif'],
  ['Sporty', 'Bahnschrift,"Arial Narrow",sans-serif'],
  ['Heavy', 'Impact,"Arial Black",sans-serif'],
  ['Code', '"Cascadia Mono",Consolas,monospace'],
  ['Story', 'Georgia,"Times New Roman",serif'],
  ['Fun', '"Comic Sans MS","Segoe Print",cursive'],
];
const BASE = {
  tone: 'one',
  melt: 12,
  indent: 1.7,
  face: 'letter',
  hs: 2,
  up: 0,
  idle: 'none',
  move: 'auto',
  bg: 'bubble',
  col: '12 15 20',
  op: 0.72,
  r: 18,
  ink: '#ffffff',
  font: 0,
  w: 500,
  s: 34,
  names: 'own',
  one: '#5ac8fa',
  icons: 1,
  badges: 1,
  fx: 'none',
  glow: 'platform',
  gmove: 'still',
  gpow: 1,
  bside: 'left',
  popc: '#11131a',
  tilt: 0.65,
  tagc: 'platform',
  tags: 'square',
  sign: '>',
  comes: 'rise',
  reveal: 'words',
  goes: 'fade',
  gone: 'strike',
  pace: 1,
  stay: 65,
  only: {},
  max: 6,
  flow: 'up',
  side: 'left',
  dir: 'right',
  run: 120,
  order: [
    'events',
    'bots',
    'cmds',
    'self',
    'mention',
    'reply',
    'emotes',
    'broadcaster',
    'mod',
    'vip',
    'sub',
    'first',
    'platform',
  ],
  mine: [],
  from: 'all',
  links: 0,
  big: 1,
  never: [],
  ev: { subev: 1, gift: 1, paid: 1, raid: 1, points: 0, follow: 0 },
  flook: 'match',
  fcol: '#6fd3c9',
  fcomes: 'pop',
  vlook: 'match',
  vcol: '#3c86a8',
  vwin: 'confetti',
  replies: 1,
  bots: 0,
  cmds: 0,
  deleted: 'vanish',
  hold: 0,
  off: {}, // your own chats it leaves out: a platform, or one channel as `platform:channel` (`twitch:` is the logged-in one)
  also: {}, // the extra chats it shows too, as `platform:channel`
  on: { feature: 1, vote: 1 },
  count: 'percent',
  pos: {
    chat: [70, 250, 620, 1],
    wide: [60, 262, 1800, 1],
    seats: [60, 262, 1500, 1],
    feature: [790, 850, 0, 1],
    vote: [1440, 80, 0, 1],
  },
  style: 'Bubbles',
  base: 'Bubbles',
  lang: 'en',
};
const STYLES = {
  Liquid: {
    bg: 'liquid',
    tone: 'name',
    ink: 'auto',
    op: 1,
    r: 26,
    w: 550,
    comes: 'melt',
    reveal: 'none',
    goes: 'melt',
    vlook: 'liquid',
  },
  Seats: {
    flow: 'seats',
    side: 'middle',
    col: '255 255 255',
    ink: '#15171d',
    op: 1,
    r: 18,
    w: 600,
    comes: 'pop',
    goes: 'shrink',
    flook: 'bubble',
    vlook: 'crowd',
  },
  Thread: { flow: 'thread', op: 0.8, r: 14, comes: 'slide', goes: 'fade' },
  Bubbles: {},
  Clean: { bg: 'none', comes: 'fade', reveal: 'blur', goes: 'blur' },
  Panel: { bg: 'panel', fx: 'soft', op: 0.8, comes: 'slide', reveal: 'rise' },
  Platforms: { only: 'theirs' },
  VIP: {
    fcol: '#ffd166',
    vcol: '#8a5a1f',
    op: 0.66,
    only: {
      vip: { fx: 'glow', glow: 'rainbow', gmove: 'run', s: 42, comes: 'jelly', reveal: 'colours' },
      sub: { fx: 'glow' },
      paid: { fx: 'pop', col: '255 209 102', op: 1, ink: '#15171d', s: 42, comes: 'pop' },
      mod: { fx: 'bar', col: '14 66 40', comes: 'open', reveal: 'wipe' },
      reply: { comes: 'swing' },
    },
  },
  Aura: {
    fx: 'glow',
    glow: 'name',
    gmove: 'breathe',
    gpow: 1.2,
    r: 20,
    op: 0.8,
    col: '10 12 20',
    comes: 'pop',
    reveal: 'blur',
    goes: 'blur',
    vlook: 'neon',
  },
  Neon: {
    gmove: 'flicker',
    fcol: '#a970ff',
    vcol: '#6a3fd6',
    fx: 'glow',
    op: 0.82,
    r: 12,
    font: 1,
    w: 500,
    col: '8 8 18',
    names: 'platform',
    comes: 'open',
    reveal: 'flicker',
    goes: 'close',
  },
  Sticker: {
    fcol: '#e0457b',
    vcol: '#ffd166',
    fx: 'pop',
    col: '255 255 255',
    op: 1,
    r: 16,
    ink: '#15171d',
    font: 5,
    w: 700,
    names: 'own',
    comes: 'jelly',
    reveal: 'wave',
    goes: 'fall',
  },
  Broadcast: {
    fcol: '#ff5a5f',
    vcol: '#c22f38',
    fx: 'tag',
    r: 4,
    op: 0.86,
    font: 1,
    w: 600,
    comes: 'open',
    reveal: 'blocks',
    goes: 'close',
  },
  Stripe: { fx: 'bar', r: 5, op: 0.66, names: 'platform', comes: 'whip', reveal: 'wipe', goes: 'whip' },
  Ticker: {
    flow: 'ticker',
    run: 140,
    bg: 'panel',
    fx: 'tag',
    r: 0,
    op: 0.9,
    font: 1,
    w: 600,
    vlook: 'versus',
    vcol: '#c22f38',
    fcol: '#ff5a5f',
    flook: 'banner',
  },
  LED: {
    flow: 'ticker',
    run: 100,
    bg: 'panel',
    r: 8,
    op: 0.96,
    col: '14 9 4',
    ink: '#ffb21a',
    font: 3,
    w: 700,
    s: 38,
    names: 'one',
    one: '#ff6a1a',
    vlook: 'eq',
    vcol: '#ff8a1a',
    fcol: '#ffb21a',
    flook: 'neon',
  },
  Strip: { flow: 'row', r: 30, op: 0.82, comes: 'jelly', reveal: 'words', goes: 'shrink', vlook: 'bubbles' },
  Toasts: {
    flow: 'down',
    r: 14,
    op: 0.88,
    fx: 'bar',
    comes: 'whip',
    reveal: 'blur',
    goes: 'slide',
    vlook: 'leader',
  },
  Subtitles: {
    flow: 'one',
    side: 'middle',
    bg: 'none',
    s: 54,
    w: 700,
    ink: '#ffffff',
    names: 'platform',
    comes: 'none',
    reveal: 'words',
    goes: 'blur',
    badges: 0,
    flook: 'caption',
  },
  Hacker: {
    fcol: '#d6ffe1',
    vcol: '#1f6b3c',
    bg: 'panel',
    fx: 'term',
    col: '3 10 6',
    op: 0.88,
    r: 6,
    ink: '#7dffa1',
    font: 3,
    w: 500,
    names: 'one',
    one: '#d6ffe1',
    comes: 'none',
    reveal: 'decode',
    goes: 'erase',
  },
  Cozy: {
    fcol: '#c2553a',
    vcol: '#e8b08f',
    col: '255 241 222',
    op: 0.96,
    r: 26,
    ink: '#5a3b2c',
    font: 4,
    w: 600,
    names: 'one',
    one: '#c2553a',
    comes: 'swing',
    reveal: 'words',
    goes: 'puff',
  },
  Loud: {
    fcol: '#ff4e6a',
    vcol: '#c22f50',
    flook: 'caption',
    vlook: 'columns',
    bg: 'none',
    font: 2,
    w: 400,
    s: 44,
    names: 'platform',
    comes: 'none',
    reveal: 'slam',
    goes: 'scatter',
    badges: 0,
  },
};
// One dial for how alive it all is. Auto is how the style was made; the rest go on top of any style, and stay when you switch.
const MOVING = ['comes', 'reveal', 'goes', 'idle', 'gmove', 'pace'],
  MOVES = {
    auto: ['Auto'],
    still: ['Still', { comes: 'none', reveal: 'none', goes: 'none', idle: 'none', gmove: 'still', pace: 1 }],
    calm: ['Calm', { comes: 'fade', reveal: 'none', goes: 'fade', idle: 'none', gmove: 'still', pace: 0.8 }],
    lively: [
      'Lively',
      { comes: 'rise', reveal: 'words', goes: 'slide', idle: 'breathe', gmove: 'breathe', pace: 1 },
    ],
    wild: ['Wild', { comes: 'whip', reveal: 'wave', goes: 'fall', idle: 'sway', gmove: 'run', pace: 1.15 }],
  };
const LOOK = [
    'tone',
    'melt',
    'indent',
    'face',
    'hs',
    'up',
    'idle',
    'flow',
    'side',
    'dir',
    'run',
    'bg',
    'col',
    'op',
    'r',
    'ink',
    'font',
    'w',
    's',
    'names',
    'one',
    'icons',
    'badges',
    'fx',
    'glow',
    'gmove',
    'gpow',
    'bside',
    'popc',
    'tilt',
    'tagc',
    'tags',
    'sign',
    'comes',
    'reveal',
    'goes',
    'gone',
    'pace',
    'only',
    'flook',
    'fcol',
    'fcomes',
    'vlook',
    'vcol',
    'vwin',
  ],
  INKS = ['#ffffff', '#15171d', '#ffe08a', '#7dffa1', '#8fe3ff', '#ffb3c7'],
  FILLS = ['12 15 20', '255 255 255', '58 28 96', '14 66 92', '120 28 52', '255 241 222'];
// What each platform gets with one click: its own colours, its own way in.
const TINT = {
  twitch: { col: '58 30 118', op: 0.86 },
  kick: { col: '20 78 14', op: 0.86 },
  youtube: { col: '122 20 26', op: 0.86 },
  tiktok: { col: '6 68 78', op: 0.86 },
};
const ENTRY = {
  twitch: { comes: 'open', reveal: 'glitch' },
  kick: { comes: 'whip', reveal: 'slam' },
  youtube: { comes: 'swing', reveal: 'wave' },
  tiktok: { comes: 'drop', reveal: 'colours' },
};
STYLES.Platforms.only = Object.fromEntries(PLATS.map(([p]) => [p, { ...TINT[p], ...ENTRY[p] }]));
// Whose messages a change is for. Someone can be two things (a mod who is also a sub): the one higher in S.order wins,
// and whatever it does not set comes from the next one down.
const ORDER = [
    'events',
    'bots',
    'cmds',
    'self',
    'mention',
    'reply',
    'emotes',
    'broadcaster',
    'mod',
    'vip',
    'sub',
    'first',
    'platform',
  ],
  IN_ROW = {
    events: ['subev', 'gift', 'paid', 'raid', 'points', 'follow'],
    platform: ['twitch', 'kick', 'youtube', 'tiktok'],
  },
  inRow = r => IN_ROW[r] || [r],
  PART = [
    'tone',
    'col',
    'op',
    'r',
    'ink',
    'font',
    'w',
    's',
    'names',
    'one',
    'fx',
    'glow',
    'gmove',
    'gpow',
    'bside',
    'popc',
    'tilt',
    'tagc',
    'tags',
    'sign',
    'comes',
    'reveal',
    'goes',
    'pace',
    'idle',
  ];
// The edges, and which setting holds each one's colour.
const EDGE_INK = { glow: 'glow', line: 'glow', bar: 'glow', pop: 'popc', tag: 'tagc' };
const isFor = (l, who) =>
  who === 'all' ||
  l.p === who ||
  l.b === who ||
  l.k === who ||
  l.ev === who ||
  !!l.is?.includes(who) ||
  (who === 'reply' && !!l.re);
// Still means still: nobody's own motion gets through.
const ownLook = (l, o) => {
  const own = Object.assign(
    {},
    ...o.order
      .flatMap(inRow)
      .reverse()
      .map(w => (w === 'self' ? viewerLook(l, o) : o.only[w] && isFor(l, w) ? o.only[w] : null)),
  );
  if (o.move === 'still') for (const x of MOVING) delete own[x];
  return own;
};
const hexOf = v =>
    v[0] === '#'
      ? v
      : '#' +
        v
          .split(' ')
          .map(n => (+n).toString(16).padStart(2, '0'))
          .join(''),
  rgbOf = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)).join(' ');
const copy = o => JSON.parse(JSON.stringify(o));
let S = copy(BASE),
  who = 'all',
  k = 1;
const lookOf = n => ({ ...Object.fromEntries(LOOK.map(x => [x, BASE[x]])), ...STYLES[n] });
// What a look may hold. A saved one is read through this, so an old or hand-edited file still draws.
const CHOICES = () => ({
  tone: ['one', 'name', 'platform'],
  bg: ['none', 'bubble', 'lines', 'panel', 'liquid'],
  fx: ['none', 'line', 'glow', 'soft', 'bar', 'pop', 'tag', 'term'],
  gmove: ['still', 'breathe', 'run', 'flicker'],
  bside: ['left', 'right', 'below'],
  tags: ['square', 'round', 'slant', 'under'],
  flow: ['up', 'down', 'row', 'ticker', 'one', 'thread', 'seats'],
  side: ['left', 'middle', 'right'],
  dir: ['left', 'right'],
  names: ['own', 'platform', 'one'],
  face: ['letter', 'icon'],
  idle: ['none', 'float', 'breathe', 'sway', 'shine'],
  comes: Object.keys(COMES),
  reveal: Object.keys(REVEALS),
  goes: Object.keys(GOES),
  gone: Object.keys(GOES),
  fcomes: Object.keys(COMES),
  flook: Object.keys(FEATS),
  vlook: Object.keys(VOTES),
  vwin: Object.keys(WINS),
  count: ['percent', 'votes', 'both'],
  deleted: ['vanish', 'note', 'cover'],
  from: ['all', 'subs', 'vips'],
  lang: ['en', 'es'],
});
const RANGES = {
  melt: [1, 30],
  indent: [0.8, 3.4],
  hs: [1.2, 3.4],
  op: [0, 1],
  r: [0, 40],
  font: [0, FONTS.length - 1],
  w: [100, 900],
  s: [12, 90],
  gpow: [0.4, 3],
  tilt: [0, 3],
  pace: [0.5, 1.8],
  stay: [5, 65],
  max: [1, 15],
  run: [40, 260],
};
const COLOURS = {
  col: /^\d{1,3} \d{1,3} \d{1,3}$/,
  ink: /^(auto|#[0-9a-f]{6})$/i,
  one: /^#[0-9a-f]{6}$/i,
  glow: /^(platform|name|rainbow|#[0-9a-f]{6})$/i,
  popc: /^(platform|name|#[0-9a-f]{6})$/i,
  tagc: /^(platform|name|#[0-9a-f]{6})$/i,
  fcol: /^#[0-9a-f]{6}$/i,
  vcol: /^#[0-9a-f]{6}$/i,
};
function tidy(look) {
  const good = {},
    choices = CHOICES(),
    isPlain = v => v && typeof v === 'object' && !Array.isArray(v);
  for (const [key, value] of Object.entries(isPlain(look) ? look : {})) {
    if (choices[key]) {
      if (choices[key].includes(value)) good[key] = value;
    } else if (RANGES[key]) {
      const n = +value;
      if (Number.isFinite(n)) good[key] = Math.min(RANGES[key][1], Math.max(RANGES[key][0], n));
      if (key === 'font' && key in good) good[key] = Math.round(good[key]);
    } else if (COLOURS[key]) {
      if (typeof value === 'string' && COLOURS[key].test(value)) good[key] = value;
    } else if (key === 'only') {
      if (isPlain(value))
        good.only = Object.fromEntries(
          Object.entries(value)
            .filter(([who]) => WHOM.includes(who))
            .map(([who, own]) => {
              const o = tidy(own);
              return [who, Object.fromEntries(PART.filter(x => x in o).map(x => [x, o[x]]))];
            }),
        );
    } else if (key === 'sign' || key === 'style' || key === 'base' || key === 'move') {
      if (typeof value === 'string') good[key] = value.slice(0, 40);
    } else if (key === 'mine') {
      if (Array.isArray(value))
        good.mine = value
          .filter(m => isPlain(m) && m.id > 0)
          .slice(0, 60)
          .map(m => ({ id: +m.id, name: String(m.name || '').slice(0, 24), look: tidy(m.look) }));
    } else if (key === 'order') {
      if (Array.isArray(value))
        good.order = [...new Set([...value.filter(r => ORDER.includes(r)), ...ORDER])];
    } else if (key === 'never') {
      if (Array.isArray(value)) good.never = value.map(String).filter(Boolean).slice(0, 40);
    } else if (key === 'pos') {
      if (isPlain(value))
        good.pos = Object.fromEntries(
          Object.entries(value).filter(
            ([id, p]) => BASE.pos[id] && Array.isArray(p) && p.length === 4 && p.every(Number.isFinite),
          ),
        );
    } else if (key === 'on' || key === 'ev' || key === 'off' || key === 'also') {
      if (isPlain(value))
        good[key] = Object.fromEntries(Object.entries(value).map(([k, v]) => [k, v ? 1 : 0]));
    } else if (key === 'handmade') {
      if (value) good.handmade = 1; // the layout was picked by hand, so a style leaves it be (styleLook)
    } else if (key in BASE && typeof BASE[key] === 'number') good[key] = value ? 1 : 0;
  }
  return good;
}
// A whole overlay from what was saved: what is missing or makes no sense stays as it comes.
function readSaved(saved) {
  const base = copy(BASE),
    good = tidy(saved);
  for (const part of ['pos', 'on', 'ev']) good[part] = { ...base[part], ...good[part] };
  for (const part of ['off', 'also'])
    good[part] = Object.fromEntries(Object.entries(good[part] || {}).filter(([k, v]) => v && /^[\w:.-]+$/.test(k)));
  if (!MOVES[good.move] && good.move !== '') good.move = 'auto';
  return { ...base, ...good };
}
const WHOM = ORDER.flatMap(inRow);
