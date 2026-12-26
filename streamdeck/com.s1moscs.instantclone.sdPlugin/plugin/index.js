// InstantClone for Stream Deck and Stream Dock (Ajazz, Mirabox).
//
// One shared live feed from InstantClone drives every key. A key redraws
// only when its picture changes, and the frame timer runs only while
// something moves: fast for a state change or a press, slower for a
// filling meter or a countdown, not at all on an idle deck. How fast
// depends on the deck (see MOTION); how it looks, on the theme (themes.js).
'use strict';

const { readLaunchArgs, connectHost } = require('./host');
const { createInstantClone } = require('./instantclone');
const { wordsFor, failureText } = require('./faces');
const { themeFor, paletteFor, styleFor, blendDefaults, drawKey, themeColors, hexToRgb } = require('./themes');
const { ACTION, BEHAVIOUR, needsConfirm, isAnimating, integrationLook, deckColor } = require('./actions');
const { blendFaces, mixColor } = require('./motion');

// Every frame is an image the deck re-encodes and sends over USB.
// Elgato decks take a smooth 25 fps. Ajazz and other Stream Dock decks
// stop reading presses on a page that redraws ~12 times a second, so
// there only short glides run fast and anything that keeps moving steps.
//   fastMs    a glide or a press flash
//   steadyMs  fills, countdowns and the confirm drain
//   holdMs    the ring filling under a held key (light keeps it sparse,
//             so the deck still reads the release)
//   pulse     whether a key waiting on you (Ready) breathes
const MOTION = {
  smooth: { fastMs: 40, steadyMs: 80, holdMs: 40, pulse: true },
  light: { fastMs: 80, steadyMs: 250, holdMs: 150, pulse: false },
};
const PULSE_PERIOD_MS = 1600;
// Going back to live asks for a second press within this window. A press
// pair works on every deck; a hold doesn't, since some decks (Ajazz
// AKP153) report the press and the release together.
const CONFIRM_MS = 2000;
// Holding a key that offers a second action (Ready: disarm) for this long
// fires it; letting go sooner is a plain tap.
const HOLD_MS = 600;
const PRESS_FLASH_MS = 160;
const BUSY_MAX_MS = 1500;
const FLASH_MS = 1800;
// A Deck key step's flash: the key lights this long, once per flash.
const BLINK_MS = 700;

const launch = readLaunchArgs(process.argv);
const words = wordsFor(launch.info.application && launch.info.application.language);
const autoMotion = pickMotion(launch.info.application);
let motionChoice = 'auto';
// The look every key shares, from the global settings: a theme, and its
// state colours with the streamer's picks for that theme.
let theme = themeFor('studio');
let palette = paletteFor(theme, {});

/** Elgato's Stream Deck app is version 6 or later; Stream Dock is 3.x. */
function pickMotion(application) {
  const major = parseInt(String((application && application.version) || ''), 10);
  return major >= 6 ? 'smooth' : 'light';
}

function currentMotion() {
  return MOTION[motionChoice] || MOTION[autoMotion];
}

/**
 * context -> { action, settings, image, faceId, lastFace, transition, pressedAt,
 *              isDown, hold, busyUntil, flashUntil, confirmUntil, isInspectorOpen,
 *              seenFlashes, blinkUntil, blinkColor }
 * hold = { start, tap, held }: a press waiting to become a tap or a hold.
 */
const keys = new Map();
let latestState = null;
let stateReceivedAt = 0;
let cutTotalMs = 0;
let feedStatus = 'connecting';
// What Integration keys can run, by id ({ id, name, enabled }); null until
// fetched. Fetched when the feed connects, a key appears or a press is
// refused, so a renamed or deleted integration shows without its settings.
let runnable = null;
let frameTimer = null;
let framePeriod = 0;

