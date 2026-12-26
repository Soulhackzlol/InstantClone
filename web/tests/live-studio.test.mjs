// The Overlay Studio on the real app: every property of every layer has to
// reach the file OBS opens, and a saved overlay keeps its address.
import test from 'node:test';
import assert from 'node:assert/strict';
import { LIVE, openApp } from './browser.mjs';

/** Studios open at once: the sweep below takes a minute in one. */
const STUDIOS = 4;

async function openStudio(app) {
  const page = await app.page({ width: 1500 });
  await page.goto('/');
  await page.until(() => dashboardShown, 'the dashboard');
  await page.run(() => { showTab('overlay'); showSubTab('overlay', 'custom'); });
  await page.run(installStudio);
  return page;
}

/** Puts `addLayer(purpose, kind)` and `sweepLayer()` in the page. */
function installStudio() {
  // The Studio bakes the design it holds after each change: that is the
  // design, and the file, a test compares.
  const bake = ICOverlay.bake;
  let design = null, baked = () => {};
  ICOverlay.bake = doc => {
    if (doc?.widgets && !doc.preset_thumb) { design = doc; baked(); }
    return bake(doc);
  };
  const nextBake = () => new Promise(resolve => { const late = setTimeout(resolve, 400); baked = () => { clearTimeout(late); resolve(); }; });
  /** The published file, without the design stored in it for the Studio. */
  const file = () => bake(design).replace(/<!--ic-doc:[^]*?-->/, '');
  window.addLayer = async (purpose, kind) => {
    Studio.newOverlay(purpose);
    document.querySelector('#st-left-tabs [data-stleft="add"]').click();
    const { label } = ICOverlay.KINDS.find(known => known.key === kind);
    const offer = [...document.querySelectorAll('#st-left-body .st-item')].find(item => item.querySelector('.st-item-l').textContent === label);
    if (!offer) return false;
    const done = nextBake();
    offer.click();
    await done;
    document.querySelector('#st-states [data-state="active"]')?.click();
    return true;
  };
  // Used, these hide what the other properties do: put back once tried.
  const HIDES = /^(toggleVis|setAlways)$/;
  // Buttons that act on the layer rather than set one of its properties.
  const ACTS = /^(deletePicked|duplicatePicked|uploadImage|leftTab|applyAnimAll|resetCard|applyColorAll|copyLookAll|visAll|visOnly|align|setName|animDel|insertVar|swatch)$/;
  const nameOf = el => `${el.dataset.st} ${el.dataset.stArgs || ''}${el.type === 'color' ? ' picker' : ''}`;
  const PICTURE = 'data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22/%3E';
  function use(el) {
    const name = nameOf(el);
    if (el.tagName === 'SELECT') el.value = [...el.options].filter(option => option.value !== el.value).at(-1).value;
    else if (el.type === 'checkbox') el.checked = !el.checked;
    else if (el.type === 'color') el.value = '#12ab34';
    else if (el.type === 'range') el.value = +el.value < (+el.min + +el.max) / 2 ? el.max : el.min;
    else if (el.type === 'number') el.value = (+el.value || 0) + 7;
    else if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') el.value = el.closest('.st-color') ? '#3412ab' : /src/.test(name) ? PICTURE : 'Zz {{delay}}';
    else { el.click(); return; }
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }
  window.sweepLayer = async () => {
    const seen = new Set(), dead = [], unpublished = [];
    const next = () => [...document.querySelectorAll('#st-props [data-st]')].find(el =>
      !ACTS.test(el.dataset.st) && !el.disabled && !seen.has(nameOf(el)) && !(el.tagName === 'SELECT' && el.options.length < 2));
    const tried = async el => { const done = nextBake(); use(el); await done; return { said: JSON.stringify(design), published: file() }; };
    let was = { said: JSON.stringify(design), published: file() };
    for (let el = next(); el; el = next()) {
      const name = nameOf(el), chosen = el.classList.contains('on') || el.getAttribute('aria-pressed') === 'true';
      seen.add(name);
      if (chosen) continue;
      let now = await tried(el);
      if (now.said === was.said) dead.push(name);
      else if (now.published === was.published) unpublished.push(name);
      if (HIDES.test(el.dataset.st)) now = await tried([...document.querySelectorAll('#st-props [data-st]')].find(again => nameOf(again) === name));
      was = now;
    }
    return { tried: seen.size, dead, unpublished };
  };
}

test('every property of every layer reaches the file OBS opens', { ...LIVE, concurrency: STUDIOS }, async t => {
  const app = await openApp(t);
  const pages = await Promise.all(Array.from({ length: STUDIOS }, () => openStudio(app)));
  const kinds = await pages[0].run(() => ICOverlay.KINDS.map(kind => kind.key));
  const sweep = async (page, kind) => {
    const purpose = await page.run(async key => {
      for (const offered of ['custom', 'delay', 'alerts']) if (await addLayer(offered, key)) return offered;
      return '';
    }, kind);
    assert.ok(purpose, 'a kind of overlay offers it');
    const { tried, dead, unpublished } = await page.run(() => sweepLayer());
    assert.ok(tried > 5, `${tried} properties`);
    assert.deepEqual(dead, [], 'properties that change nothing');
    assert.deepEqual(unpublished, [], 'properties the published file leaves out');
  };
  await Promise.all(pages.map(async page => {
    for (let kind = kinds.shift(); kind; kind = kinds.shift()) await t.test(kind, () => sweep(page, kind));
  }));
});

