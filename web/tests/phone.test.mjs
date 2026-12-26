// The phone deck (web/phone/): what its delay panel says and offers for each
// state the app can report.
import test from 'node:test';
import assert from 'node:assert/strict';
import { loadPage, plain } from './page.mjs';

/** What the app sends while OBS streams, with one destination live and no delay. */
const LIVE_NOW = { live: true, on_air: true, phase: 'idle', armed_ms: 0, target_ms: 0, current_ms: 0 };
const ACTIVE = { ...LIVE_NOW, phase: 'active', armed_ms: 30_000, target_ms: 30_000, current_ms: 30_500 };
const HELD = { ...ACTIVE, live: false, current_ms: 20_000, hold: { reason: 'crash', left_s: 95 } };

test('the delay panel says who sees what, and offers what can happen next', () => {
  for (const [why, before, feed, word, num, sub, does] of [
    ['OBS is not streaming', null, { live: false, phase: 'idle' }, 'OFFLINE', '', "OBS isn't streaming to InstantClone", 'on Arm'],
    ['live with no delay', null, LIVE_NOW, 'LIVE', '', 'No delay. Arm it from any deck.', 'on Arm'],
    ['no destination answers', null, { ...LIVE_NOW, on_air: false, none: true }, 'NOT LIVE', '', 'No destination is connected.', 'on Arm'],
    ['the buffer is filling', null, { ...LIVE_NOW, phase: 'preparing', armed_ms: 30_000, fill_ms: 12_000 }, 'ARMING', '12.0 s / 30.0 s', 'Live until you activate.', 'off Cancel'],
    ['and starts by itself', null, { ...LIVE_NOW, phase: 'preparing', armed_ms: 30_000, fill_ms: 12_000, auto: true }, 'ARMING', '12.0 s / 30.0 s', 'Live until it activates by itself.', 'off Cancel'],
    ['ready', null, { ...LIVE_NOW, phase: 'ready', armed_ms: 30_000 }, 'ARMED', '30.0 s', 'Ready. Press Activate to put viewers on the delay.', 'on Activate'],
    ['viewers are on the delay', null, ACTIVE, 'ACTIVE', '30.5 s', 'behind live', 'cut Cut now'],
    ['a cut waits for the delay to air', null, { ...ACTIVE, cut_pending: true, cut_s: 12 }, 'ACTIVE', '30.5 s', 'Back to live in ~12s, once this airs.', 'cut Cut now'],
    ['on the way to a longer delay', ACTIVE, { ...ACTIVE, armed_ms: 90_000, target_ms: 90_000, wait_s: 25 }, 'ACTIVE', '30.5 s', 'Moves to 1m 30s in 0:25.', 'cut Cut now'],
    ['just activated, the last of it still coming in', { ...LIVE_NOW, phase: 'ready', armed_ms: 30_000 }, { ...ACTIVE, wait_s: 1 }, 'ACTIVE', '30.5 s', 'behind live', 'cut Cut now'],
    ['a stream that starts on the delay', null, { ...ACTIVE, on_air: false, wait_s: 20 }, 'NOT LIVE', '30.0 s', 'Viewers see you in 0:20.', 'cut Cut now'],
    ['OBS crashed, the delay still airs', null, HELD, 'HOLDING', '1:35', 'Your delay is still airing. Reconnect screen in 0:20.', ' '],
    ['OBS crashed, the delay has aired', null, { ...HELD, current_ms: 0 }, 'HOLDING', '1:35', 'OBS dropped. Viewers see the reconnect screen.', ' '],
    ['OBS froze: its picture is replaced at once', null, { ...HELD, hold: { reason: 'freeze', left_s: 95 } }, 'HOLDING', '1:35', 'OBS froze. Viewers see the reconnect screen.', ' '],
    ['OBS came back', HELD, { ...ACTIVE, wait_s: 25 }, 'HOLDING', '30.0 s', 'OBS is back. Viewers see you in 0:25.', 'cut Cut now'],
    ['OBS was stopped, and the delay still airs', null, { ...ACTIVE, live: false, tail_s: 8 }, 'ENDING', '0:08', 'OBS stopped. The stream ends once your delay has aired.', 'cut End now'],
    ['set with OBS off', null, { live: false, phase: 'preparing', armed_ms: 30_000 }, 'OFFLINE', '30.0 s', "A 30s delay is set. Press Activate once it's ready.", 'off Cancel'],
    ['left on after the stream', null, { ...ACTIVE, live: false, on_air: false }, 'OFFLINE', '30.0 s', 'Your next stream starts with this 30s delay.', 'cut Cut now'],
  ]) {
    const page = loadPage('phone.html');
    for (const heard of [before, feed].filter(Boolean)) page.run('watchHold')(heard);
    const view = plain(page.run('delayView')(feed));
    assert.deepEqual([view.word, view.num, view.sub, `${view.main} ${view.btn}`], [word, num, sub, does], why);
    assert.equal(view.bar, word === 'ARMING', `${why}: the bar shows only while the buffer fills`);
  }
});

test('a delay in a sentence reads as it does on the dashboard', () => {
  const [phone, dashboard] = ['phone.html', 'index.html'].map(file => loadPage(file));
  for (const [ms, words] of [[30_000, '30s'], [59_600, '1m'], [65_000, '1m 05s'], [90_000, '1m 30s'], [3_600_000, '1h'], [3_900_000, '1h 5m']]) {
    assert.deepEqual([phone.run('sayDelay')(ms), dashboard.run('fmtDelay')(ms)], [words, words]);
  }
});
