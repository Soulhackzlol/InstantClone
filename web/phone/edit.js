// Edit mode: move tiles by dragging, resize from the corner. A tap picks a
// tile and shows its tools (settings, duplicate, remove); a second tap opens
// its settings. Tiles a drop lands on trade places with the one dragged when
// they fit where it was; otherwise they move down. Then everything floats up,
// so the deck never keeps holes, and while a tile moves the others already
// make that room. Dropped on another tab, it moves there. Every edit can be
// undone until Done. Saved on Done (or when the phone leaves).

function setEditing(on) {
  if (on === S.editing) return;
  if (!on && S.dirty) {
    saveDeck();
  }
  S.editing = on;
  S.sel = '';
  closeSheet();
  if (on) startHistory();
  renderDeck();
}

// ---- Undo ----

// Steps kept back, and how long typing in one field stays one step.
const UNDO_MAX = 60;
const MERGE_MS = 1500;

const snapshot = () => JSON.stringify(S.deck);

function startHistory() {
  S.undo = [];
  S.redo = [];
  S.snap = snapshot();
  S.merge = '';
  renderUndo();
}

/** Keep the deck as it was before this edit. `merge` names a field being
 * typed in: letters typed one after another in it make one step. */
function remember(merge = '') {
  const now = snapshot();
  if (now === S.snap) return;
  const typing = merge && merge === S.merge && Date.now() - S.mergeAt < MERGE_MS;
  if (!typing) {
    S.undo.push(S.snap);
    if (S.undo.length > UNDO_MAX) S.undo.shift();
  }
  S.redo = [];
  S.snap = now;
  S.merge = merge;
  S.mergeAt = Date.now();
}

/** Undo (or redo): back to a kept deck, on the tab the step changed. */
function stepHistory(from, to) {
  if (!S.editing || !from.length) return;
  to.push(S.snap);
  const before = S.deck;
  S.deck = JSON.parse(from.pop());
  S.snap = snapshot();
  S.merge = '';
  S.sel = '';
  S.dirty = true;
  closeSheet();
  buzz(6);
  const tab = tabThatChanged(before, S.deck);
  if (tab !== S.tab) {
    S.tab = tab;
    $('canvas').innerHTML = '';
    $('canvas')._ready = false;
  }
  renderDeck();
  renderUndo();
}

const undo = () => stepHistory(S.undo, S.redo);
const redo = () => stepHistory(S.redo, S.undo);

/** The tab a step back changed, to show it; the one showing if none did. */
function tabThatChanged(before, after) {
  const was = new Map(before.tabs.map(tab => [tab.id, JSON.stringify(tab)]));
  const i = after.tabs.findIndex(tab => was.get(tab.id) !== JSON.stringify(tab));
  return i >= 0 ? i : Math.min(S.tab, after.tabs.length - 1);
}

function renderUndo() {
  $('undo-btn').disabled = !S.undo.length;
  $('redo-btn').disabled = !S.redo.length;
}

/**
 * Tiles a dragged one lands on take the spot it left, as a block, when they
 * all fit there: dropping a key on another swaps them. Not when they stick
 * out of the drop, or the spots overlap.
 */
function swapInto(tiles, moved, from) {
  const hit = tiles.filter(t => t !== moved && overlaps(t, moved));
  if (!hit.length || overlaps(from, moved)) return;
  const inside = (t, box) => t.x >= box.x && t.y >= box.y && t.x + t.w <= box.x + box.w && t.y + t.h <= box.y + box.h;
  const dx = from.x - moved.x, dy = from.y - moved.y;
  const fits = hit.every(t => inside(t, moved) && inside({ ...t, x: t.x + dx, y: t.y + dy }, from));
  if (!fits) return;
  for (const t of hit) {
    t.x += dx;
    t.y += dy;
  }
}

/**
 * After a tile moved or grew: a drag first tries a swap (`from` is where it
 * was). Tiles still in the way make room below; then everything floats up.
 */
