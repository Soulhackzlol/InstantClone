// ---- a viewer's own look, typed in chat: "!me pink fun glow" ----
const HUES = {
  red: '#e5484d',
  orange: '#ff8a3c',
  gold: '#ffc94d',
  yellow: '#ffe66b',
  lime: '#b5f25c',
  green: '#2fa866',
  mint: '#7ff0c3',
  teal: '#1f9e9a',
  cyan: '#5fe0ff',
  sky: '#8cc8ff',
  blue: '#3566e8',
  navy: '#14284f',
  purple: '#6a3fd6',
  lilac: '#c5a6ff',
  pink: '#ff8fd0',
  rose: '#d63a6f',
  brown: '#7a4a2b',
  cream: '#fff1de',
  white: '#ffffff',
  gray: '#6b7280',
  black: '#0c0f14',
};
const EDGES = {
    glow: { fx: 'glow', glow: 'name', gmove: 'still' },
    pulse: { fx: 'glow', glow: 'name', gmove: 'breathe' },
    rainbow: { fx: 'glow', glow: 'rainbow', gmove: 'run' },
    stripe: { fx: 'bar' },
    frame: { fx: 'line', glow: 'name' },
    shadow: { fx: 'soft' },
    prompt: { fx: 'term' },
    sticker: { fx: 'pop' },
    tag: { fx: 'tag' },
    plain: { fx: 'none' },
    round: { r: 30 },
    square: { r: 3 },
  },
  SIZES = { small: 0.8, big: 1.3 },
  IDLE_WORDS = ['float', 'breathe', 'sway', 'shine'],
  THEMES = ['Neon', 'Aura', 'Cozy', 'Hacker', 'Broadcast'];
// What each part a viewer may change sets (chat_look.rs PARTS).
const CAN = {
  colour: ['tone', 'col', 'op', 'ink', 'names', 'one'],
  font: ['font', 'w'],
  size: ['z'],
  edge: ['fx', 'glow', 'gmove', 'gpow', 'bside', 'popc', 'tilt', 'tagc', 'tags', 'sign', 'r'],
  motion: ['comes', 'reveal', 'goes', 'pace', 'idle'],
};
const lum = c => {
    const [r, g, b] = c.split(' ').map(n => {
      n /= 255;
      return n <= 0.04 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  },
  ratio = (a, b) => {
    const x = lum(a),
      y = lum(b);
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  };
// Any words, any order. A colour alone is the background; "text", "name" and "glow" aim the next one, "out" is for leaving.
function readWords(text) {
  const look = {},
    odd = [];
  let aim = 'bg';
  for (const w of text
    .toLowerCase()
    .split(/[\s,]+/)
    .filter(Boolean)) {
    // "constructor" and its like are in every list here without being a word of it.
    if (w in {}) {
      odd.push(w);
      continue;
    }
    const c =
        HUES[w] ||
        (/^#[0-9a-f]{6}$/.test(w)
          ? w
          : /^#[0-9a-f]{3}$/.test(w)
            ? '#' + [...w.slice(1)].map(x => x + x).join('')
            : ''),
      theme = THEMES.find(n => n.toLowerCase() === w),
      font = FONTS.findIndex(f => f[0].toLowerCase() === w);
    if (['bg', 'text', 'name', 'out'].includes(w)) {
      aim = w;
      continue;
    }
    if (c) {
      if (aim === 'text') look.ink = c;
      else if (aim === 'name') Object.assign(look, { names: 'one', one: c });
      else if (aim === 'glow' || aim === 'popc' || aim === 'tagc') look[aim] = c;
      else Object.assign(look, { tone: 'one', col: rgbOf(c), op: 0.96, ink: look.ink || 'auto' });
      aim = 'bg';
      continue;
    }
    if (aim === 'out' && GOES[w] && w !== 'none') look.goes = w;
    else if (theme) for (const n of PART) n !== 's' && n in STYLES[theme] && (look[n] = STYLES[theme][n]);
    else if (EDGES[w]) {
      const { fx, ...rest } = EDGES[w];
      Object.assign(look, rest);
      if (fx && !(/pulse|rainbow/.test(w) && /line|bar/.test(look.fx))) look.fx = fx;
      if (/^(glow|stripe|frame|sticker|tag)$/.test(w)) {
        aim = EDGE_INK[fx];
        continue;
      }
    } else if (font >= 0) look.font = font;
    else if (SIZES[w]) look.z = SIZES[w];
    else if (IDLE_WORDS.includes(w)) look.idle = w;
    else if (COMES[w] && w !== 'none') look.comes = w;
    else if (REVEALS[w === 'typing' ? 'type' : w] && w !== 'none') look.reveal = w === 'typing' ? 'type' : w;
    else odd.push(w);
    aim = 'bg';
  }
  // Nobody gets to be unreadable: text too close to its background goes back to black or white.
  if (look.col && look.ink && look.ink !== 'auto' && ratio(rgbOf(look.ink), look.col) < 3) look.ink = 'auto';
  if (look.col && look.one && ratio(rgbOf(look.one), look.col) < 2)
    look.one = hexOf(rgbOf(autoInk(look.col)));
  return { look, odd };
}
function viewerLook(l, o) {
  const m = l.look && wordsOf(l.look);
  if (!m) return null;
  const own = {};
  for (const k in CAN) if (l.can.includes(k)) for (const n of CAN[k]) if (n in m.look) own[n] = m.look[n];
  if (own.z) {
    own.s = Math.round(o.s * own.z);
    delete own.z;
  }
  if (own.ink && !own.col && own.ink !== 'auto' && o.bg !== 'none' && ratio(rgbOf(own.ink), o.col) < 3)
    delete own.ink;
  if (own.col && (own.fx || o.fx) !== 'tag' && !own.one) {
    const name = o.names === 'one' ? o.one : o.names === 'platform' ? MARKS.p[l.p][0] : l.c;
    if (ratio(rgbOf(name), own.col) < 2.6)
      Object.assign(own, { names: 'one', one: hexOf(rgbOf(autoInk(own.col))) });
  }
  return own;
}
// The same words come back with every line of the same viewer.
const readings = new Map();
function wordsOf(text) {
  let look = readings.get(text);
  if (!look) {
    if (readings.size > 300) readings.clear();
    look = readWords(text);
    readings.set(text, look);
  }
  return look;
}
