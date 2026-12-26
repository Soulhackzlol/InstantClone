// The screens around the dashboard on the real app: the OBS dock, the phone
// deck and the chat overlay editor. Every choice they offer has to change
// what is drawn, and still be there after a restart.
import test from 'node:test';
import assert from 'node:assert/strict';
import { LIVE, openApp } from './browser.mjs';
import { rustList } from './page.mjs';

test('every dock option changes the dock, idle or live, and is kept', LIVE, async t => {
  const app = await openApp(t, { destinations: [{ platform: 'sink' }, { platform: 'twitch', enabled: false }] });
  const dock = await app.page({ width: 420, height: 1400 });
  await dock.goto('/dock');
  await dock.until(() => s && s.destinations.length === 2, 'the first state');
  const report = await dock.run(async () => {
    const paint = applyState;
    const idle = structuredClone(s);
    const live = Object.assign(structuredClone(s), { phase: 'active', ingest_alive: true, buffered_ms: 15_000, armed_delay_ms: 15_000, current_delay_ms: 15_000 });
    Object.assign(live.stats, { bitrate_kbps: 6000 });
    Object.assign(live.destinations[0], { alive: true, bitrate_kbps: 6000 });
    const filling = Object.assign(structuredClone(live), { phase: 'preparing', buffered_ms: 6000 });
    applyState = () => {}; // the app's own states would paint over these
    destPlatforms = { d0: 'twitch', d1: 'kick' };
    // Every layout asks the app for its rows again: they draw what is here, or a late answer would count as no change.
    await fetchProfiles();
    fetchProfiles = async () => renderProfiles();
    fetchServerCfg = async () => {};
    overlayCache = [{ slug: 'mine', name: 'Mine', studio: true }, { slug: 'pill', name: 'Pill' }];
    fetchOverlays = async () => renderOverlays();
    fetchEvents = async () => { eventCache = [{ id: 1, at_ms: 0, text: 'A raid', group: '' }]; renderEvents(); };
    const frame = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    /** What there is to see: every visible element's words, place and colors. */
    const look = () => [...document.querySelectorAll('.wrap, .wrap *')].filter(el => el.checkVisibility()).map(el => {
      const box = el.getBoundingClientRect(), style = getComputedStyle(el);
      const words = [...el.childNodes].filter(node => node.nodeType === 3).map(node => node.data).join('');
      return [words, box.x, box.y, box.width, box.height, style.color, style.backgroundColor, style.backgroundImage, style.borderColor, el.title].join();
    }).join('\n');
    async function looks(layout) {
      applyCfg(layout);
      const all = [];
      for (const state of [idle, live, filling]) { paint(structuredClone(state)); await frame(); all.push(look()); }
      return all.join('\n\n');
    }
    /** One row alone, so nothing else can be what changed. */
    const only = row => {
      const layout = defaultCfg();
      for (const id of ALL) layout.w[id].on = id === row || (row === 'number' && id === 'bar') || (row === 'status' && ['phase', 'source'].includes(id));
      return layout;
    };
    const unseen = [];
    let tried = 0;
    for (const [row, options] of Object.entries(OPTS)) {
      const plain = await looks(only(row));
      for (const option of options) {
        const widget = option.w || row, usual = only(row).w[widget][option.k];
        const values = option.modes ? option.modes.map(([value]) => value) : option.sel || [true, false];
        for (const value of values.filter(other => other !== usual)) {
          const layout = only(row);
          layout.w[widget][option.k] = value;
          tried += 1;
          if (await looks(layout) === plain) unseen.push(`${row}: ${option.label} = ${value}`);
        }
      }
    }
    cfg = defaultCfg();
    for (const [row, options] of Object.entries(OPTS)) for (const option of options) {
      const store = cfg.w[option.w || row];
      store[option.k] = option.modes ? option.modes.at(-1)[0] : option.sel ? option.sel.at(-1) : !store[option.k];
    }
    Object.assign(cfg, { accent: 'pink', density: 'compact' });
    reorder(cfg.order[0], cfg.order.at(-1));
    await persist();
    return { unseen, tried, saved: JSON.stringify(cfg), last: cfg.order.at(-1), first: ROWS[0] };
  });
  // These act on a tap or on another setting, which nothing at rest shows.
  const ON_USE = ['number: Step', 'dest: Confirm tap', 'profiles: Apply on tap', 'overlays: Copy with autohide off', 'activate: Confirm cut'];
  assert.deepEqual(report.unseen.filter(option => !ON_USE.some(name => option.startsWith(name))), []);
  assert.ok(report.tried > 30, `${report.tried} options`);
  assert.equal(report.last, report.first, 'a row can be dragged to the very end');

  await app.restart();
  await dock.run(() => localStorage.clear());
  await dock.goto('/dock');
  await dock.until(want => JSON.stringify(cfg) === want, 'the layout as it was left', report.saved);
});

