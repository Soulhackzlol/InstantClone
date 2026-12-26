// Integrations on the real app: every control the editors draw changes the
// integration it belongs to, and the app keeps the change.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { LIVE, openApp, until } from './browser.mjs';

/** The app, and its dashboard on the Integrations tab with the sweep below in it. */
async function openIntegrations(t) {
  const app = await openApp(t);
  const page = await app.page({ inside: 'integrations.js' });
  await page.goto('/');
  await page.until(() => dashboardShown, 'the dashboard');
  await page.run(() => showTab('integrations'));
  await page.until(() => __inside('S.data && S.data.catalog'), 'the integrations');
  await page.run(installSweep);
  return { app, page };
}

/** Puts `window.sweep(root)` in the page: uses every control under `root` of the editor that is open. */
function installSweep() {
  const NOT_SETTINGS = /^(try|test-value|pick-find|name|enabled|t-try|h-enabled)$/;
  const CONTROLS = ['[data-bind]', '[data-act^="set-"]', '[data-act="r-match"]', '[data-act^="b-cond-"]', '[data-act="b-color"]', '[data-act="l-swatch"]'];
  /** What to type into a field, by what it takes. */
  const TYPED = [
    [/dur/, '2m'], [/url|link/, 'https://example.com/x.png'], [/color/i, '#123456'], [/quiet/, '03:15'], [/command/, '!zz'], [/aliases/, '!yy !xx'],
    [/r-value|param|minutes|seconds|tier-from|brightness|amount| by$/, '7'], [/save_as/, 'zz'], [/ path|path /, 'C:\\S\\z.txt'], [/./, 'zed'],
  ];
  const owner = () => __inside('OWNERS[Modal.kind]');
  const draft = () => JSON.stringify(owner().d);
  const nameOf = el => ['bind', 'name', 'n', 'act', 'v'].map(key => el.dataset[key] ?? '').join('|');
  const isChosen = el => el.classList.contains('on') || el.getAttribute('aria-pressed') === 'true' || el.getAttribute('aria-checked') === 'true';
  function use(el) {
    if (el.dataset.act) { el.click(); return; }
    if (el.type === 'checkbox') el.checked = !el.checked;
    else if (el.tagName === 'SELECT') el.value = [...el.options].filter(option => !option.disabled && option.value !== el.value).at(-1).value;
    else if (el.type === 'range') el.value = +el.value === +el.max ? el.min : el.max;
    else el.value = TYPED.find(([field]) => field.test(`${el.dataset.bind} ${el.dataset.name || ''}`))[1];
    for (const type of ['input', 'change']) el.dispatchEvent(new Event(type, { bubbles: true }));
  }
  window.sweep = async root => {
    const used = [], dead = [], seen = new Set();
    const next = () => [...document.querySelectorAll(CONTROLS.map(control => `.ig-modal ${root} ${control}`).join())].find(el =>
      !seen.has(nameOf(el)) && !el.disabled && !isChosen(el) && !NOT_SETTINGS.test(el.dataset.bind || '') && !el.closest('[data-leaving]')
      && !(el.tagName === 'SELECT' && el.options.length < 2));
    for (let el = next(); el; el = next()) {
      const name = nameOf(el), was = draft();
      seen.add(name);
      use(el);
      await new Promise(resolve => setTimeout(resolve));
      (draft() === was ? dead : used).push(name);
    }
    return { used, dead };
  };
  /** Save the open draft; hands back what the app was given and what it kept, both without blanks. */
  window.saveDraft = async () => {
    // Off: two that are on may not answer the same command.
    const given = { ...JSON.parse(draft()), enabled: false };
    const answer = await __inside('api')('/integrations/save', given);
    if (!answer.ok) return { refused: answer.error };
    const { integrations } = await (await fetch('/integrations')).json();
    const kept = integrations.find(integration => integration.id === (given.id || answer.id));
    return { given: given.handlers, kept: kept.handlers };
  };
}

