// The delay itself on the real app, seen from the dashboard and the OBS dock
// side by side. In every moment a stream goes through, both have to say the
// same true thing and offer the button that fits, and that button has to ask
// the app for what it says.
import test from 'node:test';
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { LIVE, openApp } from './browser.mjs';

/** Longer than a page waits for the app to confirm a press before it lets go of it. */
const SETTLE_MS = 6000;

/** The app started with `config`, and the dashboard and the dock showing its state. */
async function openBoth(t, config) {
  const app = await openApp(t, { config, destinations: [{ platform: 'youtube', name: 'YouTube' }] });
  const [dashboard, dock] = await Promise.all([app.page({ width: 1300, height: 900 }), app.page({ width: 420, height: 1400 })]);
  const onBoth = work => Promise.all([dashboard, dock].map(work));
  await Promise.all([dashboard.goto('/'), dock.goto('/dock')]);
  await onBoth(page => page.until(() => (typeof lastState === 'undefined' ? s : lastState)?.destinations.length === 1, 'the first state'));
  return { app, dashboard, dock, onBoth };
}

/** Runs in a page: what it says and offers. A button that can't be pressed is in brackets. */
function shown() {
  const words = id => {
    const el = document.getElementById(id);
    if (!el || !el.checkVisibility()) return '';
    const text = (el.tagName === 'INPUT' ? el.value : el.innerText).replace(/\s+/g, ' ').trim();
    return el.disabled ? `[${text}]` : text;
  };
  const first = (...ids) => ids.map(words).find(Boolean) || '';
  return typeof lastState !== 'undefined'
    ? { pill: words('state-pill'), number: words('delay-big'), line: words('delay-sub'), main: words('cp-cta'), second: first('cp-cancel', 'cp-cutafter'), banner: words('hold-banner') }
    : { pill: words('ph'), number: first('v', 'd'), line: words('w-tip'), main: words('main'), second: words('cancel'), banner: ['hold-why', 'hold-clock', 'hold-sub', 'hold-end'].map(words).filter(Boolean).join(' ') };
}

/** Wait for a page to come to rest on `want`; what it shows instead is the failure. */
async function settles(page, want, why) {
  const deadline = Date.now() + SETTLE_MS;
  let got;
  do {
    got = await page.run(shown);
    if (JSON.stringify(got) === JSON.stringify(want)) return;
    await sleep(50);
  } while (Date.now() < deadline);
  assert.deepEqual(got, want, why);
}

/** Runs in a page: from here on it shows the moments given to it, and its requests are kept instead of sent. */
function takeOver() {
  const paint = applyState;
  applyState = () => {};
  window.__show = state => {
    // The dashboard keeps the last delay in its field; each moment starts without one.
    const field = document.getElementById('delay-input');
    if (field && !state.armed_delay_ms) field.value = '';
    // An earlier press counts as answered.
    clearPending();
    paint(state);
  };
  window.__asked = [];
  const send = window.fetch;
  window.fetch = (address, options) => {
    if (options?.method !== 'POST') return send(address, options);
    window.__asked.push(address);
    return Promise.resolve(new Response('{"ok":true}', { headers: { 'Content-Type': 'application/json' } }));
  };
}

test('a delay left on is there on both, comes off on the dock, and needs OBS to be set again', LIVE, async t => {
  const { app, dashboard, dock } = await openBoth(t, 'armed_delay_ms=30000');
  const line = "A 30s delay is set. Press Activate once it's ready.";
  await settles(dashboard, { pill: 'OFFLINE', number: '30.0', line, main: '✕ Cancel', second: '', banner: '' });
  await settles(dock, { pill: 'OFFLINE', number: '30', line, main: '[Waiting for OBS]', second: '×', banner: '' });

  await dock.click('#cancel');
  await dashboard.until(() => lastState.phase === 'idle', 'the dashboard to follow');
  assert.match(app.saved(), /^armed_delay_ms=0$/m);

  await dashboard.click('.cp-profile-chip');
  await dashboard.until(() => document.body.innerText.includes("OBS isn't sending anything yet"), 'the reason a quick button does nothing');
  assert.equal((await app.get('/state')).armed_delay_ms, 0);
});

/** The app's own state, changed into each moment of a stream. */
function moments(idle) {
  const [destination] = idle.destinations;
  const offAir = [{ ...destination, alive: false, failure: { advice: 'Check the key', detail: 'refused', retries: true, retry_in_ms: 4000 } }];
  const live = {
    ...idle, ingest_alive: true, egress_alive: true, destinations_alive: 1, capacity_measured: true, capacity_kbps: 6000,
    buffer_capacity_ms_est: 600_000, keyframe_interval_ms: 2000, destinations: [{ ...destination, alive: true, bitrate_kbps: 6000 }],
  };
  const delay = ms => ({ armed_delay_ms: ms, target_delay_ms: ms });
  const active = { ...live, phase: 'active', ...delay(30_000), buffer_fill_ms: 31_000, current_delay_ms: 30_500 };
  const gone = { ...idle, phase: 'active', ...delay(30_000), current_delay_ms: 20_000, destinations_alive: 1 };
  return { idle, live, active, gone, delay, offAir };
}