const TILE_KINDS = ['key', 'toggle', 'scene', 'counter', 'timer', 'goal', 'delay', 'chat', 'alerts', 'mixer'];
const savedDeck = async app => (await app.get('/phone/deck/deck')).deck;
/** Give the app a phone deck with these tabs, each a list of keys, and open it on a phone. */
async function openDeck(app, ...tabs) {
  const { rev } = await app.get('/phone/deck/deck');
  await app.post('/phone/deck/deck', { rev, deck: { tabs: tabs.map((tiles, at) => ({ id: `tab${at}`, name: `Tab ${at + 1}`, icon: 'bolt', tiles })) } });
  const phone = await app.page({ width: 420, height: 900 });
  await phone.goto('/phone/deck');
  await phone.until(id => document.querySelector(`.t[data-id="${id}"]`), 'the deck', tabs[0].at(-1).id);
  return phone;
}
const deckKey = (id, x, y, more) => ({ id, type: 'key', x, y, w: 1, h: 1, label: id, icon: 'bolt', color: 'cyan', ...more });

test('every setting of every phone deck key is saved, and shown when it is opened again', LIVE, async t => {
  const app = await openApp(t);
  let top = 0;
  const tiles = TILE_KINDS.map(type => {
    const h = ['chat', 'mixer', 'alerts', 'goal'].includes(type) ? 2 : 1;
    top += h;
    return { id: type, type, x: 0, y: top - h, w: 4, h, label: type, icon: 'bolt', color: 'cyan' };
  });
  const phone = await openDeck(app, tiles);
  const open = async kind => {
    await phone.goto('/phone/deck');
    await phone.until(id => document.querySelector(`.t[data-id="${id}"]`), 'the deck', kind);
    await phone.click('#edit-btn');
    await phone.run(id => { S.sel = id; openTileSheet(findTile(id)); }, kind);
  };
  /** What the open sheet shows as picked. */
  const shown = () => phone.run(() => {
    const at = selector => document.querySelector(`#sheet ${selector}`);
    const picks = { label: at('#f-label').value };
    for (const [field, group] of [['color', '#f-color'], ['icon', '#f-icon'], ['src', '#f-src']]) if (at(group)) picks[field] = at(`${group} .on`)?.dataset.v;
    for (const group of document.querySelectorAll('#sheet [data-seg]')) picks[group.dataset.seg] = group.querySelector('.on')?.dataset.v;
    for (const field of ['hold', 'hidecmd']) if (at(`#f-${field}`)) picks[field] = at(`#f-${field}`).classList.contains('on');
    return picks;
  });
  for (const kind of TILE_KINDS) {
    await t.test(kind, async () => {
      await open(kind);
      const was = await shown();
      await phone.run(name => {
        const all = selector => [...document.querySelectorAll(`#sheet ${selector}`)];
        const type = (field, value, event) => { field.value = value; field.dispatchEvent(new Event(event, { bubbles: true })); };
        type(document.querySelector('#f-label'), `My ${name}`, 'input');
        for (const group of all('[data-seg], #f-color, #f-icon')) [...group.querySelectorAll('button:not(.on)')].at(-1).click();
        for (const box of all('#f-hold, #f-hidecmd')) box.click();
        for (const field of all('#f-new-counter')) type(field, 'deaths', 'change');
      }, kind);
      const picked = await shown();
      for (const field of Object.keys(was)) if (!(field === 'src' && kind !== 'counter')) assert.notEqual(picked[field], was[field], `${field} took the change`);
      await phone.click('#sheet .ic-btn-primary[data-close]');
      await phone.click('#edit-btn');
      await phone.until(() => saving === null, 'the save');
      const saved = (await savedDeck(app)).tabs[0].tiles.find(tile => tile.id === kind);
      for (const [field, value] of Object.entries(picked)) if (value !== undefined) assert.equal(saved[field], value, `${field} in the saved deck`);
      await open(kind);
      assert.deepEqual(await shown(), kind === 'counter' ? { ...picked, src: 'deaths' } : picked);
    });
  }
});

test('the phone deck undoes and redoes, and saves where that leaves it', LIVE, async t => {
  const app = await openApp(t);
  const phone = await openDeck(app, ['one', 'two', 'three'].map((id, x) => deckKey(id, x, 0)));
  await phone.click('#edit-btn');
  const left = () => phone.run(() => S.deck.tabs[0].tiles.map(tile => tile.id).sort());
  await phone.run(() => removeTile('one'));
  await phone.run(() => removeTile('two'));
  assert.deepEqual(await left(), ['three']);
  await phone.click('#undo-btn');
  await phone.click('#undo-btn');
  assert.deepEqual(await left(), ['one', 'three', 'two']);
  await phone.click('#redo-btn');
  await phone.click('#edit-btn');
  await phone.until(() => saving === null, 'the save');
  assert.deepEqual((await savedDeck(app)).tabs[0].tiles.map(tile => tile.id).sort(), ['three', 'two']);
});