/** Everything `given` says that `kept` doesn't, as "path: given > kept". The app may fill in more. */
function lost(given, kept, path = '') {
  if (given && typeof given === 'object') return Object.keys(given).flatMap(key => lost(given[key], kept?.[key], `${path}.${key}`));
  if (given === '' || given == null || String(given) === String(kept)) return [];
  return [`${path}: ${given} > ${kept}`];
}

async function sweepAndSave(page, name, root) {
  const { used, dead } = await page.run(at => sweep(at), root);
  assert.deepEqual(dead, [], `${name}: controls that change nothing`);
  const { refused, given, kept } = await page.run(() => saveDraft());
  assert.equal(refused, undefined, `${name} is saved`);
  assert.deepEqual(lost(given, kept), [], `${name}: what the app did not keep`);
  return used.length;
}

test('every setting of every step is kept by the app', LIVE, async t => {
  const { page } = await openIntegrations(t);
  const kinds = await page.run(() => __inside('Object.keys(KINDS)'));
  let used = 0;
  for (const kind of kinds) {
    await t.test(kind, async () => {
      await page.run(step => __inside(`(step => {
        Modal.close(true);
        const trigger = newTrigger('chat_command');
        Builder.open({ id: '', name: 'With ' + step, enabled: false, preset: '', cooldown_ms: 0, handlers: [{ enabled: true, trigger, steps: [newStep(step, trigger)] }] }, {});
        Builder.sel = [0];
        Builder.render();
      })`)(step), kind);
      used += await sweepAndSave(page, kind, '.ig-inspector');
    });
  }
  assert.ok(used > 60, `used ${used} controls`);
});

test('every setting of every trigger is kept by the app', LIVE, async t => {
  const { page } = await openIntegrations(t);
  for (const type of ['event', 'chat_command', 'chat_message', 'timer', 'webhook', 'shortcut', 'chat_activity', 'scene', 'block']) {
    await t.test(type, async () => {
      await page.run(trigger => __inside(`(type => {
        Modal.close(true);
        Builder.open({ id: '', name: 'On ' + type, enabled: false, preset: '', cooldown_ms: 0, handlers: [{ enabled: true, trigger: newTrigger(type), steps: [{ type: 'chat', params: { text: 'hi' }, then: [], else: [] }] }] }, {});
        Builder.sel = 'trigger';
        Builder.render();
      })`)(trigger), type);
      await sweepAndSave(page, type, '.ig-inspector');
    });
  }
});

test('every option of every ready-made integration is kept by the app', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  const presets = (await app.get('/integrations')).catalog.presets.map(preset => preset.id);
  assert.ok(presets.length > 10);
  for (const preset of presets) {
    await t.test(preset, async () => {
      await page.run(id => __inside(`(async id => {
        Modal.close(true);
        await api('/integrations/add', { preset: id });
        await load();
        Editor.open(S.data.integrations.find(integration => integration.preset === id), false, {});
      })`)(id), preset);
      // One moment of each kind: a sub's options are a gifted sub's too.
      const moments = await page.run(() => __inside(`Editor.d.handlers.map((handler, at) => ({ at, kind: handler.trigger.type }))
        .filter(({ kind }, at, all) => all.findIndex(other => other.kind === kind) === at).map(({ at }) => at)`));
      for (const moment of moments) {
        const offered = () => page.run(at => __inside(`(at => {
          Editor.sel = at; Editor.chip = null; Editor.render();
          return Editor.chips(Editor.stepOf(Editor.handler()), Editor.handler()).map(chip => chip.id);
        })`)(at), moment);
        const chips = await offered();
        assert.deepEqual(chips, [...new Set(chips)], 'a chip offered twice');
        for (const chip of chips) {
          // What another chip was just set to can leave this one nothing to say.
          if (!(await offered()).includes(chip)) continue;
          const said = await page.run(id => __inside(`(id => {
            Editor.chip = id; Editor.render();
            return Modal.form.querySelector('.ig-opt-pop')?.textContent.trim();
          })`)(id), chip);
          assert.ok(said, `${chip} opens empty`);
          await sweepAndSave(page, `${preset}, ${chip}`, '.ig-opt-pop');
        }
        await offered();
        await sweepAndSave(page, preset, '.ig-ed-main');
      }
    });
  }
});

