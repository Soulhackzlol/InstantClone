// Drawing the deck and pressing its keys. Tiles are kept by id, so a
// redraw moves and updates them instead of rebuilding them.

const CORNERS = { round: '18px', soft: '11px', square: '5px' };
let cellW = 80, cellH = 80;

function px(tile) {
  return {
    left: tile.x * (cellW + GAP), top: tile.y * (cellH + GAP),
    width: tile.w * cellW + (tile.w - 1) * GAP, height: tile.h * cellH + (tile.h - 1) * GAP,
  };
}

function place(el, tile) {
  const p = px(tile);
  el.style.left = `${p.left}px`;
  el.style.top = `${p.top}px`;
  el.style.width = `${p.width}px`;
  el.style.height = `${p.height}px`;
}

// Tallest a row grows to fill the screen, against its width.
const ROW_STRETCH = 1.3;
const ROW_MAX = 132;
// The deck's bottom padding (deck.css), which the rows fill up to: taller in
// edit mode, where the bar with Look and Add sits over the tabs.
const DECK_FOOT = 100;
const EDIT_FOOT = 170;

function measure() {
  const deck = $('deck');
  const style = getComputedStyle(deck);
  const width = deck.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  cellW = Math.max(56, (width - GAP * (COLS - 1)) / COLS);
  // While editing, rows keep the height edit mode started with, so a tile
  // moved to a new row doesn't resize every other one under the finger.
  if (S.editing && deck._editRowH) {
    cellH = deck._editRowH;
    return;
  }
  const tiles = currentTab()?.tiles || [];
  const rows = tiles.reduce((n, t) => Math.max(n, t.y + t.h), 0);
  const room = deck.clientHeight - parseFloat(style.paddingTop) - (S.editing ? EDIT_FOOT : DECK_FOOT);
  const fill = rows ? (room - GAP * (rows - 1)) / rows : 0;
  cellH = Math.max(Math.min(cellW, 120), Math.min(fill, cellW * ROW_STRETCH, ROW_MAX));
  deck._editRowH = S.editing ? cellH : 0;
}

/** The deck's look, as picked in Look (or on the PC). */
function applyLook() {
  const look = S.deck?.look || {};
  const quiet = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const motion = look.motion === 'full' && quiet ? 'calm' : (look.motion || 'full');
  const app = $('app');
  app.className = ['app', `look-${look.keys || 'mixed'}`, `ico-${look.icons || 'line'}`, `pr-${look.press || 'pop'}`, `mo-${motion}`, S.editing ? 'editing' : ''].join(' ').trim();
  app.style.setProperty('--tr', CORNERS[look.corners] || CORNERS.round);
}

function renderTabs() {
  const bar = $('tabbar');
  const tabs = S.deck?.tabs || [];
  const html = tabs.map((tab, i) => `<button class="tb${i === S.tab ? ' on' : ''}" type="button" data-tab="${i}">${svg(tab.icon)}<span${keepName(tab.name)}>${esc(tab.name)}</span></button>`).join('')
    + `<button class="tb add" type="button" data-tab="add" aria-label="Add a tab"${tabs.length >= MAX_TABS ? ' disabled' : ''}>${svg('plus')}<span>New tab</span></button>`;
  bar.classList.toggle('solo', tabs.length <= 1);
  if (bar._html !== html) {
    bar.innerHTML = html;
    bar._html = html;
  }
}

function renderDeck() {
  measure();
  applyLook();
  renderTabs();
  $('edit-btn').classList.toggle('done', S.editing);
  setText($('edit-btn').querySelector('span'), S.editing ? 'Done' : 'Edit');
  $('hd-edit').hidden = !S.editing;
  const canvas = $('canvas');
  const tab = currentTab();
  const tiles = tab ? tab.tiles : [];
  const seen = new Set();
  for (const t of tiles) {
    seen.add(t.id);
    let el = canvas.querySelector(`.t[data-id="${t.id}"]`);
    if (!el) {
      el = document.createElement('div');
      el.dataset.id = t.id;
      el.setAttribute('role', PANELS.includes(t.type) ? 'group' : 'button');
      canvas.appendChild(el);
      if (canvas._ready) el.classList.add('fresh');
    }
    const shape = tileShape(t);
    if (el._shape !== shape) {
      const fresh = el.classList.contains('fresh');
      el.className = tileClasses(t) + (fresh ? ' fresh' : '');
      el.innerHTML = tileInner(t);
      el._shape = shape;
      el._on = undefined;
      // Rebuilt panels draw their lists again from the feed.
      el._chatLast = 0;
      el._eventsKey = el._mixNames = undefined;
    }
    el.setAttribute('aria-label', t.label || KIND[t.type] || 'Key');
    el.classList.toggle('sel', S.editing && S.sel === t.id);
    if (!el.classList.contains('dragging') && !el.classList.contains('sizing')) place(el, t);
    updateTile(el, t);
  }
  canvas.querySelectorAll('.t').forEach(el => { if (!seen.has(el.dataset.id)) el.remove(); });
  canvas._ready = true;
  renderSlots(tiles);
}

