// Pins: what the streamer must not forget ("No scope, 3:00"), above the
// deck on every tab until its time is up or it is marked done. The feed
// says when each one ends; this counts down in between.

// From here a countdown is about to end, and looks it.
const PIN_SOON_MS = 10000;
const PIN_BUZZ = [120, 70, 120];

// When each pin on screen was put up (`at_ms` by id). Null until the first
// frame: pins already up when the page opens don't flash.
let pinsSeen = null;
// A pin coming or going moves the keys. A tap this soon after was aimed at
// where they were, so it presses nothing.
const PIN_SHIFT_MS = 350;
let keysMovedAt = -PIN_SHIFT_MS;

function keysJustMoved() {
  return performance.now() - keysMovedAt < PIN_SHIFT_MS;
}

function pinMarkup(pin) {
  return '<div class="pin-l"><span class="pin-t" translate="no"></span><span class="pin-f" translate="no"></span></div>'
    + (pin.ends_at_ms ? '<span class="pin-n" aria-hidden="true"></span>' : '')
    + `<button type="button" class="pin-x" aria-label="Done">${svg('check')}</button>`
    + (pin.ends_at_ms ? '<span class="pin-b"><i></i></span>' : '');
}

function renderPins() {
  const pins = S.feed.pins || [];
  const box = $('pins');
  box.hidden = !pins.length;
  const seen = new Map(pins.map(p => [String(p.id), p.at_ms]));
  if (pinsSeen && pinsSeen.size !== seen.size) keysMovedAt = performance.now();
  box.querySelectorAll('.pin').forEach(el => { if (!seen.has(el.dataset.id)) el.remove(); });
  for (const pin of pins) {
    const id = String(pin.id), shape = pin.ends_at_ms ? 'timed' : 'open';
    let el = box.querySelector(`.pin[data-id="${id}"]`);
    if (!el || el.dataset.shape !== shape) {
      const made = document.createElement('div');
      made.className = 'pin';
      made.dataset.id = id;
      made.dataset.shape = shape;
      made.innerHTML = pinMarkup(pin);
      if (el) el.replaceWith(made); else box.appendChild(made);
      el = made;
    }
    setText(el.querySelector('.pin-t'), pin.text);
    setText(el.querySelector('.pin-f'), pin.from);
    if (pinsSeen && pinsSeen.get(id) !== pin.at_ms) announcePin(el);
  }
  pinsSeen = seen;
  tickPins();
}

/** A pin just landed, or was asked for again: hard to miss mid-game. */
function announcePin(el) {
  el.classList.remove('new');
  void el.offsetWidth;
  el.classList.add('new');
  el.scrollIntoView({ block: 'nearest' });
  buzz(PIN_BUZZ);
}

/** The countdowns, between feed frames. */
function tickPins() {
  const now = Date.now() + S.skew;
  for (const pin of S.feed.pins || []) {
    const el = pin.ends_at_ms && $('pins').querySelector(`.pin[data-id="${pin.id}"]`);
    if (!el) continue;
    const left = Math.max(0, pin.ends_at_ms - now);
    setText(el.querySelector('.pin-n'), fmtClock(left));
    el.querySelector('.pin-b i').style.transform = `scaleX(${left / Math.max(1, pin.ends_at_ms - pin.at_ms)})`;
    el.classList.toggle('soon', left <= PIN_SOON_MS);
  }
}

async function pinDone(el) {
  buzz(8);
  el.classList.add('going');
  const r = await call('POST', '/pin-done', { id: Number(el.dataset.id) });
  if (r.ok) return;
  el.classList.remove('going');
  toast(r.error, true);
}

$('pins').addEventListener('click', e => {
  const button = e.target.closest('.pin-x');
  if (button) pinDone(button.closest('.pin'));
});