const tracking = async app => (await app.get('/integrations')).tracking;
const fill = (page, fields) => page.run(values => {
  for (const [field, value] of values) {
    const el = document.querySelector(`.ig-modal ${field}`);
    if (el.type === 'checkbox') { if (el.checked !== value) el.click(); continue; }
    el.value = value;
    for (const type of ['input', 'change']) el.dispatchEvent(new Event(type, { bubbles: true }));
  }
}, Object.entries(fields));
const SAVE = '.ig-modal [data-act="save"]';
const dialogClosed = page => page.until(() => !document.querySelector('.ig-modal:not(.closing)'), 'the dialog to close');

test('a goal counts from and up to the numbers it was given, across a restart', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  await page.run(() => { showTab('overlay'); showSubTab('overlay', 'goals'); Integrations.newTracker('goal'); });
  await page.click('.ig-modal [data-act="tr-counts"][data-v="bits"]');
  await fill(page, { '[data-bind="tr-name"]': 'New mic', '[data-bind="tr-target"]': '500', '[data-bind="tr-value"]': '40', '[data-bind="tr-each"]': true });
  await page.click(SAVE);
  await dialogClosed(page);
  for (const step of [100, -1, 1]) await page.click(`#ov-goals [data-act="tr-change"][data-n="${step}"]`);
  await page.until(() => fetch('/integrations').then(answer => answer.json()).then(data => data.tracking.goals[0].value === 140), 'the goal to move');
  const [goal] = (await tracking(app)).goals;
  assert.deepEqual([goal.name, goal.counts, goal.target, goal.each_stream], ['New mic', 'bits', 500, true]);
  // A count is written down within seconds, not at each step.
  const kept = path.join(app.dir, 'instantclone.integrations-data.json');
  await until(() => fs.existsSync(kept) && fs.readFileSync(kept, 'utf8').includes('140'), 'the count to be written down');
  await app.restart();
  assert.deepEqual((await tracking(app)).goals, [goal]);
});

test('a goal is renamed where its name reads, and Escape leaves it', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  await page.run(() => { showTab('overlay'); showSubTab('overlay', 'goals'); Integrations.newTracker('goal'); });
  await fill(page, { '[data-bind="tr-name"]': 'New mic' });
  await page.click(SAVE);
  await dialogClosed(page);
  const type = (name, key) => page.run((text, pressed) => {
    const field = document.querySelector('#ov-goals .ovg-title');
    field.focus();
    field.value = text;
    field.dispatchEvent(new KeyboardEvent('keydown', { key: pressed, bubbles: true, cancelable: true }));
    if (document.activeElement === field) field.blur();
    field.dispatchEvent(new Event('change', { bubbles: true }));
  }, name, key);
  const kept = async () => (await tracking(app)).goals[0].name;
  await type('Better camera', 'Enter');
  await until(async () => await kept() === 'Better camera', 'the new name');
  await type('Oops', 'Escape');
  await page.until(() => document.querySelector('#ov-goals .ovg-title').value === 'Better camera', 'the name to come back');
  assert.equal(await kept(), 'Better camera');
});

