// Settings and destinations on the real app: change every control, save,
// restart the app, and the page has to show what was picked.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { freePort, LIVE, openApp } from './browser.mjs';

/** The app and a page of it. `show(tab)` loads the dashboard afresh on that tab. */
async function openDashboard(t, options) {
  const app = await openApp(t, options);
  const page = await app.page();
  const show = async (tab, subtab) => {
    await page.goto('/');
    await page.until(() => dashboardShown && platforms.length > 0, 'the dashboard');
    await page.run((name, sub) => { showTab(name); if (sub) showSubTab(name, sub); }, tab, subtab);
  };
  return { app, page, show };
}

/** System controls the sweep leaves alone, and why. */
const NOT_SWEPT = {
  's-startup': 'writes to the startup list of the PC the tests run on',
  's-ibind': 'opens the app to the network, which a firewall asks about', 's-wbind': 'same',
  's-wport': 'moves the dashboard: its own test',
  's-language': 'reloads the page: its own test',
  's-ingest-key': 'its own Save key button', 'pd-port': 'its own Save button',
  'sec-pw': 'its own button', 'sec-pw2': 'its own button',
  'prof-name': 'adds a delay profile', 'prof-secs': 'adds a delay profile',
  'reset-confirm-input': 'only unlocks Reset', 'midi-device': 'lists what is plugged in',
};

test('every System control is saved, and shown again after a restart', LIVE, async t => {
  const { app, page, show } = await openDashboard(t);
  await show('system');
  const swept = await page.run(async (leftOut, port) => {
    const pane = document.querySelector('.tab-pane[data-pane="system"]');
    const said = () => settingsBody().toString();
    const report = { changed: [], ignored: [] };
    // One at a time, so a control Save would not send is named.
    const change = (name, act) => {
      const before = said();
      act();
      report[said() === before ? 'ignored' : 'changed'].push(name);
    };
    const NEW_VALUE = {
      checkbox: el => el.click(),
      radio: el => el.click(),
      'select-one': el => { el.selectedIndex = (el.selectedIndex + 1) % el.options.length; },
      color: el => { el.value = '#12ab34'; },
      number: el => { el.value = el.id === 's-iport' ? port : +el.value + 1; },
      range: el => { el.value = +el.value + +el.step; },
      text: el => { el.value = el.id === 's-twitch-client' ? 'abcdefghij0123456789abcdefghij' : `${el.id.slice(-4)}.x`; },
    };
    const fields = [...pane.querySelectorAll('input, select, textarea')]
      .filter(el => !leftOut.includes(el.id) && el.type !== 'radio' && !el.closest('[role="dialog"], .sys-find'));
    // Both screens on first: what they are off for hides the rest.
    for (const el of fields) {
      change(el.id, () => {
        NEW_VALUE[el.type](el);
        for (const type of ['input', 'change']) el.dispatchEvent(new Event(type, { bubbles: true }));
      });
    }
    for (const [name, choices] of [['reconnect screen', '#s-cp-themes button'], ['delay transition', '#s-dt-themes button']]) {
      change(name, () => [...document.querySelectorAll(choices)].at(-1).click());
    }
    const tray = document.querySelector('input[name="s-tray-color"]:not(:checked)');
    if (tray) change('tray color', () => tray.click());
    return { ...report, form: said() };
  }, Object.keys(NOT_SWEPT), await freePort());
  assert.deepEqual(swept.ignored, [], 'controls that Save does not send');
  assert.ok(swept.changed.length >= 20, `found ${swept.changed.length} controls`);

  await page.click('#sys-foot .ic-btn-primary');
  await page.until(() => !settingsDirty(), 'the save');
  await app.restart();
  await show('system');
  assert.equal(await page.run(() => settingsBody().toString()), swept.form);
});

test('Discard puts back what was saved', LIVE, async t => {
  const { page, show } = await openDashboard(t);
  await show('system');
  const saved = await page.run(() => settingsBody().toString());
  await page.run(() => { $('s-auto-arm').click(); $('s-bmb').value = 4321; $('s-bmb').dispatchEvent(new Event('input', { bubbles: true })); });
  await page.until(() => !$('sys-foot').hidden, 'the save bar');
  await page.run(() => discardSettings());
  await page.until(() => $('sys-foot').hidden, 'the save bar to go');
  assert.equal(await page.run(() => settingsBody().toString()), saved);
});