test('a phone deck key goes where it is dragged, and the ones it lands on make room', LIVE, async t => {
  const app = await openApp(t);
  const phone = await openDeck(app, [deckKey('left', 0, 0), deckKey('right', 1, 0), deckKey('wide', 0, 1, { w: 4 })], [deckKey('there', 0, 0)]);
  await phone.click('#edit-btn');
  const cell = await phone.run(() => ({ x: cellW + GAP, y: cellH + GAP }));
  const spots = () => phone.run(() => S.deck.tabs.map(tab => tab.tiles.map(tile => `${tile.id} ${tile.x},${tile.y}`).sort()));
  const start = [['left 0,0', 'right 1,0', 'wide 0,1'], ['there 0,0']];
  assert.deepEqual(await spots(), start);

  await phone.drag('.t[data-id="left"]', { x: cell.x, y: 0 });
  assert.deepEqual(await spots(), [['left 1,0', 'right 0,0', 'wide 0,1'], ['there 0,0']], 'on another key: the two swap');
  await phone.click('#undo-btn');
  assert.deepEqual(await spots(), start, 'undone');

  await phone.drag('.t[data-id="wide"]', { x: 0, y: -cell.y });
  assert.deepEqual(await spots(), [['left 0,1', 'right 1,1', 'wide 0,0'], ['there 0,0']], 'a wide one on two: both go below it');
  await phone.drag('.t[data-id="left"]', { x: 2 * cell.x, y: 0 });
  assert.deepEqual(await spots(), [['left 2,1', 'right 1,1', 'wide 0,0'], ['there 0,0']], 'on an empty spot: only it moves');

  const toTab = await phone.run(() => {
    const middle = el => { const box = el.getBoundingClientRect(); return [box.x + box.width / 2, box.y + box.height / 2]; };
    const [from, to] = [document.querySelector('.t[data-id="right"]'), document.querySelector('#tabbar [data-tab="1"]')].map(middle);
    return { x: to[0] - from[0], y: to[1] - from[1] };
  });
  await phone.drag('.t[data-id="right"]', toTab);
  await phone.click('#edit-btn');
  await phone.until(() => saving === null, 'the save');
  const saved = (await savedDeck(app)).tabs.map(tab => tab.tiles.map(tile => tile.id).sort());
  assert.deepEqual(saved, [['left', 'wide'], ['right', 'there']], 'on another tab: it goes there, and the app keeps it');
});

test('a phone deck key runs when tapped, and a hold key only once it is held', LIVE, async t => {
  const phone = await openDeck(await openApp(t), [deckKey('arm', 0, 0, { w: 2, act: 'on' }), deckKey('cut', 2, 0, { w: 2, act: 'cut', hold: true })]);
  await phone.until(() => S.feed.phase, 'the first news');
  await phone.run(() => {
    window.pressed = [];
    call = async (method, address, body) => { if (address === '/press') pressed.push(body.tile); return { ok: true, data: {} }; };
  });
  const pressed = () => phone.run(() => pressed);
  const says = words => phone.until(text => document.body.innerText.includes(text), words, words);

  await phone.click('.t[data-id="cut"]');
  await says('Hold Cut now until it fills.');
  assert.deepEqual(await pressed(), [], 'a tap on a hold key only explains it');
  await phone.click('.t[data-id="cut"]', { heldMs: await phone.run(() => HOLD_MS + 300) });
  assert.deepEqual(await pressed(), ['cut'], 'held: once');
  await phone.click('.t[data-id="arm"]');
  assert.deepEqual(await pressed(), ['cut', 'arm']);
  await phone.drag('.t[data-id="arm"]', { x: 0, y: 200 });
  assert.deepEqual(await pressed(), ['cut', 'arm'], 'a finger that slides off runs nothing');
  await phone.run(() => { S.feed = { ...S.feed, phase: 'active' }; });
  await phone.click('.t[data-id="arm"]');
  await says('Already on.');
  assert.deepEqual(await pressed(), ['cut', 'arm']);
});

const CHAT_OVERLAY = `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="ic-kind" content="chat"><title>Mine</title>
<link rel="stylesheet" href="/chat-overlay.css"></head><body class="ic-chat"><div class="stage" id="stage" data-chat=""><div class="world" id="world"></div></div>
<script type="application/json" id="ic-look">{}</script><script src="/chat-overlay.js"></script></body></html>`;