const host = connectHost(launch, handleHostMessage);
const instantClone = createInstantClone({
  onState(state) {
    // The countdown's border runs from its first value, the real wait
    // (the delay plus up to one keyframe), not from the nominal delay.
    if (!state.safe_cut_pending) cutTotalMs = 0;
    else if (!cutTotalMs) cutTotalMs = state.safe_cut_remaining_ms || 0;
    latestState = state;
    stateReceivedAt = Date.now();
    for (const key of keys.values()) {
      key.busyUntil = 0;
      noteFlashes(key, stateReceivedAt);
    }
    renderAll();
  },
  onStatus(status) {
    feedStatus = status;
    if (status !== 'online') latestState = null;
    if (status === 'online') refreshRunnable();
    renderAll();
    tellInspectors();
  },
});
host.send({ event: 'getGlobalSettings', context: launch.pluginUUID });

/** The state as of now: fills and countdowns move on between snapshots. */
function currentView(now) {
  const view = { status: feedStatus, state: latestState, words, fillMs: 0, cutRemainingMs: 0, cutTotalMs, runnable };
  if (currentMotion().pulse) view.pulse = (Math.sin((2 * Math.PI * now) / PULSE_PERIOD_MS) + 1) / 2;
  if (!latestState) return view;
  const elapsed = now - stateReceivedAt;
  const armed = latestState.armed_delay_ms || 0;
  view.fillMs = latestState.phase === 'preparing'
    ? Math.min(armed, (latestState.buffer_fill_ms || 0) + elapsed)
    : latestState.buffer_fill_ms || 0;
  view.cutRemainingMs = Math.max(0, (latestState.safe_cut_remaining_ms || 0) - elapsed);
  return view;
}

/**
 * An Integration key blinks once for every flash its Deck key steps sent
 * since the last state. The first state only sets the count: a flash from
 * before the deck showed the key is not news.
 */
function noteFlashes(key, now) {
  if (key.action !== ACTION.integration || !latestState) return;
  const look = integrationLook(key.settings, { state: latestState });
  const flashes = look.flashes || 0;
  if (key.seenFlashes !== undefined && flashes > key.seenFlashes) {
    key.blinkUntil = now + BLINK_MS;
    key.blinkColor = deckColor(look.flash_color);
  }
  key.seenFlashes = flashes;
}

/** A hold, a pending confirm, a flash and errors over what a key says. */
function decorate(key, face, now) {
  const decorated = { ...face };
  if (key.blinkUntil > now) {
    // In the flash's colour when it has one. Without, or on a key already lit
    // in it, a dark key lights up and a lit one goes dark, or the flash would
    // not show.
    const isLitInIt = face.solid === 'key' && key.blinkColor === face.keyColor;
    const solid = key.blinkColor && !isLitInIt ? 'key' : face.solid ? undefined : 'accent';
    Object.assign(decorated, { id: `${face.id}-blink`, solid, keyColor: key.blinkColor || face.keyColor });
  }
  if (key.hold) {
    Object.assign(decorated, { progress: Math.min(1, (now - key.hold.start) / HOLD_MS), progressTone: 'ink',
      glow: undefined, caption: words.disarm, urgent: true });
  }
  if (key.confirmUntil > now) {
    Object.assign(decorated, { progress: (key.confirmUntil - now) / CONFIRM_MS, progressTone: 'ink',
      glow: undefined, caption: words.pressAgain, urgent: true });
  }
  if (key.flashUntil > now) {
    Object.assign(decorated, { caption: key.flashText, captionTone: 'cut', urgent: true });
  }
  return decorated;
}

/**
 * The face to draw while a key changes state, the theme's way: a glide
 * blends over smoothly, steps blend over in a few hard frames, a cut just
 * shows the new face.
 */
function changingFace(key, styled, now) {
  if (!key.transition) return styled;
  const change = theme.change;
  const progress = (now - key.transition.start) / (change.ms || 1);
  if (progress >= 1) {
    key.transition = null;
    return styled;
  }
  const shown = change.kind === 'steps' ? Math.ceil(progress * change.steps) / (change.steps + 1) : progress;
  return blendFaces(key.transition.from, styled, shown, blendDefaults(theme.base));
}