function settle(tiles, moved, from) {
  if (moved && from) swapInto(tiles, moved, from);
  const others = tiles.filter(t => t !== moved).sort((a, b) => a.y - b.y || a.x - b.x);
  const placed = moved ? [moved] : [];
  for (const t of others) {
    while (placed.some(p => overlaps(p, t))) t.y += 1;
    placed.push(t);
  }
  const order = tiles.slice().sort((a, b) => a.y - b.y || a.x - b.x);
  for (const t of order) {
    while (t.y > 0 && !order.some(o => o !== t && overlaps(o, { ...t, y: t.y - 1 }))) t.y -= 1;
  }
}

/** After every edit: kept for undo, marked to save, drawn. */
function changed(merge) {
  remember(merge);
  S.dirty = true;
  renderDeck();
  renderUndo();
}

function showGhost(spot) {
  const canvas = $('canvas');
  let ghost = canvas.querySelector('.ghost');
  if (!spot) {
    ghost?.remove();
    return;
  }
  if (!ghost) {
    ghost = document.createElement('div');
    ghost.className = 'ghost';
    canvas.appendChild(ghost);
  }
  const p = px(spot);
  Object.assign(ghost.style, { left: `${p.left}px`, top: `${p.top}px`, width: `${p.width}px`, height: `${p.height}px` });
}

/** The cell under a point on the canvas. */
function cellAt(clientX, clientY) {
  const box = $('canvas').getBoundingClientRect();
  return {
    x: Math.floor((clientX - box.left) / (cellW + GAP)),
    y: Math.floor((clientY - box.top) / (cellH + GAP)),
  };
}