/**
 * Each moment, in the order a stream meets them: the state, then what the
 * dashboard and the dock show, as [pill, number, line, main button, second
 * button, banner].
 */
const MOMENTS = [
  ['OBS has not started', m => m.idle,
    ['OFFLINE', '0.0', 'Waiting for OBS to connect…', '[Arm]', ''],
    ['OFFLINE', '0', 'Start streaming in OBS to InstantClone.', '[Waiting for OBS]', '']],
  ['live with no delay', m => m.live,
    ['LIVE', '0.0', '', '[Arm]', ''],
    ['LIVE', '0', 'Live, no delay.', '[Set a delay first]', '']],
  ['the buffer is filling', m => ({ ...m.live, phase: 'preparing', armed_delay_ms: 30_000, buffer_fill_ms: 12_000 }),
    ['ARMING', '12.0', 'Live until you activate.', '✕ Cancel', ''],
    ['ARMING', '12', 'Live until you activate.', '[Ready in 0:18]', '×']],
  ['the buffer is filling, and the delay starts by itself', m => ({ ...m.live, phase: 'preparing', armed_delay_ms: 30_000, buffer_fill_ms: 12_000, auto_activates: true }),
    ['ARMING', '12.0', 'Live until it activates by itself.', '✕ Cancel', ''],
    ['ARMING', '12', 'Live until it activates by itself.', '[Ready in 0:18]', '×']],
  ['ready', m => ({ ...m.live, phase: 'ready', armed_delay_ms: 30_000, buffer_fill_ms: 30_000 }),
    ['ARMED', '30.0', 'Ready. Press Activate to put viewers on the delay.', '▶ Activate', 'Disarm'],
    ['ARMED', '30', 'Ready. Press Activate to put viewers on the delay.', '▶ Activate', '×']],
  ['viewers are on the delay', m => m.active,
    ['ACTIVE', '30.0', '', '✕ Cut', '⏱ Cut after'],
    ['ACTIVE', '30', 'Viewers are 30.5s behind.', 'Cut', '⏱ Cut after']],
  ['a cut waits for the delay to air', m => ({ ...m.active, safe_cut_pending: true, safe_cut_remaining_ms: 12_400 }),
    ['ACTIVE', '30.0', 'Back to live in ~12s, once this airs.', '✕ Cut', '⏱ ~12s ✕'],
    ['ACTIVE', '30', 'Back to live in ~12s, once this airs.', 'Cut', '⏱ ~12s ✕']],
  ['on the way to a shorter delay', m => ({ ...m.active, ...m.delay(10_000) }),
    ['ACTIVE', '10.0', 'Moving to 10s…', '✕ Cut', '⏱ Cut after'],
    ['ACTIVE', '10', 'Viewers are 30.5s behind.', 'Cut', '⏱ Cut after']],
  ['on a 10s delay', m => ({ ...m.active, ...m.delay(10_000), buffer_fill_ms: 11_000, current_delay_ms: 10_500 }),
    ['ACTIVE', '10.0', '', '✕ Cut', '⏱ Cut after'],
    ['ACTIVE', '10', 'Viewers are 10.5s behind.', 'Cut', '⏱ Cut after']],
  ['on the way from there to a longer one', m => ({ ...m.active, buffer_fill_ms: 15_000, current_delay_ms: 10_500 }),
    ['ACTIVE', '10.0', 'Viewers are 10s behind. Moves to 30s in 0:15.', '✕ Cut', '⏱ Cut after'],
    ['ACTIVE', '10', 'Viewers are 10s behind. Moves to 30s in 0:15.', 'Cut', '⏱ Cut after']],
  ['the buffer is too small for the delay', m => ({ ...m.active, ...m.delay(120_000), buffer_fill_ms: 48_000, current_delay_ms: 48_000, capacity_short: { armed_ms: 120_000, holds_ms: 48_000, message: 'The buffer is short' } }),
    ['ACTIVE', '48.0', 'The buffer holds only 48s of this 2m delay at this bitrate. Make the buffer bigger in System.', '✕ Cut', '⏱ Cut after'],
    ['ACTIVE', '48', 'Viewers are 48.0s behind.', 'Cut', '⏱ Cut after']],
  ['no destination answers', m => ({ ...m.live, destinations_alive: 0, destinations: m.offAir }),
    ['NOT LIVE', '0.0', 'No destination is connected.', '[Arm]', ''],
    ['NOT LIVE', '0', 'No destination is connected.', '[Set a delay first]', '']],
  ['a stream that starts on the delay', m => ({ ...m.active, buffer_fill_ms: 10_000, current_delay_ms: 0, destinations_alive: 0, destinations: m.offAir }),
    ['NOT LIVE', '30.0', 'Viewers see you in 0:20.', '✕ Cut', '⏱ Cut after'],
    ['NOT LIVE', '30', 'Viewers see you in 0:20.', 'Cut', '⏱ Cut after']],
  ['OBS crashed', m => ({ ...m.gone, hold: { reason: 'crash', remaining_ms: 95_000, total_ms: 120_000 } }),
    ['HOLDING', '30.0', '', '[Waiting for OBS...]', '', 'OBS dropped. Your delay is still airing. Reconnect screen in 0:20 Reopen OBS in Normal Mode and start streaming · 1:35 left End now'],
    ['HOLDING', '30', 'Reopen OBS in Normal Mode and start streaming to resume.', '', '', 'OBS DROPPED 1:35 Your delay is still airing. Reconnect screen in 0:20. End now']],
  ['OBS came back', m => ({ ...m.active, buffer_fill_ms: 5000, current_delay_ms: 0 }),
    ['HOLDING', '30.0', 'OBS is back. Viewers see you in 0:25.', '✕ Cut', '⏱ Cut after'],
    ['HOLDING', '30', 'OBS is back. Viewers see you in 0:25.', 'Cut', '⏱ Cut after']],
  ['OBS was stopped, and the delay still airs', m => ({ ...m.gone, tail_ms: 8000 }),
    ['ENDING', '30.0', 'OBS stopped · your viewers are still watching the delay', '✕ Cut', '', 'OBS stopped. Your delay is still airing. 1 destination live · ends in 0:08, when viewers reach the end End now'],
    ['ENDING', '30', 'End now cuts it short.', 'Cut', '', 'DELAY AIRING 0:08 OBS stopped. The stream ends once your delay has aired. End now']],
  ['after the stream, the delay left on', m => ({ ...m.idle, phase: 'active', ...m.delay(30_000) }),
    ['OFFLINE', '30.0', 'Your next stream starts with this 30s delay.', '✕ Cut', ''],
    ['OFFLINE', '30', 'Your next stream starts with this 30s delay.', 'Cut', '']],
];