/** Work out, draw and send one key. Returns how fast it needs frames. */
function renderKey(context, key, view, now) {
  const behaviour = BEHAVIOUR[key.action];
  if (!behaviour) return 0;
  if (key.hold && now - key.hold.start >= HOLD_MS) {
    const held = key.hold.held;
    key.hold = null;
    firePress(context, key, held);
  }
  const target = decorate(key, behaviour.face(key.settings, view), now);
  // An Integration key's own colour is one more role, for this key only.
  const keyColor = hexToRgb(target.keyColor);
  const styled = styleFor(theme, target, keyColor ? { ...palette, key: keyColor } : palette);
  if (now - (key.pressedAt || 0) < PRESS_FLASH_MS) {
    Object.assign(styled, { fill: mixColor(styled.fill, theme.base.text, 0.16), pressed: true });
  }
  if (key.faceId !== undefined && target.id !== key.faceId && theme.change.kind !== 'cut') {
    key.transition = { from: key.lastFace, start: now };
  }
  key.faceId = target.id;
  const face = changingFace(key, styled, now);
  key.lastFace = { ...face, outgoing: undefined, mix: undefined, pressed: undefined };

  const image = `data:image/svg+xml;charset=utf8,${drawKey(theme, face, now)}`;
  if (image !== key.image) {
    key.image = image;
    host.send({ event: 'setImage', context, payload: { image, target: 0 } });
  }
  const motion = currentMotion();
  if (key.hold) return motion.holdMs;
  if (key.transition || now - (key.pressedAt || 0) < PRESS_FLASH_MS) return motion.fastMs;
  if (key.confirmUntil > now || key.flashUntil > now || key.busyUntil > now || key.blinkUntil > now) {
    return motion.steadyMs;
  }
  return 0;
}

function renderAll() {
  const now = Date.now();
  const view = currentView(now);
  let period = isAnimating(view) ? currentMotion().steadyMs : 0;
  for (const [context, key] of keys) {
    const need = renderKey(context, key, view, now);
    if (need && (!period || need < period)) period = need;
  }
  setFramePeriod(period);
}

function setFramePeriod(period) {
  if (period === framePeriod) return;
  clearInterval(frameTimer);
  frameTimer = period ? setInterval(renderAll, period) : null;
  framePeriod = period;
}

/**
 * One press of a key, whichever event reported it. `canHold` is false when
 * the deck reported only the release: there is no hold to wait for then.
 */
function pressKey(context, canHold) {
  const key = keys.get(context);
  const now = Date.now();
  if (!key || key.busyUntil > now) return;
  const decision = BEHAVIOUR[key.action].press(key.settings, currentView(now));
  if (decision.refuse) {
    key.confirmUntil = 0;
    host.send({ event: 'showAlert', context });
    renderAll();
    return;
  }
  key.pressedAt = now;
  if (canHold && decision.hold) {
    key.hold = { start: now, tap: decision, held: decision.hold };
    renderAll();
    return;
  }
  const wantsConfirm = decision.path === '/stop' && needsConfirm(key.settings);
  if (wantsConfirm && !(key.confirmUntil > now)) {
    key.confirmUntil = now + CONFIRM_MS;
  } else {
    firePress(context, key, decision);
  }
  renderAll();
}

function keyDown(context) {
  const key = keys.get(context);
  if (key) key.isDown = true;
  pressKey(context, true);
}

/** Ends a tap; decks that only report the release still get their press. */
function keyUp(context) {
  const key = keys.get(context);
  if (!key) return;
  const wasDown = key.isDown;
  key.isDown = false;
  if (key.hold) {
    const tap = key.hold.tap;
    key.hold = null;
    firePress(context, key, tap);
    renderAll();
    return;
  }
  if (!wasDown) pressKey(context, false);
}