function editPointerDown(e, el) {
  if (!el) {
    if (S.sel) {
      S.sel = '';
      renderDeck();
    }
    return;
  }
  const t = findTile(el.dataset.id);
  if (!t) return;
  e.preventDefault();
  const sizing = !!e.target.closest('.rs');
  const start = { x: e.clientX, y: e.clientY };
  const box = el.getBoundingClientRect();
  const grab = { x: e.clientX - box.left, y: e.clientY - box.top };
  let active = false, spot = null, overTab = -1;
  const move = ev => {
    const dx = ev.clientX - start.x, dy = ev.clientY - start.y;
    if (!active) {
      if (Math.hypot(dx, dy) < DRAG_SLOP) return;
      active = true;
      el.classList.add(sizing ? 'sizing' : 'dragging');
      $('canvas').classList.add('moving');
      buzz(5);
    }
    const tab = sizing ? -1 : tabUnder(ev);
    const tabChanged = tab !== overTab;
    if (tabChanged) {
      overTab = tab;
      markDropTab(tab);
    }
    const next = sizing ? resizeSpot(t, el, box, ev) : dragSpot(t, el, grab, ev, tab < 0);
    const moved = !spot || Object.keys(next).some(k => next[k] !== spot[k]);
    spot = next;
    if (!moved && !tabChanged) return;
    buzz(5);
    // Over a tab, the deck stays as it was: the tile leaves it on drop.
    previewDrop(t, tab >= 0 ? null : spot, sizing);
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', up);
    el.classList.remove('dragging', 'sizing');
    $('canvas').classList.remove('moving');
    markDropTab(-1);
    showGhost(null);
    if (!active) {
      // The first tap picks the tile and shows its tools; the next opens its settings.
      if (S.sel === t.id) openTileSheet(t);
      else {
        S.sel = t.id;
        buzz(5);
        renderDeck();
      }
      return;
    }
    if (overTab >= 0) {
      moveToTab(t, overTab);
      return;
    }
    if (spot) {
      const from = sizing ? null : { x: t.x, y: t.y, w: t.w, h: t.h };
      Object.assign(t, spot);
      settle(currentTab().tiles, t, from);
      buzz(8);
    }
    S.sel = t.id;
    changed();
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
}

/**
 * While a tile moves or grows, the others already stand where a drop now
 * would put them, and the ghost shows where the tile itself lands. `spot`
 * null puts everything back as it is.
 */
function previewDrop(t, spot, sizing) {
  const tiles = currentTab().tiles.map(o => ({ ...o }));
  const moved = tiles.find(o => o.id === t.id);
  if (spot) {
    Object.assign(moved, spot);
    settle(tiles, moved, sizing ? null : { x: t.x, y: t.y, w: t.w, h: t.h });
  }
  const canvas = $('canvas');
  for (const o of tiles) {
    const el = o.id !== t.id && canvas.querySelector(`.t[data-id="${o.id}"]`);
    if (el) place(el, o);
  }
  renderSlots(tiles);
  showGhost(spot ? moved : null);
}

/** Dragging: the tile follows the finger. Near the deck's edges it scrolls along. */
function dragSpot(t, el, grab, ev, scroll) {
  const box = $('canvas').getBoundingClientRect();
  const left = ev.clientX - box.left - grab.x, top = ev.clientY - box.top - grab.y;
  el.style.left = `${left}px`;
  el.style.top = `${top}px`;
  const x = Math.max(0, Math.min(COLS - t.w, Math.round(left / (cellW + GAP))));
  const y = Math.max(0, Math.round(top / (cellH + GAP)));
  if (scroll) autoScroll(ev.clientY);
  return { x, y };
}

/** The other tab under the finger, or -1. */
function tabUnder(ev) {
  for (const b of $('tabbar').querySelectorAll('.tb[data-tab]')) {
    const i = Number(b.dataset.tab);
    if (!Number.isInteger(i) || i === S.tab) continue;
    const r = b.getBoundingClientRect();
    if (ev.clientX >= r.left && ev.clientX <= r.right && ev.clientY >= r.top && ev.clientY <= r.bottom) return i;
  }
  return -1;
}

function markDropTab(i) {
  $('tabbar').querySelectorAll('.tb[data-tab]').forEach(b => b.classList.toggle('drop', Number(b.dataset.tab) === i));
}

/** A tile dropped on another tab goes there, to the first spot it fits. */
function moveToTab(t, i) {
  const from = currentTab(), to = S.deck.tabs[i];
  if (to.tiles.length >= MAX_TILES) {
    toast('That tab is full.', true);
    renderDeck();
    return;
  }
  from.tiles = from.tiles.filter(o => o !== t);
  settle(from.tiles, null);
  Object.assign(t, freeSpot(to.tiles, t.w, t.h));
  to.tiles.push(t);
  S.sel = '';
  buzz(8);
  changed();
  toast(`Moved to ${shownName(to.name)}.`);
}

/** Resizing: the corner follows the finger in whole cells. */
function resizeSpot(t, el, box, ev) {
  const [minW, minH] = MIN[t.type] || [1, 1];
  const width = ev.clientX - box.left, height = ev.clientY - box.top;
  el.style.width = `${Math.max(cellW * 0.6, width)}px`;
  el.style.height = `${Math.max(cellH * 0.6, height)}px`;
  const w = Math.max(minW, Math.min(COLS - t.x, Math.round((width + GAP) / (cellW + GAP))));
  const h = Math.max(minH, Math.min(MAX_H, Math.round((height + GAP) / (cellH + GAP))));
  autoScroll(ev.clientY);
  return { w, h };
}

/** Near the top or bottom while dragging, the deck scrolls along. */
function autoScroll(clientY) {
  const deck = $('deck');
  const box = deck.getBoundingClientRect();
  if (clientY < box.top + 40) deck.scrollTop -= 8;
  else if (clientY > box.bottom - 160) deck.scrollTop += 8;
}

/** Put a new tile on the current tab, where it fits, and pick it. */
function addTile(spec) {
  const tab = currentTab();
  if (!tab) return null;
  if (tab.tiles.length >= MAX_TILES) {
    toast('This tab is full. Add another tab.', true);
    return null;
  }
  const [minW, minH] = MIN[spec.type] || [1, 1];
  const w = Math.max(minW, spec.w || 1), h = Math.max(minH, spec.h || 1);
  const at = freeSpot(tab.tiles, w, h);
  const tile = {
    id: newId('t'), type: spec.type, x: at.x, y: at.y, w, h,
    label: spec.label || KIND[spec.type] || 'Key', icon: spec.icon || 'bolt', color: spec.color || 'cyan',
    fx: 'glow', viz: 'ring', hold: !!spec.hold, ig: spec.ig || '', act: spec.act || '', src: spec.src || '',
  };
  tab.tiles.push(tile);
  S.sel = tile.id;
  buzz(8);
  changed();
  // Scroll the new tile into view once it is drawn.
  requestAnimationFrame(() => $('canvas').querySelector(`.t[data-id="${tile.id}"]`)?.scrollIntoView({ block: 'nearest', behavior: 'smooth' }));
  return tile;
}

/** A copy of a tile, next to it when it fits there, else in the first free spot. */
function duplicateTile(id) {
  const tab = currentTab();
  const source = tab.tiles.find(t => t.id === id);
  if (!source) return;
  if (tab.tiles.length >= MAX_TILES) {
    toast('This tab is full. Add another tab.', true);
    return;
  }
  const copy = { ...JSON.parse(JSON.stringify(source)), id: newId('t') };
  const beside = { ...copy, x: source.x + source.w };
  const fits = beside.x + beside.w <= COLS && !tab.tiles.some(o => overlaps(o, beside));
  Object.assign(copy, fits ? { x: beside.x } : freeSpot(tab.tiles, copy.w, copy.h));
  tab.tiles.push(copy);
  S.sel = copy.id;
  buzz(8);
  changed();
}

function removeTile(id) {
  const tab = currentTab();
  tab.tiles = tab.tiles.filter(t => t.id !== id);
  S.sel = '';
  settle(tab.tiles, null);
  changed();
}

function addTab() {
  if (!S.deck || S.deck.tabs.length >= MAX_TABS) return;
  const used = new Set(S.deck.tabs.map(t => t.icon));
  S.deck.tabs.push({ id: newId('tab'), name: `Tab ${S.deck.tabs.length + 1}`, icon: TAB_ICONS.find(i => !used.has(i)) || 'bolt', tiles: [] });
  changed();
  switchTab(S.deck.tabs.length - 1);
  setTimeout(() => openTabSheet(S.tab), 200);
}

let saving = null;

/** Save the edited deck, one send at a time: two at once would look like
 * another screen's edit to each other. */
function saveDeck() {
  saving = saving || sendDeck().finally(() => { saving = null; });
  return saving;
}

/** Send the edited deck, again if it was edited meanwhile. Another screen
 * saving first wins: this one reloads. */
async function sendDeck() {
  while (S.deck && S.dirty) {
    const sent = snapshot();
    const r = await call('POST', '/deck', { deck: S.deck, rev: S.rev });
    if (!r.ok) {
      toast(r.error, true);
      if (r.status === 409) await takeOtherDeck();
      return;
    }
    S.rev = r.data.rev;
    if (snapshot() !== sent) continue;
    S.dirty = false;
    // Saved mid-edit (the phone left, or opened its photo picker): keep the
    // tiles as they are, since an open settings sheet still edits them.
    if (S.editing) return;
    S.deck = r.data.deck;
    renderDeck();
  }
}

/** Another screen saved first: show its deck, and edit on from there. */
async function takeOtherDeck() {
  S.dirty = false;
  closeSheet();
  await loadDeck(true);
  if (S.editing) startHistory();
}

/** Save edits not saved yet. The PC's editor calls this before it closes. */
function saveIfEdited() {
  return S.dirty ? saveDeck() : Promise.resolve();
}

// Leaving the page (switching apps, locking) keeps what was edited.
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden' && S.dirty) saveDeck();
});
