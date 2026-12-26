// Start: get in, load the deck, and keep it live from the feed.

const TICK_MS = 1000;

/** The one-time code the PC's QR put after #k=, taken off the address at once. */
function readCode() {
  const match = /[#&]k=([0-9a-f]{24})/i.exec(location.hash);
  if (location.hash) history.replaceState(null, '', location.pathname);
  return match ? match[1].toLowerCase() : '';
}

/** Open the deck with this phone's pass; without one, the gate. `got` is
 * a /deck answer already in hand. */
async function openDeck(got) {
  const r = got || await call('GET', '/deck');
  if (r.status === 401) return gateScan();
  if (!r.ok) return gateMessage("Can't reach InstantClone", r.error);
  takeInfo(r.data);
  // Edits this phone couldn't save yet stay, and go out now. If another
  // screen saved meanwhile, that is where it finds out.
  if (S.deck && S.dirty) {
    showDeck();
    if (!S.editing) saveDeck();
    return;
  }
  if (!r.data.deck) return showTemplates();
  S.deck = r.data.deck;
  S.rev = r.data.rev;
  showDeck();
}

function takeInfo(data) {
  S.info = data;
  S.skew = (data.now_ms || Date.now()) - Date.now();
}

function showDeck() {
  hideScreen();
  S.tab = Math.min(S.tab, S.deck.tabs.length - 1);
  renderDeck();
  renderLive();
  openFeed();
}

/** The deck changed somewhere else (another phone, the PC): take it.
 * Editing that began meanwhile is kept, unless `overEdits`. */
async function loadDeck(overEdits = false) {
  const r = await call('GET', '/deck');
  if (!overEdits && (S.editing || S.dirty)) return;
  if (r.status === 401) return gateScan();
  if (!r.ok) return toast(r.error, true);
  takeInfo(r.data);
  if (!r.data.deck) return showTemplates();
  S.deck = r.data.deck;
  S.rev = r.data.rev;
  S.dirty = false;
  S.tab = Math.min(S.tab, S.deck.tabs.length - 1);
  renderDeck();
  renderLive();
}

/** New integrations, scenes or counters, keeping the deck being edited. */
async function refreshInfo() {
  const r = await call('GET', '/deck');
  if (r.ok) takeInfo(r.data);
}

// ---- The feed ----

// The PC says something every 10 s, news or not. One that went to sleep or
// lost its network doesn't say it left.
const SILENT_MS = 25000;
let feed = null, heardAt = 0;

function setConn(ok) {
  $('conn').classList.toggle('lost', !ok);
  setText($('conn').querySelector('span'), ok ? 'Connected' : 'Reconnecting');
}

function openFeed() {
  if (feed) return;
  feed = new EventSource(BASE + '/events');
  heardAt = Date.now();
  feed.onopen = () => {
    heardAt = Date.now();
    setConn(true);
    chatFeedOpened();
    // Done was pressed while InstantClone couldn't be reached.
    if (S.dirty && !S.editing) saveDeck();
  };
  // Only new chat lines, each once: a frame for anything else never
  // carries them again.
  feed.addEventListener('chat', e => {
    heardAt = Date.now();
    let lines;
    try { lines = JSON.parse(e.data); } catch (err) { return; }
    takeChat(lines);
    if (S.feed && S.deck) renderLive();
  });
  feed.addEventListener('chat-removed', e => {
    heardAt = Date.now();
    let ids;
    try { ids = JSON.parse(e.data); } catch (err) { return; }
    dropChat(ids);
    if (S.feed && S.deck) renderLive();
  });
  feed.onmessage = e => {
    heardAt = Date.now();
    let frame;
    try { frame = JSON.parse(e.data); } catch (err) { return; }
    S.feed = frame;
    watchHold(frame);
    setConn(true);
    // Saved somewhere else: reload, unless this phone is mid-edit.
    if (frame.rev !== undefined && frame.rev !== S.rev && !S.editing && !S.dirty) {
      loadDeck();
      return;
    }
    renderLive();
  };
  feed.addEventListener('out', () => {
    closeFeed();
    gateMessage('This phone is out', 'The deck ended on your PC, or this phone was signed out. Scan the code again to get back in.');
  });
  // The browser reconnects by itself; a pass that ended answers 401 and the
  // feed closes, so the deck asks again.
  feed.onerror = () => {
    setConn(false);
    if (feed.readyState === EventSource.CLOSED) {
      closeFeed();
      setTimeout(() => openDeck(), TICK_MS * 2);
    }
  };
}

function closeFeed() {
  feed?.close();
  feed = null;
}

/** Timers count down between feed frames; a feed gone silent is opened again. */
function tick() {
  if (feed && Date.now() - heardAt > SILENT_MS) {
    setConn(false);
    closeFeed();
    openFeed();
  }
  if (!S.deck || $('app').hidden) return;
  if ((currentTab()?.tiles || []).some(t => t.type === 'timer')) renderLive();
  else tickPins();
}

wireDeck();
setInterval(tick, TICK_MS);
(async () => {
  const code = readCode();
  // A phone that is already in opens straight away, keeping the code unused.
  const r = code ? await call('GET', '/deck') : null;
  if (r && r.status === 401) return joinWith(code, '', false);
  openDeck(r);
})();