/** A dashboard of its own with the chat editor open on `slug`. The editor is a page inside it, like the previews (`?show`): `run` and `until` work there. */
async function openEditor(app, slug) {
  const dashboard = await app.page();
  await dashboard.goto('/');
  await dashboard.until(() => dashboardShown, 'the dashboard');
  await dashboard.run(name => { showTab('overlay'); showSubTab('overlay', 'chat'); ChatPage.open(name); }, slug);
  await dashboard.until(() => {
    window.editor = [...document.querySelectorAll('iframe')].map(frame => frame.contentWindow).find(({ location }) => location.pathname === '/chat-editor' && !location.search.includes('show='));
    return editor.document.body.classList.contains('ready');
  }, 'the editor');
  const inside = (code, given) => editor.eval(`(${code})(...${given})`);
  return {
    run: (work, ...args) => dashboard.run(inside, String(work), JSON.stringify(args)),
    until: (work, what, ...args) => dashboard.until(inside, what, String(work), JSON.stringify(args)),
  };
}

test('the chat dock follows the newest message, and holds still while someone reads, picks or selects', LIVE, async t => {
  const app = await openApp(t);
  const dock = await app.page({ width: 380, height: 500 });
  await dock.goto('/chat');
  await dock.until(() => !!document.querySelector('.empty'), 'the first frame');
  await dock.run(() => {
    let id = 0;
    window.posted = [];
    window.fetch = async (address, asked) => { posted.push([address, asked.body]); return { json: async () => ({ ok: true, shown: true }) }; };
    window.frame = more => takeFrame({ run, twitch: true, chats: [], lines: [], removed: [], ...more });
    window.says = count => frame({ lines: Array.from({ length: count }, () => ({ id: ++id, platform: 'twitch', user: 'nat', role: '', text: `message ${id}`, tags: [] })) });
    window.atNewest = () => list.scrollTop + list.clientHeight >= list.scrollHeight - 2;
  });
  const bar = () => dock.run(() => $('more').hidden ? '' : $('more').textContent);
  await dock.run(() => says(60));
  assert.ok(await dock.run(() => atNewest()));

  // Scrolled up to read: nothing moves, and the way back counts what came.
  const top = await dock.run(() => { list.scrollTop -= 200; return list.scrollTop; });
  await dock.until(() => isPaused(), 'the pause');
  assert.equal(await bar(), 'Chat paused');
  await dock.run(() => says(3));
  assert.deepEqual([await dock.run(() => list.scrollTop), await bar()], [top, '3 new messages']);
  await dock.click('#more');
  await dock.until(() => atNewest() && !isPaused(), 'the newest message again');

  // A line's button is open: it stays under the pointer until it is used.
  await dock.click('.cm:last-child');
  const button = () => dock.run(() => Math.round(document.querySelector('.cm-put').getBoundingClientRect().top));
  const was = await button();
  await dock.run(() => says(5));
  assert.equal(await button(), was, 'new messages leave the button where it is');
  await dock.click('#list .cm-put');
  assert.deepEqual(await dock.run(() => posted.at(-1)), ['/dock/chat/feature', 'id=63']);
  await dock.until(() => atNewest(), 'the list to go on by itself');

  // On stream: said over the list, with the way to take it off.
  await dock.run(() => frame({ featured: { id: 63, user: 'nat', text: 'message 63', ends_at_ms: Date.now() + 20_000 } }));
  await dock.until(() => $('air').classList.contains('on') && !$('air').inert, 'the bar');
  await dock.click('#air-off');
  assert.deepEqual(await dock.run(() => posted.at(-1)), ['/dock/chat/feature', 'id=0']);
  await dock.run(() => frame({ featured: null }));
  assert.equal(await dock.run(() => $('air').classList.contains('on')), false);
});

test('the message on stream is taken off from the phone', LIVE, async t => {
  const app = await openApp(t);
  const phone = await openDeck(app, [{ id: 'talk', type: 'chat', x: 0, y: 0, w: 4, h: 4, label: 'Chat', icon: 'chat', color: 'cyan' }]);
  await phone.until(() => S.feed, 'the feed');
  await phone.run(() => {
    window.sent = [];
    call = async (method, address, body) => { sent.push([address, body]); return { ok: true, data: { shown: true } }; };
    closeFeed();
    clearInterval(tick);
    S.feed = { ...S.feed, panels: { ...S.feed.panels, chat: { signed_in: true, featured: { id: 7, user: 'nat', text: 'hello' } } } };
    renderLive();
  });
  await phone.click('.pn-air [data-act="off-air"]');
  assert.deepEqual(await phone.run(() => sent), [['/feature', { id: 0 }]]);
});