test('a language picked is the one the page comes back in', LIVE, async t => {
  const { page, show } = await openDashboard(t);
  await show('system');
  const pick = async language => {
    await page.set('#s-language', language);
    await page.click('#sys-foot .ic-btn-primary');
    await page.until(want => document.documentElement.lang === want && dashboardShown && $('s-language').value === want, `the page in ${language}`, language);
    return page.run(() => document.querySelector('.tab[data-tab="destinations"]').textContent.trim());
  };
  const spanish = await pick('es');
  await show('system');
  assert.notEqual(spanish, await pick('en'));
});

test('a stream key for OBS locks the door, and clearing it opens it', LIVE, async t => {
  const { app, page, show } = await openDashboard(t);
  await show('system', 'access');
  const save = '[onclick="saveIngestKey(this)"]';
  await page.set('#s-ingest-key', 'only-my-obs');
  await page.click(save);
  await page.until(() => $('ingest-status').textContent === 'Locked', 'the lock');
  assert.equal((await app.get('/config')).ingest_key, 'only-my-obs');
  assert.equal(await page.run(() => $('obs-key').textContent), 'only-my-obs', 'the OBS tab gives the same key');
  await page.set('#s-ingest-key', '');
  await page.click(save);
  await page.until(() => $('ingest-status').textContent === 'Unlocked', 'the lock to open');
  assert.equal((await app.get('/config')).ingest_key, '');
});

test('a new stream key made right after a save is not written over by news of that save', LIVE, async t => {
  const { page, show } = await openDashboard(t);
  await show('system', 'access');
  const [made, left] = await page.run(async () => {
    const field = $('s-ingest-key');
    field.value = 'the-one-before';
    await saveIngestKey(null);
    genIngestKey();
    const made = field.value;
    await loadConfig({ live: true });
    return [made, field.value];
  });
  assert.match(made, /^[0-9a-f]{32}$/);
  assert.equal(left, made);
});

test('with a password on, only the links that carry the token open', LIVE, async t => {
  const { app, page, show } = await openDashboard(t);
  await show('system', 'access');
  const links = () => page.run(() => ['sec-dock-url', 'dock-url', 'chat-dock-url'].map(id => $(id).textContent));
  await page.run(() => { askFirst = async () => true; $('sec-pw').value = 'a long password'; return enableAuth(null, 'sec-pw'); });
  await page.until(() => $('sec-dock-url').textContent.includes('token='), 'the dock link');
  assert.notEqual(await app.status('/dock'), 200, 'the bare address');
  const before = await links();
  for (const link of before) assert.equal(await app.status(link), 200);
  await page.run(() => regenDock(null));
  await page.until(old => $('sec-dock-url').textContent !== old, 'a new dock link', before[0]);
  assert.notEqual(await app.status(before[0]), 200, 'the link it replaced');
  for (const link of await links()) assert.equal(await app.status(link), 200);
  await page.run(() => disableAuth(null));
  await page.until(() => fetch('/config').then(answer => answer.json()).then(config => !config.auth_enabled), 'the password to be off');
  assert.equal(await app.status('/dock'), 200);
});

test('a delay profile is added, renamed in place and offered as a quick button', LIVE, async t => {
  const { app, page, show } = await openDashboard(t);
  const listed = async () => (await app.get('/profiles')).map(({ name, delay_ms }) => [name, delay_ms]);
  const others = await listed();
  await show('system', 'general');
  await page.set('#prof-name', 'Finals');
  await page.set('#prof-secs', '42');
  await page.click('#prof-new button');
  await page.until(() => [...$('cp-profiles').children].some(chip => chip.dataset.name === 'Finals' && +chip.dataset.ms === 42_000), 'the quick button');
  assert.ok(await page.run(() => saveProfile('Grand finals', 43, 'Finals')));
  assert.deepEqual(await listed(), [...others, ['Grand finals', 43_000]]);

  // Deleted, and made again before the Undo runs out: the delete must not take the new one.
  await page.run(() => { askFirst = async () => true; return delProfile('Grand finals'); });
  assert.ok(await page.run(() => saveProfile('Grand finals', 44)));
  await page.until(() => !document.querySelector('#toast-rail [data-undo]'), 'the Undo to go');
  assert.deepEqual(await listed(), [...others, ['Grand finals', 44_000]]);
});