/** Edit mode shows the empty cells, two rows past the last tile. */
function renderSlots(tiles) {
  const canvas = $('canvas');
  const rows = tiles.reduce((n, t) => Math.max(n, t.y + t.h), 0);
  const shown = S.editing ? rows + 2 : rows;
  canvas.style.height = `${Math.max(0, shown * (cellH + GAP) - GAP)}px`;
  canvas.querySelectorAll('.slot').forEach(s => s.remove());
  let empty = canvas.querySelector('.empty');
  if (!tiles.length) {
    if (!empty) {
      empty = document.createElement('div');
      empty.className = 'empty';
      canvas.appendChild(empty);
    }
    empty.innerHTML = S.editing ? '<b>Nothing here yet</b>Tap Add for keys, scenes, counters<br>and the delay.'
      : '<b>Nothing here yet</b>Tap Edit, then Add.';
  } else if (empty) {
    empty.remove();
  }
  if (!S.editing) return;
  const frag = document.createDocumentFragment();
  for (let y = 0; y < shown; y++) {
    for (let x = 0; x < COLS; x++) {
      const cell = { x, y, w: 1, h: 1 };
      if (tiles.some(t => overlaps(t, cell))) continue;
      const slot = document.createElement('span');
      slot.className = 'slot';
      const p = px(cell);
      Object.assign(slot.style, { left: `${p.left}px`, top: `${p.top}px`, width: `${p.width}px`, height: `${p.height}px` });
      frag.appendChild(slot);
    }
  }
  canvas.prepend(frag);
}

/** The feed changed: only live values move. */
function renderLive() {
  renderReadout();
  const canvas = $('canvas');
  for (const t of currentTab()?.tiles || []) {
    const el = canvas.querySelector(`.t[data-id="${t.id}"]`);
    if (el) updateTile(el, t);
  }
}

function switchTab(i) {
  if (i === S.tab || !S.deck?.tabs[i]) return;
  const app = $('app');
  app.classList.add('fading');
  setTimeout(() => {
    S.tab = i;
    S.sel = '';
    $('canvas').innerHTML = '';
    $('canvas')._ready = false;
    renderDeck();
    $('deck').scrollTop = 0;
    requestAnimationFrame(() => app.classList.remove('fading'));
  }, 140);
}

// ---- Pressing (not editing) ----

function flash(el) {
  el.classList.remove('flash');
  void el.offsetWidth;
  el.classList.add('flash');
  clearTimeout(el._flashTimer);
  el._flashTimer = setTimeout(() => el.classList.remove('flash'), FLASH_MS);
}

/** What a tap on a tile (or one of its buttons) asks for. */
function actionFor(t, button) {
  if (button) return button.dataset.act === 'main' ? button.dataset.main : button.dataset.act;
  switch (t.type) {
    case 'counter': return 'add';
    case 'timer': {
      const timer = (S.feed.goals?.timers || []).find(x => x.id === t.src);
      return timer?.running ? 'pause' : 'start';
    }
    case 'delay': return delayView(S.feed).main;
    default: return '';
  }
}

async function fire(t, el, action) {
  if (t.type === 'goal') return;
  flash(el);
  const r = await call('POST', '/press', { tile: t.id, action });
  if (!r.ok) {
    toast(r.error, true);
    buzz([10, 60, 10]);
  }
}

/** A key held down: hold keys fire once the fill completes; others on release. */
function pressStart(e, el) {
  const t = findTile(el.dataset.id);
  if (!t) return;
  const button = e.target.closest('button');
  const start = { x: e.clientX, y: e.clientY };
  let done = false;
  const finish = () => {
    done = true;
    el.classList.remove('pressed', 'holding');
    clearTimeout(holdTimer);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', cancel);
    window.removeEventListener('pointermove', move);
  };
  const holds = t.hold && !button;
  let holdTimer = 0;
  if (holds) {
    el.classList.add('holding');
    buzz(8);
    holdTimer = setTimeout(() => {
      if (done) return;
      finish();
      buzz(18);
      fire(t, el, actionFor(t, null));
    }, HOLD_MS);
  } else {
    el.classList.add('pressed');
  }
  const move = ev => {
    if (Math.hypot(ev.clientX - start.x, ev.clientY - start.y) > DRAG_SLOP * 2) cancel();
  };
  const up = () => {
    if (done) return;
    finish();
    if (holds) {
      toast(t.act === 'cut' ? 'Hold Cut now until it fills.' : 'Hold this key until it fills.');
      return;
    }
    buzz(8);
    fire(t, el, actionFor(t, button));
  };
  const cancel = () => { if (!done) finish(); };
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', cancel);
  window.addEventListener('pointermove', move);
}