test('every choice in the chat editor changes the look, and the file keeps it', LIVE, async t => {
  const app = await openApp(t);
  await app.post('/overlays/mine', CHAT_OVERLAY, 'text/html');
  const editor = await openEditor(app, 'mine');
  const report = await editor.run(async () => {
    const nap = ms => new Promise(resolve => setTimeout(resolve, ms));
    const MARKS = ['set', 'flip', 'key', 'color', 'plat', 'ev', 'each'];
    const dead = [], lost = [];
    let tried = 0;
    const start = JSON.stringify(S);
    for (const section of [...document.querySelectorAll('#menu [data-go]')].map(button => button.dataset.go)) {
      const show = async () => { document.querySelector(`#menu [data-go="${section}"]`).click(); await until(() => !pop.hidden && controls().length); };
      const controls = () => [...pop.querySelectorAll(MARKS.map(mark => `.page:not(.was) [data-${mark}]`).join())];
      const until = async check => { for (let i = 0; i < 60 && !check(); i++) await nap(20); };
      const nameOf = el => MARKS.filter(mark => el.dataset[mark] !== undefined).map(mark => `${mark} ${el.dataset[mark]}`).join();
      S = readSaved(JSON.parse(start)); render(); sync();
      await show();
      const done = new Set();
      for (;;) {
        if (pop.hidden) await show();
        const el = controls().find(control => !done.has(nameOf(control)));
        if (!el) break;
        const name = `${section}: ${nameOf(el)}`, was = JSON.stringify(S);
        done.add(nameOf(el));
        const chosen = el.classList.contains('on') || el.getAttribute('aria-pressed') === 'true' || el.getAttribute('aria-checked') === 'true';
        if (el.matches('input[type=range]')) el.value = +el.value === +el.max ? el.min : el.max;
        else if (el.matches('input')) el.value = '#12ab34';
        if (el.matches('input')) for (const type of ['input', 'change']) el.dispatchEvent(new Event(type, { bubbles: true })); else el.click();
        const now = JSON.stringify(S);
        tried += 1;
        if (now === was && !chosen) dead.push(name);
        // The look as the overlay's file would hand it back.
        if (JSON.stringify(readSaved(JSON.parse(now))) !== now) lost.push(name);
        await nap(5);
      }
    }
    return { dead, lost, tried };
  });
  assert.deepEqual(report.dead, [], 'choices that change nothing');
  assert.deepEqual(report.lost, [], 'choices the file does not keep');
  assert.ok(report.tried > 80, `${report.tried} choices`);
});

test('two windows on one chat overlay keep each other\'s styles and name, and neither loses its steps back', LIVE, async t => {
  const app = await openApp(t);
  await app.post('/overlays/shared', CHAT_OVERLAY, 'text/html');
  const [one, two] = await Promise.all([openEditor(app, 'shared'), openEditor(app, 'shared')]);
  const inFile = async () => {
    const page = await (await app.ask('/overlay/shared.html?look=1')).toString();
    return { name: page.match(/<title>([^<]*)/)[1], ...JSON.parse(page.match(/id="ic-look">([^<]*)/)[1]) };
  };
  const styles = editor => editor.run(() => S.mine.map(style => style.name));
  // The second has a change it has not saved.
  const side = await two.run(() => { const was = S.side; change({ side: was === 'left' ? 'right' : 'left' }); return { was, now: S.side }; });

  // The first keeps its look as a style, then takes back what it did before: the style is no step.
  await one.run(() => { change({ max: 3 }); keepLook(); document.activeElement.blur(); });
  await two.until(() => S.mine.length === 1, 'the style in the other window');
  await one.run(() => { step(-1); step(-1); });
  assert.equal(await one.run(() => S.max === 3), false, 'its look went back');
  assert.equal((await styles(one)).length, 1, 'and its style stayed');
  await one.run(() => { $('name').textContent = 'Shared chat'; rename(); return save(); });
  await two.until(() => doc.name === 'Shared chat', 'the new name in the other window');

  assert.equal(await two.run(() => S.side), side.now, 'the unsaved change is still there');
  await two.run(() => step(-1));
  assert.deepEqual([await two.run(() => S.side), (await styles(two)).length], [side.was, 1], 'taken back, with the style left alone');
  await two.run(() => { step(1); return save(); });
  const { name, side: saved, mine } = await inFile();
  assert.deepEqual([name, saved, mine.length], ['Shared chat', side.now, 1]);
});