test('an integration puts its own key on the phone deck, keeps its name there, and takes it off', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  const keys = async () => ((await app.get('/phone/deck/deck')).deck?.tabs || []).flatMap(tab => tab.tiles).filter(tile => tile.ig).map(tile => tile.label);
  await page.run(() => __inside(`(() => {
    Builder.open({ id: '', name: 'Clip it', enabled: true, preset: '', cooldown_ms: 0, handlers: [{ enabled: true, trigger: newTrigger('shortcut'), steps: [{ type: 'deck_key', params: { action: 'flash' }, then: [], else: [] }] }] }, {});
    Builder.sel = 'trigger';
    Builder.render();
  })`)());
  await page.click('.ig-modal [data-act="deck-put"]');
  await page.click(SAVE);
  await until(async () => (await keys()).length === 1, 'the key on the deck');
  assert.deepEqual(await keys(), ['Clip it']);
  const [made] = (await app.get('/integrations')).integrations;
  assert.equal(made.enabled, true, 'a deck key is all a button needs');

  await app.post('/integrations/save', { ...made, name: 'Save that' });
  assert.deepEqual(await keys(), ['Save that'], 'the key follows the name');
  await app.post('/integrations/save', { ...made, name: 'Save that' });
  assert.equal((await keys()).length, 1, 'saving again adds no other');

  await page.run(() => __inside(`(async () => {
    Modal.close(true);
    await load();
    Builder.open(S.data.integrations[0], {});
    Builder.sel = 'trigger';
    Builder.render();
  })`)());
  await page.click('.ig-modal [data-act="deck-off"]');
  await page.click(SAVE);
  await until(async () => (await keys()).length === 0, 'the key to go');
});

test('a timer runs by its settings, and a new start applies once it is reset', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  await page.run(() => { showTab('overlay'); showSubTab('overlay', 'goals'); Integrations.newTracker('timer'); });
  const lasts = field => `[data-bind="tr-dur"][data-name="${field}"]`;
  await fill(page, { '[data-bind="tr-name"]': 'Subathon', [lasts('start_s')]: '1h 30m', [lasts('max_s')]: '3h', [lasts('per_sub_s')]: '90', [lasts('per_follow_s')]: '7' });
  await page.click(SAVE);
  await dialogClosed(page);
  const [timer] = (await tracking(app)).timers;
  assert.deepEqual([timer.name, timer.start_s, timer.max_s, timer.per_sub_s, timer.per_follow_s], ['Subathon', 5400, 10_800, 90, 7]);

  const shows = text => page.until(want => document.querySelector('#ov-goals .og-value').textContent === want, `the timer to say ${text}`, text);
  await page.run(id => __inside(`(id => document.querySelector('#ov-goals [data-act="tr-pick"][data-id="' + id + '"]')?.click())`)(id), timer.id);
  await shows('1:30:00');
  await page.click('#ov-goals [data-act="tr-edit"][data-what="timer"]');
  await fill(page, { [lasts('start_s')]: '2h' });
  await page.click(SAVE);
  await dialogClosed(page);
  await shows('2:00:00');
});

test('a chat is added, changed and removed, and the others stay as they were', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  const extra = async () => (await app.get('/integrations')).chats.config.extra.map(({ platform, channel, when, who, people }) => [platform, channel, when, who, people.join()]);
  // Looking a channel up asks its platform: not from a test.
  await page.run(() => { __inside('Chats').lookup = async () => {}; __inside('Conn').open('chats'); });
  const type = (field, text) => page.set(`[data-bind="${field}"]`, text);
  const press = (act, more = '') => page.click(`[data-act="${act}"]${more}`);
  const add = async (link, pick) => {
    await press('ch-add', '[data-target="extra"]');
    await type('ch-link', link);
    if (pick) await press('ch-pick', `[data-v="${pick}"]`);
    await press('ch-save');
    await page.until(() => !document.querySelector('.ch-form'), 'the form to close');
  };
  await add('https://kick.com/first');
  await add('second', 'youtube');
  assert.deepEqual(await extra(), [['kick', 'first', 'live', 'off', ''], ['youtube', 'second', 'live', 'off', '']]);

  await press('ch-edit', '[data-i="1"]');
  await press('ch-who', '[data-v="people"]');
  await type('ch-people', '@luna, night_owl');
  await press('ch-save');
  await page.until(() => !document.querySelector('.ch-form'), 'the form to close');
  assert.deepEqual(await extra(), [['kick', 'first', 'live', 'off', ''], ['youtube', 'second', 'live', 'people', 'luna,night_owl']]);

  await press('ch-del', '[data-i="0"]');
  assert.equal((await extra()).length, 2, 'the first press only asks');
  await press('ch-del', '[data-i="0"]');
  await until(async () => (await extra()).length === 1, 'the chat to go');
  assert.deepEqual(await extra(), [['youtube', 'second', 'live', 'people', 'luna,night_owl']]);
});

