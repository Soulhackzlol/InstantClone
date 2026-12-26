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
  renderTools(tiles);
}

// The picked tile's tools: its width, to keep them inside the deck.
const TOOLS_W = 148;
const TOOLS_H = 44;
/** Closest the caret gets to the pill's ends: past it, the rounded corner. */
const TOOLS_CARET_MIN = 18;

/** Edit mode: the picked tile's tools, above it (below it on the top row), pointing at it. */
function renderTools(tiles) {
  const canvas = $('canvas');
  let tools = canvas.querySelector('.tools');
  const t = S.editing && tiles.find(x => x.id === S.sel);
  if (!t) {
    tools?.remove();
    return;
  }
  if (!tools) {
    tools = document.createElement('div');
    tools.className = 'tools';
    tools.innerHTML = [['settings', 'sliders', 'Settings'], ['duplicate', 'copy', 'Duplicate'], ['remove', 'trash', 'Remove']]
      .map(([act, icon, label]) => `<button type="button" data-tool="${act}" title="${label}" aria-label="${label}">${svg(icon)}</button>`).join('');
    canvas.appendChild(tools);
  }
  const p = px(t);
  const room = canvas.clientWidth;
  const centre = Math.max(TOOLS_W / 2, Math.min(room - TOOLS_W / 2, p.left + p.width / 2));
  const above = p.top >= TOOLS_H + GAP;
  const left = centre - TOOLS_W / 2;
  tools.style.left = `${left}px`;
  tools.style.top = `${above ? p.top - TOOLS_H - GAP : p.top + p.height + GAP}px`;
  tools.classList.toggle('below', !above);
  // The caret stays on the pill's straight edge, at the tile's middle.
  const caret = Math.max(TOOLS_CARET_MIN, Math.min(TOOLS_W - TOOLS_CARET_MIN, p.left + p.width / 2 - left));
  tools.style.setProperty('--caret', `${caret}px`);
}

function toolPressed(act) {
  const t = findTile(S.sel);
  if (!t) return;
  if (act === 'settings') openTileSheet(t);
  else if (act === 'duplicate') duplicateTile(t.id);
  else if (act === 'remove') removeTile(t.id);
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
  renderPins();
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
    // Its body only ever turns the delay on: a brush mid-game must not cut.
    case 'delay': return delayView(S.feed).main === 'on' ? 'on' : '';
    default: return '';
  }
}

async function fire(t, el, action) {
  if (t.type === 'goal' || (t.type === 'delay' && !action)) return;
  flash(el);
  // Nothing to send: turning on a delay that is on does nothing.
  if ((t.act === 'on' || action === 'on') && S.feed.phase === 'active') {
    toast('Already on.');
    return;
  }
  const r = await call('POST', '/press', { tile: t.id, action });
  if (!r.ok) {
    toast(r.error, true);
    buzz([10, 60, 10]);
  }
}

/** A key held down: hold keys fire once the fill completes; others on release. */
function pressStart(e, el) {
  const t = findTile(el.dataset.id);
  if (!t || e.button > 0 || keysJustMoved()) return;
  const button = e.target.closest('button');
  // Only this finger: another one lifting must not press or let go of it.
  const mine = ev => ev.pointerId === e.pointerId;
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
    if (mine(ev) && Math.hypot(ev.clientX - start.x, ev.clientY - start.y) > DRAG_SLOP * 2) finish();
  };
  const up = ev => {
    if (done || !mine(ev)) return;
    finish();
    if (holds) {
      toast(t.act === 'cut' ? 'Hold Cut now until it fills.' : 'Hold this key until it fills.');
      return;
    }
    buzz(8);
    fire(t, el, actionFor(t, button));
  };
  const cancel = ev => { if (mine(ev)) finish(); };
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
  if (act === 'off-air') return putOnStream(0);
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

function closeChatAsk() {
  document.querySelectorAll('.cm-put').forEach(b => b.remove());
}

/** A tap on a chat line offers to show it on stream (or to take it off),
 * and a tap on that does it: one tap alone never puts anything on air. */
function chatTapped(row, put) {
  buzz(5);
  const live = row.classList.contains('live');
  if (!put) {
    const open = row.querySelector('.cm-put');
    closeChatAsk();
    if (open) return;
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'cm-put';
    b.textContent = live ? 'Take it off stream' : 'Show on stream';
    row.append(b);
    b.scrollIntoView({ block: 'nearest' });
    return;
  }
  closeChatAsk();
  putOnStream(live ? 0 : Number(row.dataset.id));
}

/** Shows the chat line `id` on stream, or takes the one there off with 0. */
async function putOnStream(id) {
  const r = await call('POST', '/feature', { id });
  if (!r.ok) toast(r.error, true);
  else if (id && !r.data.shown) toast('No overlay in OBS shows messages yet. Add a Featured message layer to one.', true);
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
    if (e.target.closest('.tools')) return;
    const el = e.target.closest('.t');
    if (S.editing) {
      editPointerDown(e, el);
      return;
    }
    if (el && !PANELS.includes(findTile(el.dataset.id)?.type)) pressStart(e, el);
  });
  $('canvas').addEventListener('click', e => {
    const tool = S.editing && e.target.closest('.tools button');
    if (tool) {
      buzz(5);
      toolPressed(tool.dataset.tool);
      return;
    }
    const line = !S.editing && e.target.closest('.cm[data-id]');
    if (line) return chatTapped(line, e.target.closest('.cm-put'));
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
  $('undo-btn').addEventListener('click', undo);
  $('redo-btn').addEventListener('click', redo);
  // On the PC's editor: Ctrl+Z steps back, Ctrl+Shift+Z or Ctrl+Y forward.
  // Typing in a field keeps the field's own undo.
  document.addEventListener('keydown', e => {
    if (!S.editing || !(e.ctrlKey || e.metaKey) || e.altKey) return;
    if (e.target.closest('input, textarea, select, [contenteditable="true"]')) return;
    const key = e.key.toLowerCase();
    if (key === 'z' && !e.shiftKey) undo();
    else if ((key === 'z' && e.shiftKey) || key === 'y') redo();
    else return;
    e.preventDefault();
  });
  // Context menus and text picking would fight long presses.
  document.addEventListener('contextmenu', e => e.preventDefault());
  addEventListener('resize', () => { if (S.deck) renderDeck(); });
}