test('two chat overlays made at once are two files', LIVE, async t => {
  const app = await openApp(t);
  await app.post('/overlays/any', CHAT_OVERLAY, 'text/html');
  const [one, two] = await Promise.all([openEditor(app, 'any'), openEditor(app, 'any')]);
  const before = (await app.get('/overlays')).length;
  for (const editor of [one, two]) await editor.run(() => { takeUp('', 'Twin chat', readSaved({})); draft = false; });
  for (const editor of [one, two]) assert.ok(await editor.run(() => save()));
  const [first, second] = [await one.run(() => doc.slug), await two.run(() => doc.slug)];
  assert.notEqual(first, second);
  assert.equal((await app.get('/overlays')).length, before + 2);
});

test('the chat overlay shows only the messages it is set to', LIVE, async t => {
  const app = await openApp(t);
  await app.post('/overlays/filters', CHAT_OVERLAY, 'text/html');
  const overlay = await app.page({ width: 1920, height: 1080 });
  await overlay.goto('/overlay/filters.html');
  const said = { p: 'twitch', b: '', t: 'hello there' };
  for (const [why, look, message, shows] of [
    ['anyone, everyone may show', {}, {}, true],
    ['its platform is switched off', { off: { twitch: 1 } }, {}, false],
    ['another platform is switched off', { off: { kick: 1 } }, {}, true],
    ['one channel of yours is left out, from it', { off: { 'twitch:second': 1 } }, { ch: 'second' }, false],
    ['one channel of yours is left out, from the logged-in one', { off: { 'twitch:second': 1 } }, {}, true],
    ['the logged-in channel is left out', { off: { 'twitch:': 1 } }, {}, false],
    ['the logged-in channel is left out, from the other', { off: { 'twitch:': 1 } }, { ch: 'second' }, true],
    ['all of Twitch is left out, from a second channel', { off: { twitch: 1 } }, { ch: 'second' }, false],
    ['another channel, nobody added it here', {}, { via: 'luna' }, false],
    ['another channel this overlay was given', { also: { 'twitch:luna': 1 } }, { via: 'luna' }, true],
    ['another channel, with one of the same name given on Kick', { also: { 'kick:luna': 1 } }, { via: 'luna' }, false],
    ['only another channel, from your own chat', { off: { twitch: 1 }, also: { 'twitch:luna': 1 } }, {}, false],
    ['only another channel, from that one', { off: { twitch: 1 }, also: { 'twitch:luna': 1 } }, { via: 'luna' }, true],
    ['subscribers and up, from nobody in particular', { from: 'subs' }, {}, false],
    ['subscribers and up, from one', { from: 'subs' }, { b: 'sub' }, true],
    ['VIPs and up, from a subscriber', { from: 'vips' }, { b: 'sub' }, false],
    ['VIPs and up, from a VIP', { from: 'vips' }, { b: 'vip' }, true],
    ['VIPs and up, from a mod', { from: 'vips' }, { b: 'mod' }, true],
    ['VIPs and up, from the streamer', { from: 'vips' }, { b: 'broadcaster' }, true],
    ['a word that never shows, in any case', { never: ['THERE'] }, {}, false],
    ['a word that never shows, said by a mod', { never: ['there'] }, { b: 'mod' }, false],
    ['an event, with only VIPs and up in chat', { from: 'vips', ev: { sub: 1 } }, { ev: 'sub' }, true],
    ['an event of a kind switched off', { ev: { sub: 0 } }, { ev: 'sub', b: 'mod' }, false],
  ]) {
    const got = await overlay.run((own, line) => { S = readSaved(own); return allowed(line); }, look, { ...said, ...message });
    assert.equal(got, shows, why);
  }
});

/** An overlay page fed by hand: `feed({ lines: [...] })` is what InstantClone would send it. */
async function handFed(app, slug, look, more) {
  await app.post(`/overlays/${slug}`, CHAT_OVERLAY.replace('>{}<', `>${JSON.stringify(look)}<`), 'text/html');
  const overlay = await app.page({ width: 1920, height: 1080, ...more });
  await overlay.goto(`/overlay/${slug}.html`);
  await overlay.run(() => {
    window.EventSource = class { constructor() { window.source = this; } close() {} };
    goLive();
    let sent = 0;
    window.feed = news => source.onmessage({ data: JSON.stringify({ now: Date.now(), saves: 1, lines: [], removed: [], ...news }), lastEventId: ++sent });
    window.says = (id, at_ms, more) => ({ id, at_ms, platform: 'twitch', user: `viewer${id}`, role: '', text: `message ${id}`, tags: [], ...more });
    window.seen = [];
    const note = () => { for (const { l } of visible()) if (seen.at(-1) !== l.id && !seen.includes(l.id)) seen.push(l.id); };
    new MutationObserver(note).observe(chat, { childList: true });
  });
  return overlay;
}

