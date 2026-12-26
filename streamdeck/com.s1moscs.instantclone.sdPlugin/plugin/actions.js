// The four keys: what each one shows for the current state, and what a
// press does. A press is decided from the same view the face was drawn
// from, so the key always does what its bottom line says.
//
// view = { status, state, words, fillMs, cutRemainingMs, cutTotalMs, pulse }
//   status          'online' | 'connecting' | 'closed' | 'auth'
//   state           the latest GET /events snapshot (or null)
//   fillMs          buffer fill, advanced locally between snapshots
//   cutRemainingMs  scheduled-cut countdown, advanced locally too
//   cutTotalMs      that countdown's starting value, for its meter
//   pulse           0..1 breath for a key waiting on you; absent on decks
//                   that can't take a steady redraw (see MOTION)
//   state.deck_keys what each Integration key shows, by integration id
//                   (src/integrations/deck.rs): lit, color, label, outcome
//   runnable        what Integration keys can run, by id: { name, enabled },
//                   or null before it loaded
//
// A face says what the key means, not how it looks: which state colour it
// carries (live, filling, cut, accent) and where. The theme draws it (see
// the field list in themes.js). Every face has an `id`; a key changes
// state the theme's way when the id changes.
'use strict';

const { formatSeconds, isSameDelay } = require('./faces');

const ACTION = {
  delay: 'com.s1moscs.instantclone.delay',
  cut: 'com.s1moscs.instantclone.cut',
  cutAfter: 'com.s1moscs.instantclone.cutafter',
  integration: 'com.s1moscs.instantclone.integration',
};

// The phone deck's named key colours (web/phone/icons.js), so a key lit
// green on the phone is the same green here.
const DECK_COLORS = {
  cyan: '#48d7fe', violet: '#b394ff', amber: '#ffa326', green: '#61d46a', pink: '#fe7fc0', red: '#ff605d',
};
// How a run started from a key went, in the words a key has room for.
const OUTCOME_WORDS = { ok: 'done', failed: 'didntWork', busy: 'busy', cooldown: 'tooSoon', off: 'offOnPc' };

const DEFAULT_SECONDS = 30;
const MAX_SECONDS = 3600;

/** The delay a Delay key is set to, in seconds (0 = a "back to live" key). */
function keySeconds(settings) {
  const seconds = Number(settings && settings.seconds);
  if (!Number.isFinite(seconds)) return DEFAULT_SECONDS;
  return Math.max(0, Math.min(MAX_SECONDS, Math.round(seconds)));
}

/** Whether going back to live needs a second press (off unless turned on). */
function needsConfirm(settings) {
  return Boolean(settings && settings.confirmLive === true);
}

function isReady(view) {
  return Boolean(view.state) && view.status === 'online' && Boolean(view.state.ingest_alive);
}

/**
 * Faces every key shares while it can't act: app closed, password needed,
 * still connecting, OBS not streaming. Returns null when the key can act.
 */
function blockedFace(view, value) {
  const w = view.words;
  const offline = connectionFace(view);
  if (offline) return offline;
  const { hold } = view.state;
  if (hold) {
    return { id: 'holding', label: w.holding, accent: 'filling', value: formatSeconds(hold.remaining_ms / 1000), caption: { freeze: w.obsFroze, stopped: w.obsStopped }[hold.reason] || w.obsGone };
  }
  if (!view.state.ingest_alive) {
    return { id: 'offair', label: w.offAir, dot: 'muted', value, valueMuted: true, caption: w.obsNotLive };
  }
  return null;
}

/** Faces while InstantClone can't be reached; null once it can. */
function connectionFace(view) {
  const w = view.words;
  if (view.status === 'closed') return { id: 'closed', label: w.closed, value: 'IC', valueMuted: true, caption: w.openApp };
  if (view.status === 'auth') return { id: 'auth', label: w.password, value: 'IC', valueMuted: true, caption: w.pasteLink };
  if (!view.state) return { id: 'connecting', value: '…', valueMuted: true };
  return null;
}

/**
 * The delay that really runs for an armed delay: what the buffer holds
 * when it can't hold all of it (the app's `capacity_short`), else itself.
 */
function delayRunsMs(state, armedMs) {
  const short = state.capacity_short;
  if (!short || !short.holds_ms || !isSameDelay(state.armed_delay_ms, armedMs)) return armedMs;
  return Math.min(armedMs, short.holds_ms);
}