test('a hotkey is recorded as pressed, kept, and cleared', { ...LIVE, skip: LIVE.skip || (process.platform !== 'win32' && 'global hotkeys are Windows only') }, async t => {
  const { page, show } = await openDashboard(t);
  await show('system', 'controls');
  const field = '#ctl-rows .hk-capture[data-action="toggle"]';
  await page.click(field);
  await page.until(at => document.querySelector(at).classList.contains('recording'), 'the field to listen', field);
  await page.press({ key: 'F20', code: 'F20', keyCode: 131, modifiers: 1 | 2 | 8 });
  await page.until(() => fetch('/config').then(answer => answer.json()).then(config => config.hotkeys.toggle), 'the hotkey to be saved');
  await show('system', 'controls');
  assert.equal(await page.run(at => document.querySelector(at).innerText.replace(/\s/g, ''), field), 'Ctrl+Alt+Shift+F20');
  await page.run(at => document.querySelector(at).nextElementSibling.click(), field);
  await page.until(() => fetch('/config').then(answer => answer.json()).then(config => !config.hotkeys.toggle), 'the hotkey to be cleared');
  assert.match(await page.run(at => document.querySelector(at).className, field), /empty/);
});

/** The Destinations tab of an app that has `destinations`, and the ways to use its form. */
async function openDestinations(t, ...destinations) {
  const { app, page, show } = await openDashboard(t, { destinations });
  const reload = () => show('destinations');
  await reload();
  /** Open the form on the destination called `name`, or empty for a new one. */
  const openForm = async name => {
    if (name) await page.until(wanted => lastDests.some(dest => dest.name === wanted), 'the destinations', name);
    await page.run(wanted => openDestForm(lastDests.find(dest => dest.name === wanted) ?? null), name);
    await page.until(() => $('dest-form-twitch-ingest').options.length > 1, "Twitch's servers");
  };
  return {
    page, reload, openForm,
    choose: slug => page.click(`#dest-form-plats label:has(input[value="${slug}"])`),
    /** What the open form holds, and which of its rows show. */
    readForm: () => page.run(() => ({
      ...Object.fromEntries(['platform', 'custom', 'name', 'twitch-ingest', 'youtube-ingest', 'format', 'audio'].map(id => [id, $(`dest-form-${id}`).value])),
      vod: $('dest-form-vod-audio').checked, sending: $('dest-form-enabled').checked, key: $('dest-form-key-hint').textContent !== '',
    })),
    save: () => page.run(() => saveDestForm()),
    saved: async name => (await app.get('/destinations')).find(dest => dest.name === name),
  };
}

test('a destination on each platform opens again as it was filled in', LIVE, async t => {
  const { page, reload, openForm, choose, readForm, save, saved } = await openDestinations(t);
  const slugs = await page.run(() => platforms.map(platform => platform.slug));
  assert.ok(slugs.length >= 5);
  for (const slug of slugs) {
    await openForm();
    await choose(slug);
    // The last choice of every list that shows, and every box the other way.
    await page.run(name => {
      $('dest-form-more').open = true;
      const shows = el => el.offsetParent !== null;
      const set = (el, value) => { el.value = value; el.dispatchEvent(new Event('change', { bubbles: true })); };
      for (const list of $('dest-form').querySelectorAll('select')) if (shows(list)) set(list, list.options[list.options.length - 1].value);
      if (shows($('dest-form-custom'))) set($('dest-form-custom'), 'rtmps://example.test:443/app');
      if (shows($('dest-form-vod-audio'))) $('dest-form-vod-audio').click();
      $('dest-form-name').value = name;
      $('dest-form-key').value = `key-of-${name}`;
    }, slug);
    const filled = await readForm();
    assert.ok(await save(), `${slug}: ${await page.run(() => $('dest-form-msg').textContent)}`);
    await reload();
    await openForm(slug);
    assert.equal(await page.run(() => $('dest-form-more').open), false, 'More options stays shut until it is asked for');
    assert.deepEqual(await readForm(), { ...filled, key: (await saved(slug)).stream_key_set }, slug);
  }
});