test('a renamed overlay keeps the address OBS has, and an import is a new one', LIVE, async t => {
  const app = await openApp(t);
  const page = await openStudio(app);
  const listed = async () => (await app.get('/overlays')).map(({ slug, name }) => [slug, name]);
  const save = async () => {
    await page.click('#st-save');
    await page.until(() => !Studio.isDirty(), 'the save');
  };
  const choose = action => page.run(wanted => {
    [...document.querySelectorAll('[data-st="menu"]')].find(item => item.dataset.stArgs === JSON.stringify([wanted])).click();
  }, action);
  await page.run(() => addLayer('custom', 'Text'));
  await page.set('#st-name', 'First name');
  await save();
  page.answer = 'Second name';
  await choose('rename');
  await page.until(() => $('st-name').value === 'Second name', 'the new name');
  assert.deepEqual((await listed()).filter(([, name]) => /name/.test(name)), [['first-name', 'Second name']]);
  assert.equal(await app.status('/overlay/first-name.html'), 200);

  // An export, picked in the file chooser: as it came out, then with a layer missing its place.
  const design = await page.run(() => new Promise(resolve => {
    URL.createObjectURL = file => { file.text().then(resolve); return '#'; };
    [...document.querySelectorAll('[data-st="menu"]')].find(item => item.dataset.stArgs === '["export"]').click();
  }));
  const pick = async exported => {
    await page.run(text => {
      HTMLInputElement.prototype.click = function choose() {
        const files = new DataTransfer();
        files.items.add(new File([text], 'design.json'));
        this.files = files.files;
        this.dispatchEvent(new Event('change'));
      };
    }, JSON.stringify(exported));
    await choose('import');
  };
  await pick({ ...JSON.parse(design), name: 'From a friend' });
  await page.until(() => $('st-name').value === 'From a friend' && Studio.isDirty(), 'the import, not saved yet');
  await save();
  const names = (await listed()).map(([, name]) => name);
  assert.ok(names.includes('From a friend') && names.includes('Second name'), names.join());

  await pick({ name: 'Broken', widgets: [{ kind: 'Text' }] });
  await page.until(() => /Not a valid overlay/.test(document.body.innerText), 'the refusal');
  assert.deepEqual(await page.run(() => [$('st-name').value, Studio.isDirty()]), ['From a friend', false], 'the open overlay stays');
});

test('a layer goes where it is dragged, copies, and undoes', LIVE, async t => {
  const page = await openStudio(await openApp(t));
  await page.run(() => addLayer('custom', 'Text'));
  await page.until(() => document.querySelector('.st-box'), 'the layer on the canvas');
  const boxes = () => page.run(() => [...document.querySelectorAll('.st-box')].map(el => { const box = el.getBoundingClientRect(); return [Math.round(box.x), Math.round(box.y)]; }));
  const ctrl = (key, keyCode) => page.press({ key, code: `Key${key.toUpperCase()}`, keyCode, modifiers: 2 });
  // The canvas moves a few px while the Studio finishes opening.
  await page.until(async () => {
    const at = () => { const box = document.querySelector('.st-box').getBoundingClientRect(); return `${box.x} ${box.y}`; };
    const before = at();
    await new Promise(resolve => setTimeout(resolve, 400));
    return at() === before;
  }, 'the layer to stand still');
  const [[x, y]] = await boxes();
  await page.drag('.st-box', { x: 60, y: 40 });
  // Snapping may pull it a few px onto a line.
  const near = ([gotX, gotY], [wantX, wantY]) => Math.abs(gotX - wantX) <= 12 && Math.abs(gotY - wantY) <= 12;
  await page.until((atX, atY) => { const box = document.querySelector('.st-box').getBoundingClientRect(); return Math.abs(box.x - atX) <= 12 && Math.abs(box.y - atY) <= 12; }, 'the layer to follow', x + 60, y + 40);
  const [moved] = await boxes();

  await ctrl('c', 67);
  await ctrl('v', 86);
  await page.until(() => document.querySelectorAll('.st-box').length === 2, 'the copy');
  await ctrl('z', 90);
  await page.until(() => document.querySelectorAll('.st-box').length === 1, 'the copy to be undone');
  assert.ok(near((await boxes())[0], moved), `the first one has not moved: ${await boxes()} for ${moved}, from ${[x, y]}`);
  await ctrl('z', 90);
  await page.until((atX, atY) => { const box = document.querySelector('.st-box').getBoundingClientRect(); return Math.abs(box.x - atX) <= 1 && Math.abs(box.y - atY) <= 1; }, 'the move to be undone', x, y);
  await ctrl('y', 89);
  await page.until(at => Math.abs(document.querySelector('.st-box').getBoundingClientRect().x - at) <= 1, 'the move to be done again', moved[0]);
});