function delayFace(settings, view) {
  const seconds = keySeconds(settings);
  const ms = seconds * 1000;
  const w = view.words;
  const blocked = blockedFace(view, seconds === 0 ? w.live : formatSeconds(seconds));
  if (blocked) return blocked;
  const { phase, armed_delay_ms: armed, target_delay_ms: target } = view.state;
  const runs = delayRunsMs(view.state, ms);
  const isShort = runs < ms;
  const activeLabel = `${w.delay} ${formatSeconds(delayRunsMs(view.state, target) / 1000)}`;

  if (seconds === 0) {
    if (phase === 'idle') return { id: 'live-on', solid: 'live', value: w.live, caption: w.onLive };
    // Delayed: it shows the delay that runs and offers the way back. Never
    // green here: a green LIVE at a glance would say you are live.
    if (phase === 'active') {
      return { id: 'live-off', label: activeLabel, accent: 'accent', value: w.live, caption: w.goLive, captionStrong: true };
    }
    return { id: 'live-filling', label: w.filling, accent: 'filling', value: w.live, caption: w.disarm };
  }
  if (phase === 'active' && isSameDelay(target, ms)) {
    return { id: 'on', solid: 'accent', label: isShort ? w.onlyFits : w.delay, value: formatSeconds(runs / 1000),
      caption: w.goLive };
  }
  if (phase === 'preparing' && isSameDelay(armed, ms)) {
    // The meter is full at what fits, so a short buffer never looks stuck.
    return { id: 'filling', label: w.filling, accent: 'filling', progress: view.fillMs / Math.max(runs, 1),
      progressTone: 'filling', value: formatSeconds(Math.floor(view.fillMs / 1000)), caption: w.disarm };
  }
  if (phase === 'ready' && isSameDelay(armed, ms)) {
    // Full: it breathes where the deck allows; elsewhere it stays still,
    // since Ready can wait for minutes.
    return { id: isShort ? 'ready-short' : 'ready', label: isShort ? w.onlyFits : w.ready,
      accent: isShort ? 'filling' : 'accent', progress: 1, progressTone: isShort ? 'filling' : 'accent', glow: glowOf(view),
      value: formatSeconds(runs / 1000), caption: w.activate };
  }
  // Keys not in use stay quiet: the lit key carries the state, these say
  // what they are and what a press does.
  if (phase === 'idle') return { id: 'idle', label: w.delay, value: formatSeconds(seconds), caption: w.turnOn };
  return { id: 'other', label: w.delay, value: formatSeconds(seconds), caption: w.switchTo };
}

function glowOf(view) {
  return view.pulse === undefined ? undefined : 0.45 + 0.55 * view.pulse;
}

/** What pressing a Delay key does right now: `{ path, form, hold }` or `{ refuse }`. */
function delayPress(settings, view) {
  if (!isReady(view)) return { refuse: true };
  const seconds = keySeconds(settings);
  const ms = seconds * 1000;
  const { phase, armed_delay_ms: armed, target_delay_ms: target } = view.state;

  if (seconds === 0) {
    if (phase === 'active') return { path: '/stop' };
    if (phase === 'idle') return { refuse: true };
    return { path: '/disarm' };
  }
  if (phase === 'active' && isSameDelay(target, ms)) return { path: '/stop' };
  if (phase === 'preparing' && isSameDelay(armed, ms)) return { path: '/disarm' };
  // Ready: a tap switches the delay on, a hold drops the buffer instead.
  if (phase === 'ready' && isSameDelay(armed, ms)) return { path: '/activate', hold: { path: '/disarm' } };
  return { path: '/delay', form: { ms: String(ms) } };
}

/** OBS left and the rest of the delay is still airing: a cut ends it. */
function isEnding(view) {
  return view.status === 'online' && Boolean(view.state) && view.state.tail_ms > 0;
}

function cutFace(_settings, view) {
  const w = view.words;
  if (isEnding(view)) return { id: 'cut-ending', solid: 'cut', label: w.ending, glyph: 'cutNow', caption: w.endNow };
  const blocked = blockedFace(view, w.live);
  if (blocked) return { ...blocked, value: undefined, glyph: 'cutNow' };
  const { phase } = view.state;
  if (phase === 'active') return { id: 'cut-on', solid: 'cut', label: w.cutNow, glyph: 'cutNow', caption: w.goLive };
  if (phase === 'idle') return { id: 'cut-idle', label: w.cutNow, glyph: 'cutNow', valueMuted: true, caption: w.alreadyLive };
  return { id: 'cut-filling', label: w.cutNow, accent: 'filling', glyph: 'cutNow', caption: w.disarm };
}

function cutPress(_settings, view) {
  if (isEnding(view)) return { path: '/stop' };
  if (!isReady(view)) return { refuse: true };
  if (view.state.phase === 'active') return { path: '/stop' };
  if (view.state.phase === 'idle') return { refuse: true };
  return { path: '/disarm' };
}