test('a destination moved to another platform asks for that one\'s key', LIVE, async t => {
  const { openForm, choose, readForm, save, saved } = await openDestinations(t, { platform: 'twitch', name: 'mine' });
  await openForm('mine');
  await choose('youtube');
  assert.equal((await readForm()).key, false, 'no key is said to be there');
  await save();
  assert.equal((await saved('mine')).platform, 'twitch', 'nothing is saved without one');
  await choose('twitch');
  assert.equal((await readForm()).key, true, 'its own key is still there');
  assert.ok(await save());
  assert.equal((await saved('mine')).stream_key_set, true);
});

test('a key kept through the test destination only goes back to its own platform', LIVE, async t => {
  const { reload, openForm, choose, readForm, save, saved } = await openDestinations(t, { platform: 'twitch', name: 'mine' });
  await openForm('mine');
  await choose('sink');
  assert.ok(await save());
  await reload();
  await openForm('mine');
  await choose('trovo');
  assert.equal((await readForm()).key, false, "Trovo is not said to have Twitch's key");
  await save();
  assert.equal((await saved('mine')).platform, 'sink', 'and nothing is saved without its own');
  await choose('twitch');
  assert.equal((await readForm()).key, true, 'Twitch still has it');
  assert.ok(await save());
  const back = await saved('mine');
  assert.deepEqual([back.platform, back.stream_key_set], ['twitch', true]);
});

test('a key goes with its server: said while another one is typed, and asked for on save', LIVE, async t => {
  const { page, openForm, readForm, save, saved } = await openDestinations(t, { platform: 'custom', name: 'mine', custom_egress_url: 'rtmps://example.test:443/app' });
  await openForm('mine');
  const says = async url => { await page.set('#dest-form-custom', url); return (await readForm()).key; };
  assert.equal(await says('rtmps://EXAMPLE.test:1935/another/app'), true, 'the same server, on another path');
  assert.equal(await says('rtmps://elsewhere.test/app'), false, 'another server');
  await save();
  assert.equal((await saved('mine')).custom_egress_url, 'rtmps://example.test:443/app', 'nothing is saved without its key');
  assert.equal(await says('rtmps://example.test/other'), true, 'back on its own');
  assert.ok(await save());
  const { custom_egress_url, stream_key_set } = await saved('mine');
  assert.deepEqual([custom_egress_url, stream_key_set], ['rtmps://example.test/other', true]);
});

test('switching a destination off changes nothing else about it', LIVE, async t => {
  // Set away from what a new one has: a lost one would show.
  const { page, saved } = await openDestinations(t, { platform: 'twitch', name: 'mine', twitch_ingest: 'euw30', audio_track: '2', vod_audio: true });
  await page.until(() => lastDests.length > 0, 'the destinations');
  const was = await saved('mine');
  await page.run(id => toggleDest(lastDests.find(dest => dest.id === id)), was.id);
  await page.until((id, on) => lastDests.find(dest => dest.id === id).enabled !== on, 'the switch', was.id, was.enabled);
  const now = await saved('mine');
  for (const key of ['name', 'platform', 'twitch_ingest', 'stream_format', 'audio_track', 'vod_audio', 'stream_key_set']) assert.equal(now[key], was[key], key);
  assert.equal(now.enabled, !was.enabled);
});

test('a folder picked for overlays is the one listed and served', LIVE, async t => {
  const { app, page, show } = await openDashboard(t);
  const folder = path.join(app.dir, 'elsewhere');
  fs.mkdirSync(folder);
  fs.writeFileSync(path.join(folder, 'from-elsewhere.html'), '<html><body>hello</body></html>');
  await show('overlay');
  await page.run(dir => { $('s-ovdir').value = dir; return saveOverlaysDir($('ov-dir-save')); }, folder);
  assert.deepEqual((await app.get('/overlays')).map(overlay => overlay.slug), ['from-elsewhere']);
  assert.equal(await app.status('/overlay/from-elsewhere.html'), 200);
  await show('overlay');
  assert.equal(await page.run(() => $('s-ovdir').value), folder);
});

test('the dashboard follows its own port when it moves', LIVE, async t => {
  const { app, page, show } = await openDashboard(t);
  await show('system', 'access');
  const port = await freePort();
  await page.set('#s-wport', port);
  await page.run(() => saveSettings());
  await page.until(want => +location.port === want && dashboardShown, 'the dashboard at its new address', port);
  assert.match(app.saved(), new RegExp(`^web_port=${port}$`, 'm'));
  await app.restart(port);
  await show('system');
  assert.equal(await page.run(() => +$('s-wport').value), port);
});