test('deleting an integration asks first, and Undo brings it back', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  const id = await saveCalled(app, 'Keep me', [{ type: 'wait', params: { ms: '10' } }]);
  const names = async () => (await app.get('/integrations')).integrations.map(integration => integration.name);
  await page.run(() => __inside('load')());
  const fromTheMenu = async () => {
    await page.click(`#ig-root [data-act="menu"][data-id="${id}"]`);
    await page.click(`[data-act="menu-delete"][data-id="${id}"]`);
  };
  await fromTheMenu();
  await page.click('.ic-ask [data-say=""]');
  await page.until(() => !document.querySelector('.ic-ask'), 'the question to go');
  assert.deepEqual(await names(), ['Keep me'], 'Cancel keeps it');

  await fromTheMenu();
  await page.click('.ic-ask [data-say="yes"]');
  await until(async () => (await names()).length === 0, 'it to go');
  await page.until(() => {
    const undo = [...document.querySelectorAll('.ic-toast button')].find(button => button.textContent === 'Undo');
    undo?.click();
    return !!undo;
  }, 'the Undo');
  await until(async () => (await names()).length === 1, 'it to come back');
  await page.until(at => !!__inside('find')(at), 'the page to show it', id);

  // From its editor: no there leaves the editor as it was.
  await page.run(at => __inside('openEditor')(__inside('find')(at)), id);
  await page.click('.ig-modal [data-act="delete"]');
  await page.click('.ic-ask [data-say=""]');
  await page.until(() => !document.querySelector('.ic-ask'), 'the question to go');
  assert.equal(await page.run(() => !!document.querySelector('.ig-modal') && !document.querySelector('.ig-modal').hidden), true, 'the editor is still open');
  await page.click('.ig-modal [data-act="delete"]');
  await page.click('.ic-ask [data-say="yes"]');
  await until(async () => (await names()).length === 0, 'it to go');
});

test('"Chat in OBS" leads to its steps, opened', LIVE, async t => {
  const { page } = await openIntegrations(t);
  // The tab was left on another app's page.
  await page.run(() => { showSubTab('obs', 'streamelements'); __inside('Conn').open('chats'); });
  await page.click('[data-act="ch-obs"]');
  await page.until(() => {
    const box = document.getElementById('chat-dock-url').getBoundingClientRect();
    return box.height > 0 && box.top >= 0 && box.bottom <= innerHeight;
  }, 'the chat address in view');
});

test('a value of your own is named by its label, found, saved and deleted', LIVE, async t => {
  const { app, page } = await openIntegrations(t);
  const kept = async () => (await app.get('/integrations')).values.map(({ name, label, value }) => [name, label, value]);
  const row = '.ig-val.open';
  const names = () => page.run(() => [...document.querySelectorAll('.ig-val-what b')].map(el => el.textContent));
  const add = async (label, value) => {
    await page.click('[data-act="v-add"]');
    await page.set(`${row} [data-bind="v-label"]`, label);
    await page.set(`${row} [data-bind="v-value"]`, value);
  };
  await page.run(() => __inside('Values').open());
  const before = await kept();
  for (const [label, value] of [['!daily gives', '25'], ['Win chance', '40'], ['Greeting', 'hello'], ['Four', '4'], ['Five', '5'], ['Six', '6'], ['Seven', '7']]) await add(label, value);
  await page.click('[data-act="v-save"]');
  await page.until(() => !document.querySelector('.ig-modal') && document.body.innerText.includes('Saved'), 'the save');
  assert.equal((await kept()).length, before.length + 7);
  assert.deepEqual((await kept()).slice(before.length, before.length + 3), [['daily_gives', '!daily gives', '25'], ['win_chance', 'Win chance', '40'], ['greeting', 'Greeting', 'hello']]);

  await page.run(() => __inside('Values').open());
  await page.set('[data-bind="v-find"]', 'HELLO');
  assert.deepEqual(await names(), ['Greeting'], 'found by what it holds');
  await page.click('[data-act="v-more"]');
  await page.set(`${row} [data-bind="v-name"]`, 'win_chance');
  await page.click('[data-act="v-save"]');
  await page.until(() => document.body.innerText.includes('Two values are named win_chance'), 'the refusal');
  assert.equal((await kept()).filter(([name]) => name === 'win_chance').length, 1, 'a name twice is not saved');
  await page.click(`${row} [data-act="v-del"]`);
  await page.click('[data-act="v-save"]');
  await until(async () => !(await kept()).some(([name]) => name === 'greeting'), 'it to go');
  assert.equal((await kept()).length, before.length + 6);
});