function cutAfterFace(_settings, view) {
  const w = view.words;
  const blocked = blockedFace(view, w.live);
  if (blocked) return { ...blocked, value: undefined, glyph: 'cutAfter' };
  const { phase, safe_cut_pending: pending } = view.state;
  if (pending) {
    return { id: 'after-pending', label: w.cutIn, accent: 'cut', progress: view.cutRemainingMs / Math.max(view.cutTotalMs, 1),
      progressTone: 'cut', value: formatSeconds(Math.ceil(view.cutRemainingMs / 1000)), caption: w.cancel };
  }
  if (phase === 'active') {
    return { id: 'after-on', outline: 'cut', label: w.cutAfter, accent: 'cut', glyph: 'cutAfter', valueTone: 'cut',
      caption: w.itAirs, captionStrong: true };
  }
  return { id: 'after-idle', label: w.cutAfter, glyph: 'cutAfter', valueMuted: true, caption: w.noDelay };
}

function cutAfterPress(_settings, view) {
  if (!isReady(view)) return { refuse: true };
  if (view.state.safe_cut_pending) return { path: '/cut-after/cancel' };
  if (view.state.phase === 'active') return { path: '/cut-after' };
  return { refuse: true };
}

/** A deck colour name or #rrggbb as #rrggbb; blank for the theme's own. */
function deckColor(name) {
  if (DECK_COLORS[name]) return DECK_COLORS[name];
  return /^#[0-9a-f]{6}$/i.test(name || '') ? name.toLowerCase() : '';
}

/** What InstantClone says an Integration key shows (see deck_keys above). */
function integrationLook(settings, view) {
  const looks = (view.state && view.state.deck_keys) || {};
  return (settings && settings.id && looks[settings.id]) || {};
}

/**
 * An Integration key: the integration's name and a bolt. Its Deck key
 * steps light it (in their colour), put a word under it or flash it; a
 * toggle says on while lit. Integrations run whether OBS is live or not.
 */
function integrationFace(settings, view) {
  const w = view.words;
  const offline = connectionFace(view);
  if (offline) return { ...offline, value: undefined, glyph: 'bolt' };
  if (!settings.id) return { id: 'ig-unset', label: w.integration, glyph: 'bolt', valueMuted: true, caption: w.pickOne };
  // Deleted, or no longer started by A button: nothing to run.
  const known = view.runnable ? view.runnable[settings.id] : undefined;
  const name = (known && known.name) || settings.name || w.integration;
  if (view.runnable && !known) {
    return { id: 'ig-gone', label: name, labelAsTyped: true, glyph: 'bolt', valueMuted: true, caption: w.pickAgain };
  }
  if (known && !known.enabled) {
    return { id: 'ig-off', label: name, labelAsTyped: true, glyph: 'bolt', valueMuted: true, caption: w.offOnPc };
  }
  const look = integrationLook(settings, view);
  const outcome = OUTCOME_WORDS[look.outcome];
  const isFailure = Boolean(outcome) && look.outcome !== 'ok';
  const toggleWord = settings.toggle && look.lit ? w.isOn : '';
  // What went wrong comes before the key's own word: it is only up for a moment.
  const caption = (isFailure && w[outcome]) || look.label || (outcome ? w[outcome] : toggleWord);
  const face = { label: name, labelAsTyped: name !== w.integration, glyph: 'bolt', caption,
    keyColor: deckColor(look.color) };
  // On a lit key the warning stays in the key's own ink: red on a colour is hard to read.
  if (isFailure) Object.assign(face, { urgent: true, captionTone: look.lit ? undefined : 'cut' });
  if (look.lit) return { ...face, id: 'ig-lit', solid: face.keyColor ? 'key' : 'accent' };
  return { ...face, id: 'ig-idle', captionStrong: Boolean(look.label) && !isFailure };
}

/** Run the key's integration; a toggle key flips it on InstantClone's side. */
function integrationPress(settings, view) {
  if (view.status !== 'online' || !settings.id) return { refuse: true };
  const form = { id: settings.id, label: settings.name || '', toggle: settings.toggle ? 'yes' : '' };
  return { path: '/dock/deck/press', form };
}

const BEHAVIOUR = {
  [ACTION.delay]: { face: delayFace, press: delayPress },
  [ACTION.cut]: { face: cutFace, press: cutPress },
  [ACTION.cutAfter]: { face: cutAfterFace, press: cutAfterPress },
  [ACTION.integration]: { face: integrationFace, press: integrationPress },
};

/** True when faces for this view move on their own (need frames). */
function isAnimating(view) {
  if (!isReady(view)) return false;
  const state = view.state;
  const isBreathing = state.phase === 'ready' && view.pulse !== undefined;
  return state.phase === 'preparing' || isBreathing || Boolean(state.safe_cut_pending);
}

module.exports = { ACTION, BEHAVIOUR, keySeconds, needsConfirm, isAnimating, integrationLook, deckColor };