test('the dashboard and the dock tell each moment of a stream right', LIVE, async t => {
  const { app, dashboard, dock, onBoth } = await openBoth(t);
  const idle = await app.get('/state');
  await onBoth(page => page.run(takeOver));
  const looks = ([pill, number, line, main, second, banner = '']) => ({ pill, number, line, main, second, banner });
  for (const [name, state, onDashboard, onDock] of MOMENTS) {
    await t.test(name, async () => {
      const now = state(moments(idle));
      await Promise.all([[dashboard, onDashboard, 'the dashboard'], [dock, onDock, 'the dock']].map(async ([page, want, where]) => {
        await page.run(shows => __show(shows), now);
        await settles(page, looks(want), where);
      }));
    });
  }
});

test('each button asks the app for what it says', LIVE, async t => {
  const { app, onBoth } = await openBoth(t);
  const { live, active, gone } = moments(await app.get('/state'));
  await onBoth(page => page.run(takeOver));
  const main = ['#cp-cta', '#main'], second = ['#cp-cancel', '#cancel'], cutAfter = ['#cp-cutafter', '#cancel'], end = ['#hold-end', '#hold-end'];
  const ready = { ...live, phase: 'ready', armed_delay_ms: 30_000, buffer_fill_ms: 30_000 };
  for (const [name, state, buttons, wants, presses = 1] of [
    ['Activate', ready, main, '/activate'],
    ['Disarm', ready, second, '/disarm'],
    ['Cut', active, main, '/stop'],
    ['Cut after', active, cutAfter, '/cut-after'],
    ['a waiting cut, pressed again', { ...active, safe_cut_pending: true, safe_cut_remaining_ms: 12_400 }, cutAfter, '/cut-after/cancel'],
    ['End now, which wants a second press', { ...gone, hold: { reason: 'crash', remaining_ms: 95_000, total_ms: 120_000 } }, end, '/crash-protection/end', 2],
  ]) {
    await t.test(name, () => onBoth(async (page, at) => {
      // A press right after the button changed under the hand is ignored, on purpose.
      await page.run(shows => { __asked = []; __show(shows); }, live);
      await page.run(shows => __show(shows), state);
      await sleep(1000);
      for (let press = 1; press <= presses; press += 1) {
        assert.deepEqual(await page.run(() => __asked), [], `before press ${press}`);
        await page.click(buttons[at]);
      }
      await page.until(() => __asked.length, `${buttons[at]} to ask for something`);
      assert.deepEqual(await page.run(() => __asked), [wants]);
    }));
  }
});

test('with the app closed both pages offer nothing, and they pick up once it is back', LIVE, async t => {
  const { app, dashboard, onBoth } = await openBoth(t);
  const usable = page => page.run(() => {
    const main = document.querySelector('#cp-cta, #main');
    return !main.disabled && !main.closest('[inert]');
  });
  await app.restart(undefined, () => onBoth(async page => {
    await page.until(() => appLost, 'the page to notice');
    assert.equal(await usable(page), false);
  }));
  await onBoth(page => page.until(() => !appLost, 'the page to find the app again'));
  await app.post('/profiles', 'name=Back&delay_ms=7000', 'application/x-www-form-urlencoded');
  await dashboard.until(() => document.querySelector('#cp-profiles').innerText.includes('7s'), 'news from the app that came back');
});