async function firePress(context, key, decision) {
  key.confirmUntil = 0;
  key.busyUntil = Date.now() + BUSY_MAX_MS;
  const result = await instantClone.post(decision.path, decision.form);
  // A key that said "off on PC" may have been switched on since: check again.
  if (key.action === ACTION.integration) refreshRunnable();
  if (result.ok) return;
  key.busyUntil = 0;
  key.flashText = failureText(result, words);
  key.flashUntil = Date.now() + FLASH_MS;
  host.send({ event: 'showAlert', context });
  console.error(`press ${decision.path} failed: ${result.status} ${result.error}`);
  renderAll();
}

/** Fetch what Integration keys can run, when any is on the deck. */
async function refreshRunnable() {
  if (![...keys.values()].some((key) => key.action === ACTION.integration)) return;
  const result = await instantClone.get('/dock/deck');
  if (!result.ok || !result.data) return;
  runnable = Object.fromEntries((result.data.integrations || []).map((each) => [each.id, each]));
  renderAll();
}

/**
 * The integrations an Integration key can run, for its settings panel:
 * `{ integrations: [{ id, name, enabled }] }`, or `{ integrationsError }`.
 */
async function sendIntegrations(context, key) {
  const result = await instantClone.get('/dock/deck');
  if (result.ok && result.data) {
    runnable = Object.fromEntries((result.data.integrations || []).map((each) => [each.id, each]));
    renderAll();
  }
  const payload = result.ok && result.data
    ? { integrations: result.data.integrations || [] }
    : { integrationsError: failureText(result, words) };
  host.send({ event: 'sendToPropertyInspector', context, action: key.action, payload });
}

/** Show the connection state in any open settings panel. */
function tellInspectors() {
  for (const [context, key] of keys) {
    if (!key.isInspectorOpen) continue;
    const payload = { status: feedStatus, themeColors: themeColors() };
    host.send({ event: 'sendToPropertyInspector', context, action: key.action, payload });
  }
}

function handleHostMessage(message) {
  const { event, context, action, payload } = message;
  const key = keys.get(context);
  switch (event) {
    case 'willAppear': {
      const added = { action, settings: (payload && payload.settings) || {}, image: '' };
      keys.set(context, added);
      noteFlashes(added, Date.now());
      if (action === ACTION.integration && feedStatus === 'online') refreshRunnable();
      instantClone.setWanted(true);
      renderAll();
      break;
    }
    case 'willDisappear':
      keys.delete(context);
      instantClone.setWanted(keys.size > 0);
      break;
    case 'keyDown':
      keyDown(context);
      break;
    case 'keyUp':
      keyUp(context);
      break;
    case 'didReceiveSettings':
      if (key) {
        key.settings = (payload && payload.settings) || {};
        // Another integration picked: its flashes so far are not news.
        key.seenFlashes = undefined;
        noteFlashes(key, Date.now());
      }
      renderAll();
      break;
    case 'didReceiveGlobalSettings': {
      const globals = (payload && payload.settings) || {};
      instantClone.setDockLink(globals.dockLink);
      motionChoice = globals.motion || 'auto';
      const nextTheme = themeFor(globals.theme);
      // A new theme draws at once; gliding between two themes means nothing.
      if (nextTheme !== theme) for (const each of keys.values()) Object.assign(each, { faceId: undefined, transition: null });
      theme = nextTheme;
      palette = paletteFor(theme, globals.colors && globals.colors[theme.id]);
      renderAll();
      break;
    }
    case 'sendToPlugin':
      if (payload && payload.openDashboard) {
        host.send({ event: 'openUrl', payload: { url: instantClone.dashboardUrl() } });
      }
      if (payload && payload.listIntegrations && key) sendIntegrations(context, key);
      break;
    case 'propertyInspectorDidAppear':
      if (key) key.isInspectorOpen = true;
      tellInspectors();
      break;
    case 'propertyInspectorDidDisappear':
      if (key) key.isInspectorOpen = false;
      break;
    default:
      break;
  }
}