// ---- Panels ----

// Fastest a dragged fader sends its volume: OBS gets a smooth move, not a flood.
const FADER_SEND_MS = 90;
// How long a let-go fader ignores the feed, so OBS's answer can catch up.
const FADER_SETTLE_MS = 800;

/** A button inside a panel: skip or replay an alert, mute a source. */
async function panelPress(t, button) {
  const act = button.dataset.act;
  const body = { tile: t.id, action: act };
  if (act === 'replay') body.id = Number(button.dataset.id);
  if (act === 'mute') {
    const row = button.closest('.mx');
    body.src = row.dataset.src;
    body.value = !row.classList.contains('muted');
    row.classList.toggle('muted', body.value);
  }
  buzz(8);
  flash(button);
  const r = await call('POST', '/press', body);
  if (!r.ok) {
    toast(r.error, true);
    buzz([10, 60, 10]);
  }
}

/** A fader moving: show the level at once, send it at most every FADER_SEND_MS. */
function faderMoved(e) {
  const fader = e.target.closest('.mx-f');
  const el = fader?.closest('.t');
  const t = el && findTile(el.dataset.id);
  if (!t || S.editing) return;
  const row = fader.closest('.mx');
  const mul = Number(fader.value) ** 3;
  fader._held = true;
  clearTimeout(fader._release);
  fader.style.setProperty('--v', `${Number(fader.value) * 100}%`);
  setText(row.querySelector('small'), dbText(mul));
  const send = () => {
    fader._sentAt = Date.now();
    call('POST', '/press', { tile: t.id, action: 'volume', src: row.dataset.src, value: mul })
      .then(r => { if (!r.ok) toast(r.error, true); });
  };
  clearTimeout(fader._pending);
  if (e.type === 'change') {
    send();
    fader._release = setTimeout(() => { fader._held = false; }, FADER_SETTLE_MS);
  } else if (Date.now() - (fader._sentAt || 0) >= FADER_SEND_MS) {
    send();
  } else {
    fader._pending = setTimeout(send, FADER_SEND_MS);
  }
}

/** A long press on empty space or the tab bar opens edit mode (never on a key). */
function longPressToEdit(e) {
  if (S.editing || e.target.closest('.t')) return;
  const start = { x: e.clientX, y: e.clientY };
  const timer = setTimeout(() => {
    cleanup();
    buzz(12);
    setEditing(true);
  }, LONG_PRESS_MS);
  const move = ev => { if (Math.hypot(ev.clientX - start.x, ev.clientY - start.y) > DRAG_SLOP) cleanup(); };
  const cleanup = () => {
    clearTimeout(timer);
    window.removeEventListener('pointerup', cleanup);
    window.removeEventListener('pointercancel', cleanup);
    window.removeEventListener('pointermove', move);
  };
  window.addEventListener('pointerup', cleanup);
  window.addEventListener('pointercancel', cleanup);
  window.addEventListener('pointermove', move);
}

function wireDeck() {
  $('canvas').addEventListener('pointerdown', e => {
    const el = e.target.closest('.t');
    if (S.editing) {
      editPointerDown(e, el);
      return;
    }
    if (el && !PANELS.includes(findTile(el.dataset.id)?.type)) pressStart(e, el);
  });
  $('canvas').addEventListener('click', e => {
    const button = e.target.closest('.pn button');
    const t = button && !S.editing && findTile(button.closest('.t').dataset.id);
    if (t) panelPress(t, button);
  });
  $('canvas').addEventListener('input', faderMoved);
  $('canvas').addEventListener('change', faderMoved);
  $('deck').addEventListener('pointerdown', longPressToEdit);
  $('tabbar').addEventListener('pointerdown', longPressToEdit);
  $('tabbar').addEventListener('click', e => {
    const b = e.target.closest('.tb');
    if (!b) return;
    if (b.dataset.tab === 'add') return addTab();
    const i = Number(b.dataset.tab);
    if (S.editing && i === S.tab) return openTabSheet(i);
    buzz(5);
    switchTab(i);
  });
  $('edit-btn').addEventListener('click', () => setEditing(!S.editing));
  $('add-btn').addEventListener('click', () => openLibrary());
  $('look-btn').addEventListener('click', () => openLookSheet());
  // Context menus and text picking would fight long presses.
  document.addEventListener('contextmenu', e => e.preventDefault());
  addEventListener('resize', () => { if (S.deck) renderDeck(); });
}