test('in a fast chat that waits for mods, a deleted message never shows and the others keep their order', LIVE, async t => {
  const overlay = await handFed(await openApp(t), 'waiting', { hold: 1, deleted: 'vanish' });
  const ALL = 150, DELETED = 146;
  const { early, seen } = await overlay.run(async (all, deleted) => {
    // 30 a second for the last 5: most of them still wait.
    const now = Date.now();
    feed({ lines: Array.from({ length: all }, (_, i) => says(i + 1, now - (all - i - 1) * 33)) });
    const early = seen.slice();
    feed({ removed: [deleted] });
    await new Promise(resolve => setTimeout(resolve, 5000));
    return { early, seen };
  }, ALL, DELETED);
  assert.ok(early.every(id => id <= 30), `shown before a mod could look: ${early}`);
  assert.ok(!seen.includes(DELETED), 'the deleted one');
  assert.ok(seen.includes(DELETED - 1) && seen.includes(ALL), `the ones around it: ${seen}`);
  assert.deepEqual(seen, [...seen].sort((a, b) => a - b));
  // Those waiting longest are not dropped for the newest 60.
  assert.ok(seen.some(id => id > 30 && id < ALL - 60), `the older ones that waited: ${seen}`);
});

test('the ticker picks up again after a quiet while', LIVE, async t => {
  const overlay = await handFed(await openApp(t), 'ticker', { flow: 'ticker' });
  await overlay.run(() => feed({}));
  await overlay.run(() => new Promise(resolve => setTimeout(resolve, 700)));
  await overlay.run(() => feed({ lines: [says(1, Date.now())] }));
  await overlay.until(() => [...chat.children].some(d => !d.hidden && d._tick?.playState === 'running'), 'the message to cross');
  // Gone from the picture, and one more comes.
  await overlay.run(() => { for (const d of [...chat.children]) d._tick.finish(); });
  await overlay.until(() => !chat.firstChild, 'the ticker to be empty');
  await overlay.run(() => new Promise(resolve => setTimeout(resolve, 400)));
  await overlay.run(() => feed({ lines: [says(2, Date.now())] }));
  await overlay.until(() => [...chat.children].some(d => d.l.id === 2 && d._tick?.playState === 'running'), 'the next one to cross');
});

test('every way an emoji can be thrown puts it on the picture', LIVE, async t => {
  const overlay = await handFed(await openApp(t), 'emoji', {}, { motion: true });
  const drawn = await overlay.run(ways => ways.map(how => {
    $('fly').replaceChildren();
    react('X', { x: 900, y: 900 }, how);
    return [how, $('fly').textContent.includes('X') && $('fly').getAnimations({ subtree: true }).length > 0];
  }), rustList('src/integrations/chat_look.rs', 'WAYS'));
  assert.ok(drawn.length > 4);
  assert.deepEqual(drawn.filter(([, there]) => !there), []);
});

test('a long message over a seat stays on the picture', LIVE, async t => {
  const overlay = await handFed(await openApp(t), 'seats', { flow: 'seats' });
  await overlay.run(() => feed({}));
  await overlay.run(() => feed({ lines: [says(1, Date.now(), { user: 'a_name_as_long_as_twitch_lets', text: 'word after word '.repeat(31) })] }));
  await overlay.until(() => visible().some(d => !d.classList.contains('mute') && d.getAnimations({ subtree: true }).every(a => a.playState !== 'running' || a.effect.getTiming().iterations === Infinity)), 'the bubble');
  const box = await overlay.run(() => { const { left, top, right, bottom } = visible()[0].querySelector('.tx').getBoundingClientRect(); return { left, top, right, bottom }; });
  assert.ok(box.left >= 0 && box.top >= 0 && box.right <= 1920 && box.bottom <= 1080, JSON.stringify(box));
});