/** Save an integration with one web call and these steps, switched on; hands back its id. */
async function saveCalled(app, token, steps, more = {}) {
  const saved = await app.post('/integrations/save', { name: token, enabled: true, handlers: [{ enabled: true, trigger: { type: 'webhook', token }, steps }], ...more });
  assert.ok(saved.ok, saved.error);
  return saved.id;
}

test('another website is told only the pins that are on stream', LIVE, async t => {
  const app = await openApp(t);
  const token = 'a-made-up-token-for-the-pins';
  await saveCalled(app, token, [
    { type: 'pin', params: { text: 'a private note', stream: 'no' } },
    { type: 'pin', params: { text: 'a public note' } },
  ]);
  await app.post(`/hooks/${token}`, {});
  await until(async () => (await app.get('/state')).pins.length === 2, 'the pins');
  /** The words of the pins in the state, read once or as it streams, by a page of `origin`. */
  const pinsFor = async (address, origin) => {
    const given = await app.ask(address, origin && { Origin: origin });
    return JSON.parse(given.replace(/^[^{]*/, '').split('\n')[0]).pins.map(pin => pin.text).sort();
  };
  for (const address of ['/state', '/events']) {
    assert.deepEqual(await pinsFor(address), ['a private note', 'a public note'], `${address}: the dashboard, the dock and tools`);
    for (const site of ['https://site.example', 'http://127.0.0.1:1', 'null']) assert.deepEqual(await pinsFor(address, site), ['a public note'], `${address}: a page of ${site}`);
  }
});

test('a vote goes on through an edit, and leaves the stream when its integration is switched off', LIVE, async t => {
  const app = await openApp(t);
  await app.post('/overlays/ballot', `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="ic-kind" content="chat"><title>Ballot</title>
<link rel="stylesheet" href="/chat-overlay.css"></head><body class="ic-chat"><div class="stage" id="stage" data-chat=""><div class="world" id="world"></div></div>
<script type="application/json" id="ic-look">{"on":{"vote":1}}</script><script src="/chat-overlay.js"></script></body></html>`, 'text/html');
  const overlay = await app.page({ width: 1920, height: 1080 });
  await overlay.goto('/overlay/ballot.html');
  const isUp = () => !$('vote').classList.contains('out');
  const token = 'a-made-up-token-for-the-vote';
  const steps = [{ type: 'vote', params: { question: 'Which agent?', answers: 'Jett, Sova', seconds: '120' } }];
  const id = await saveCalled(app, token, steps);
  await app.post(`/hooks/${token}`, {});
  await overlay.until(isUp, 'the vote on stream');
  assert.match(await overlay.run(() => $('vote').innerText), /Which agent\?[^]*Jett[^]*Sova/);

  await saveCalled(app, token, [{ ...steps[0], params: { ...steps[0].params, seconds: '90' } }], { id, name: 'Agent vote' });
  // Long enough for the page to have heard of it: the feed looks at least this often.
  await new Promise(resolve => setTimeout(resolve, 600));
  assert.ok(await overlay.run(isUp), 'an edit leaves the running vote alone');

  await app.post('/integrations/toggle', { id, enabled: false });
  await overlay.until(() => $('vote').classList.contains('out'), 'the vote to go');
  await app.post('/integrations/toggle', { id, enabled: true });
  await app.post(`/hooks/${token}`, {});
  await overlay.until(isUp, 'a new vote, once it is back on');
});
