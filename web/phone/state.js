// What the page knows, talking to InstantClone, and small helpers.

const COLS = 4;
const GAP = 8;
const MAX_H = 8;
const MAX_TABS = 8;
const MAX_TILES = 48;
const DRAG_SLOP = 6;
const LONG_PRESS_MS = 500;
const HOLD_MS = 700;
const FLASH_MS = 520;
const TOAST_MS = 2600;
// The smallest size each tile keeps its content readable at, in cells
// (phone::deck TYPES).
const MIN = { key: [1, 1], toggle: [1, 1], scene: [1, 1], counter: [1, 1], timer: [1, 1], value: [1, 1], goal: [1, 1], delay: [2, 1],
  chat: [2, 2], alerts: [2, 2], mixer: [2, 2] };
const KIND = { key: 'Key', toggle: 'Toggle key', scene: 'Scene key', counter: 'Counter', timer: 'Timer', value: 'Live value', goal: 'Goal', delay: 'Delay panel',
  chat: 'Chat panel', alerts: 'Events panel', mixer: 'Mixer panel' };
// The deck's own words show in the page's language. Every other name came
// from a person or from OBS ("Game", "Ending") and stays exactly as written.
const OWN_NAMES = new Set([...Object.values(KIND), 'Clip it', 'Save replay', 'Highlight', 'Mute mic', 'Camera', 'Deaths',
  'Arm delay', 'Cut now', 'Delay', 'New key', 'New toggle', 'Scene', 'Live', 'Scenes', 'Chat', 'Events', 'Mixer']);

const S = {
  /** The deck as saved, and the version of it the page started from. */
  deck: null,
  rev: 0,
  /** What /deck said can go on the deck (ready keys, integrations, scenes...). */
  info: null,
  /** The latest feed frame: the delay, key looks, counters, goals. */
  feed: {},
  /** Server clock minus ours, for timers. */
  skew: 0,
  tab: 0,
  editing: false,
  /** The tile picked in edit mode. */
  sel: '',
  /** Edits not saved yet. */
  dirty: false,
  /** Undo while editing: decks to go back and forward to, the deck as it
   * stands, and the field last typed in (typing in it is one step). */
  undo: [],
  redo: [],
  snap: '',
  merge: '',
  mergeAt: 0,
};

const $ = id => document.getElementById(id);

// Where the deck's calls live: the root on a phone, /phone/deck in the PC's
// editor (Integrations, Phone deck), which is already signed in.
const BASE = location.pathname.replace(/\/+$/, '');

/** Ask InstantClone. Never throws: `ok` false with an `error` to show. */
async function call(method, path, body) {
  try {
    const r = await fetch(BASE + path, {
      method,
      headers: body ? { 'content-type': 'application/json' } : {},
      body: body ? JSON.stringify(body) : undefined,
      credentials: 'same-origin',
      cache: 'no-store',
    });
    const data = await r.json().catch(() => ({}));
    return { ok: r.ok && data.ok !== false, status: r.status, data, error: data.error || (r.ok ? '' : `InstantClone said ${r.status}.`) };
  } catch (e) {
    return { ok: false, status: 0, data: {}, error: "Can't reach InstantClone. Is this phone on the same Wi-Fi?" };
  }
}

let toastTimer = 0;
function toast(text, bad) {
  const el = $('toast');
  el.textContent = text;
  el.classList.toggle('bad', !!bad);
  el.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('show'), TOAST_MS);
}

/** A short buzz where the phone supports it (Android); iPhone shows the motion only. */
function buzz(ms) {
  try { if (navigator.vibrate) navigator.vibrate(ms); } catch (e) { /* no vibration here */ }
}

function currentTab() {
  return S.deck ? S.deck.tabs[Math.min(S.tab, S.deck.tabs.length - 1)] : null;
}

function findTile(id) {
  for (const tab of S.deck?.tabs || []) {
    const tile = tab.tiles.find(t => t.id === id);
    if (tile) return tile;
  }
  return null;
}

function newId(prefix) {
  const bytes = new Uint8Array(5);
  crypto.getRandomValues(bytes);
  return prefix + Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
}

function overlaps(a, b) {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

/** The first spot a w x h tile fits on this tab, reading row by row. */
function freeSpot(tiles, w, h) {
  for (let y = 0; y < 200; y++) {
    for (let x = 0; x + w <= COLS; x++) {
      const spot = { x, y, w, h };
      if (!tiles.some(t => overlaps(t, spot))) return { x, y };
    }
  }
  return { x: 0, y: 0 };
}

/** Seconds as the delay reads: 30.0 s, or 1:05 past a minute. */
function fmtDelay(ms) {
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(1)} s`;
  const whole = Math.round(s);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

/** A delay inside a sentence, as the dashboard words it: 30s, 1m 05s, 1h 5m. */
function sayDelay(ms) {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60), r = s % 60;
  if (m >= 60) return m % 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m / 60}h`;
  return r ? `${m}m ${String(r).padStart(2, '0')}s` : `${m}m`;
}

/** A timer's clock: 4:05, or 1:02:09 past the hour. */
function fmtClock(ms) {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(total / 3600), m = Math.floor(total / 60) % 60, s = total % 60;
  return h ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}` : `${m}:${String(s).padStart(2, '0')}`;
}

function isOwnName(text) {
  return OWN_NAMES.has(text) || /^Tab \d+$/.test(text);
}

/** ' translate="no"' for a name the page's translator must leave alone. */
function keepName(text, own = isOwnName(text)) {
  return own ? '' : ' translate="no"';
}

/** A name as an input shows it: the deck's own words as they read on screen. */
function shownName(text) {
  return (isOwnName(text) && window.tr?.exact?.(text)) || text;
}