test('a look of its own lands on the messages it is for, readable, and comes off again', LIVE, async t => {
  const app = await openApp(t);
  await app.post('/overlays/looks', CHAT_OVERLAY, 'text/html');
  const overlay = await app.page({ width: 1920, height: 1080 });
  await overlay.goto('/overlay/looks.html');
  const [PURPLE, WHITE] = ['91 44 160', '240 240 240'];
  const only = {
    twitch: { col: PURPLE }, mod: { ink: '#ffee00' }, vip: { fx: 'bar', bside: 'right' }, sub: { fx: 'tag', tags: 'round' },
    reply: { col: WHITE }, broadcaster: { s: 68 },
  };
  /** What sets a message apart from the others in the chat, drawn with `look`. */
  const drawn = (look, more) => overlay.run((own, said) => {
    S = readSaved(own);
    const line = lineEl(lineFrom({ id: 1, at_ms: 0, platform: 'kick', user: 'luna', role: '', text: 'hello', tags: [], ...said }));
    chat.replaceChildren(line);
    const apart = () => {
      dress(chat, S);
      const has = name => line.classList.contains(name);
      return {
        ground: line.style.getPropertyValue('--bgc'), words: line.style.getPropertyValue('--ink'), size: line.style.getPropertyValue('--z'),
        edge: ['fx-bar', 'at-left', 'at-right', 'fx-tag', 'as-round', 'as-square'].filter(has).join(' '), pale: has('pale'),
      };
    };
    const seen = apart();
    S = readSaved({});
    return { seen, after: apart() };
  }, look, more);
  const plain = { ground: '', words: '', size: '', edge: '', pale: false };
  for (const [why, said, want] of [
    ['someone no look is for', {}, {}],
    ['a platform', { platform: 'twitch' }, { ground: PURPLE, words: '#ffffff' }],
    ['a role', { role: 'mod' }, { words: '#ffee00' }],
    ['a role and a platform: each brings what it sets', { platform: 'twitch', role: 'mod' }, { ground: PURPLE, words: '#ffee00' }],
    ['an edge, on the side picked', { role: 'vip' }, { edge: 'fx-bar at-right' }],
    ['a name tag, in the shape picked', { role: 'sub' }, { edge: 'fx-tag as-round' }],
    ['twice the size', { role: 'broadcaster' }, { size: '2' }],
    ['a pale ground turns white words dark', { reply_to: 'nightowl' }, { ground: WHITE, words: '#10131a', pale: true }],
  ]) {
    const { seen, after } = await drawn({ only }, said);
    assert.deepEqual(seen, { ...plain, ...want }, why);
    assert.deepEqual(after, plain, `${why}: gone with the look`);
  }
  const first = await drawn({ only: { ...only, mod: { col: WHITE } }, order: ['platform', 'mod'] }, { platform: 'twitch', role: 'mod' });
  assert.equal(first.seen.ground, PURPLE, 'of two that set the same, the one put first wins');
});

test('the featured message and the vote stay on the picture, clear of a chat across it', LIVE, async t => {
  const app = await openApp(t);
  await app.post('/overlays/cards', CHAT_OVERLAY, 'text/html');
  const overlay = await app.page({ width: 1920, height: 1080 });
  await overlay.goto('/overlay/cards.html');
  /** Each card's edges on the 1920 by 1080 picture, for a look and where its cards were put. */
  const placed = (look, spots) => overlay.run((own, at) => {
    S = readSaved(own);
    for (const [id, spot] of Object.entries(at)) S.pos[placeOf(id)] = spot;
    for (const id of ['feature', 'vote']) { $(id).classList.remove('out'); $(id).style.width = '600px'; $(id).style.height = '180px'; }
    drawWorld();
    chat.style.height = '120px';
    placeCards();
    // Cards glide into place: this is about where they end up.
    for (const id of ['feature', 'vote']) $(id).getAnimations().forEach(glide => glide.finish());
    const edges = el => { const { left, top, right, bottom } = el.getBoundingClientRect(); return { left, top, right, bottom }; };
    return { feature: edges($('feature')), vote: edges($('vote')), chat: edges(chat) };
  }, look, spots);
  const onPicture = ({ left, top, right, bottom }) => left >= 0 && top >= 0 && right <= 1920 && bottom <= 1080;
  for (const zoom of [1, 1.5]) {
    const { feature, vote } = await placed({}, { feature: [1900, 1060, 600, zoom], vote: [1700, 1000, 600, zoom] });
    assert.ok(onPicture(feature), `the featured message at ${zoom}: ${JSON.stringify(feature)}`);
    assert.ok(onPicture(vote), `the vote at ${zoom}: ${JSON.stringify(vote)}`);
  }
  const free = await placed({}, { feature: [300, 400, 600, 1], vote: [40, 40, 600, 1] });
  assert.deepEqual([free.feature.left, free.feature.top], [300, 400], 'with room, a card stays where it was put');
  const { chat } = await placed({}, { chat: [100, 200, 500, 1] });
  assert.deepEqual([chat.left, chat.right, chat.bottom], [100, 600, 960], 'the chat stands on the foot of its box');
  for (const [where, y] of [['low', 300], ['at the top', -700]]) {
    const { feature, chat } = await placed({ flow: 'ticker' }, { chat: [0, y, 1920, 1], feature: [300, y + 640, 600, 1] });
    assert.ok(feature.bottom <= chat.top || feature.top >= chat.bottom, `a chat across the picture, ${where}: ${JSON.stringify({ feature, chat })}`);
    assert.ok(onPicture(feature), `and still on the picture: ${JSON.stringify(feature)}`);
  }
});
