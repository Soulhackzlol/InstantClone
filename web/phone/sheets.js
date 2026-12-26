// Bottom sheets: a tile's settings, adding to the deck (Ready first), the
// whole deck's look, and a tab's name and icon.

function openSheet(html, wire) {
  const sheet = $('sheet');
  sheet.innerHTML = `<div class="grab" aria-hidden="true"></div>${html}`;
  document.body.classList.add('sheet-open');
  // The x on top and a sheet's own Done both close it.
  sheet.querySelectorAll('[data-close]').forEach(b => b.addEventListener('click', closeSheet));
  wire(sheet);
}

function closeSheet() {
  document.body.classList.remove('sheet-open');
}

function sheetHead(title) {
  return `<div class="sh-row"><span class="sh-title" id="sheet-title">${esc(title)}</span>`
    + `<button class="x" type="button" data-close aria-label="Close">${svg('x')}</button></div>`;
}

function seg(name, options, current) {
  return `<div class="sub-tabs" data-seg="${name}">${options.map(([v, label]) => `<button type="button" class="sub-tab${v === current ? ' on' : ''}" data-v="${esc(v)}">${esc(label)}</button>`).join('')}</div>`;
}

/** Wire every segmented control in the sheet to `pick(name, value)`. */
function wireSegs(sheet, pick) {
  sheet.querySelectorAll('[data-seg]').forEach(group => group.addEventListener('click', e => {
    const b = e.target.closest('.sub-tab');
    if (!b) return;
    group.querySelectorAll('.sub-tab').forEach(x => x.classList.toggle('on', x === b));
    buzz(5);
    pick(group.dataset.seg, b.dataset.v);
  }));
}

// ---- A tile's settings ----

/** A list of names, with the one in use first when the list lacks it: a
 * counter nothing has counted yet, or a scene while OBS is closed. */
function namedChoices(names, current) {
  const known = names || [];
  const all = current && !known.includes(current) ? [current, ...known] : known;
  return all.map(name => ({ v: name, label: name }));
}

/** What the tile shows or runs, picked from what InstantClone has. */
function sourceChoices(t) {
  const info = S.info || {};
  switch (t.type) {
    case 'key':
    case 'toggle': return (info.integrations || []).map(i => ({ v: i.id, label: i.name, own: i.made && isOwnName(i.name), note: i.enabled ? (i.made ? 'Made for a key' : i.folder) : 'Off' }));
    case 'scene': return namedChoices(info.scenes, t.src);
    case 'counter': return namedChoices(info.counters, t.src);
    case 'goal': return (info.goals || []).map(g => ({ v: g.id, label: g.name }));
    case 'timer': return (info.timers || []).map(g => ({ v: g.id, label: g.name }));
    default: return [];
  }
}

// The pick list's title for each tile type that shows or runs something.
const SOURCE_TITLE ={ key: 'Runs', toggle: 'Runs', scene: 'Scene', counter: 'Counter', goal: 'Goal', timer: 'Timer' };

function openTileSheet(t) {
  const runs = (t.type === 'key' || t.type === 'toggle') && !t.act;
  const choices = sourceChoices(t);
  const current = runs ? t.ig : t.src;
  const kc = colorOf(t.color);
  const rows = [];
  rows.push(`<div class="frow"><span class="frow-k">Name</span><input class="ic-input" id="f-label" maxlength="40" value="${esc(shownName(t.label))}" aria-label="Name"></div>`);
  if (t.type !== 'delay' && !PANELS.includes(t.type)) {
    rows.push(`<div class="frow" style="align-items:flex-start"><span class="frow-k" style="padding-top:10px">Icon</span><div class="icp" id="f-icon" style="--kc:${kc}">`
      + ICON_PICKS.map(i => `<button type="button" class="${i === t.icon && !t.img && !t.emoji ? 'on' : ''}" data-v="${i}" aria-label="${i}">${svg(i)}</button>`).join('') + '</div></div>');
    rows.push(`<div class="frow"><span class="frow-k"></span><input class="ic-input icp-emo" id="f-emoji" maxlength="16" placeholder="Or an emoji" value="${esc(t.emoji || '')}" aria-label="Emoji">`
      + `<button type="button" class="ic-btn${t.img ? ' on' : ''}" id="f-pic">${svg('camera')}Picture</button><input type="file" id="f-file" accept="image/*" hidden></div>`);
  }
  rows.push(`<div class="frow"><span class="frow-k">Color</span><div class="sws" id="f-color">`
    + Object.keys(COLOR).map(c => `<button type="button" class="sw${c === t.color ? ' on' : ''}" style="--c:${COLOR[c]}" data-v="${c}" aria-label="${COLOR_NAMES[c]}"></button>`).join('') + '</div></div>');
  if (t.type === 'key' || t.type === 'toggle') {
    rows.push(`<div class="frow"><span class="frow-k">Effect</span>${seg('fx', [['glow', 'Glow'], ['pulse', 'Pulse'], ['bounce', 'Bounce']], t.fx || 'glow')}</div>`);
    rows.push(`<div class="frow"><span class="frow-k">Hold</span><span class="frow-v">Hold to run, so a brush never fires it.</span><button type="button" class="ig-switch${t.hold ? ' on' : ''}" id="f-hold" role="switch" aria-checked="${!!t.hold}" aria-label="Hold to run"><span></span></button></div>`);
  }
  if (t.type === 'chat') {
    rows.push(`<div class="frow"><span class="frow-k">Text</span>${seg('density', [['compact', 'Compact'], ['comfy', 'Comfy'], ['large', 'Large']], t.density || 'comfy')}</div>`);
    rows.push(`<div class="frow"><span class="frow-k">Platform</span>${seg('mark', [['icon', 'Icon'], ['line', 'Line'], ['off', 'Off']], t.mark || 'icon')}</div>`);
    rows.push(`<div class="frow"><span class="frow-k">Commands</span><span class="frow-v">Hide messages that start with !</span><button type="button" class="ig-switch${t.hidecmd ? ' on' : ''}" id="f-hidecmd" role="switch" aria-checked="${!!t.hidecmd}" aria-label="Hide commands"><span></span></button></div>`);
  }
  if (t.type === 'goal') {
    rows.push(`<div class="frow"><span class="frow-k">Show as</span>${seg('viz', [['ring', 'Ring'], ['bar', 'Bar'], ['blocks', 'Blocks'], ['num', 'Number']], t.viz || 'ring')}</div>`);
  }
  if (SOURCE_TITLE[t.type] && !t.act) {
    const list = choices.length
      ? choices.map(c => `<button type="button" class="${c.v === current ? 'on' : ''}" data-v="${esc(c.v)}"><span${keepName(c.label, !!c.own)}>${esc(c.label)}</span>${c.note ? `<small>${esc(c.note)}</small>` : ''}</button>`).join('')
      : `<p class="note">${esc(emptyChoices(t.type))}</p>`;
    rows.push(`<span class="ic-label">${esc(SOURCE_TITLE[t.type])}</span><div class="pick" id="f-src">${list}</div>`);
    if (t.type === 'counter') rows.push('<div class="frow"><input class="ic-input" id="f-new-counter" maxlength="60" placeholder="Or a new counter\'s name, like deaths" aria-label="New counter"></div>');
  }
  if (runs) rows.push('<p class="note">Steps live on your PC, in Integrations. A Deck key step there lights this key back.</p>');
  rows.push(`<div class="acts"><button type="button" class="ic-btn ic-btn-danger" id="f-del">${svg('trash')}Remove</button><button type="button" class="ic-btn ic-btn-primary" data-close>Done</button></div>`);
  openSheet(sheetHead(KIND[t.type] || 'Key') + rows.join(''), sheet => wireTileSheet(sheet, t, runs));
}

// A key's picture is a small square: plenty for a key, a few KB to send.
const PICTURE_PX = 128;
const PICTURE_MAX_BYTES = 60 * 1024;

/** Shrink a picture to a centred square and keep it in InstantClone.
 * Says the name a tile shows it by, or '' (with a toast) when it failed. */
async function uploadPicture(file) {
  let bitmap;
  try {
    bitmap = await createImageBitmap(file);
  } catch (e) {
    toast("That picture didn't open. Try another one.", true);
    return '';
  }
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = PICTURE_PX;
  const side = Math.min(bitmap.width, bitmap.height);
  canvas.getContext('2d').drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, PICTURE_PX, PICTURE_PX);
  const encode = (type, quality) => new Promise(done => canvas.toBlob(done, type, quality));
  // WebP keeps a logo's see-through parts; a phone that can't make it
  // falls back to PNG, and a photo too big as PNG to JPEG.
  let blob = await encode('image/webp', 0.86);
  if (!blob || blob.type !== 'image/webp') blob = await encode('image/png');
  if (!blob || blob.size > PICTURE_MAX_BYTES) blob = await encode('image/jpeg', 0.82);
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let text = '';
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  const data = btoa(text).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  const r = await call('POST', '/icon', { data });
  if (!r.ok) {
    toast(r.error, true);
    return '';
  }
  return r.data.name;
}

function emptyChoices(type) {
  switch (type) {
    case 'scene': return 'OBS listed no scenes. Is OBS open, with its WebSocket server on?';
    case 'goal': return 'No goals yet. Make one in InstantClone: Overlay, Goals and timers.';
    case 'timer': return 'No timers yet. Make one in InstantClone: Overlay, Goals and timers.';
    case 'counter': return 'No counters yet. Type a name below to start one.';
    default: return 'No integrations with a key trigger yet. Add a ready key, or make one on your PC.';
  }
}

function wireTileSheet(sheet, t, runs) {
  // `merge` names a field typed in: its letters undo as one step.
  const edit = (change, merge) => {
    Object.assign(t, change);
    changed(merge);
  };
  sheet.querySelector('#f-label').addEventListener('input', e => edit({ label: e.target.value.slice(0, 40) }, `label:${t.id}`));
  sheet.querySelector('#f-icon')?.addEventListener('click', e => {
    const b = e.target.closest('button');
    if (!b) return;
    sheet.querySelectorAll('#f-icon button').forEach(x => x.classList.toggle('on', x === b));
    sheet.querySelector('#f-emoji').value = '';
    sheet.querySelector('#f-pic').classList.remove('on');
    buzz(5);
    edit({ icon: b.dataset.v, emoji: '', img: '' });
  });
  sheet.querySelector('#f-emoji')?.addEventListener('input', e => {
    const emoji = e.target.value.trim();
    // Letters and markup aren't an emoji: InstantClone would drop them.
    if (/[\p{L}\p{N}<>&"']/u.test(emoji)) return;
    sheet.querySelectorAll('#f-icon button').forEach(x => x.classList.toggle('on', !emoji && x.dataset.v === t.icon));
    sheet.querySelector('#f-pic').classList.remove('on');
    edit(emoji ? { emoji, img: '' } : { emoji: '' }, `emoji:${t.id}`);
  });
  sheet.querySelector('#f-pic')?.addEventListener('click', () => sheet.querySelector('#f-file').click());
  sheet.querySelector('#f-file')?.addEventListener('change', async e => {
    const file = e.target.files[0];
    if (!file) return;
    const pic = sheet.querySelector('#f-pic');
    pic.disabled = true;
    const name = await uploadPicture(file);
    pic.disabled = false;
    if (!name) return;
    pic.classList.add('on');
    sheet.querySelectorAll('#f-icon button').forEach(x => x.classList.remove('on'));
    sheet.querySelector('#f-emoji').value = '';
    buzz(5);
    edit({ img: name, emoji: '' });
  });
  sheet.querySelector('#f-color').addEventListener('click', e => {
    const b = e.target.closest('button');
    if (!b) return;
    sheet.querySelectorAll('#f-color button').forEach(x => x.classList.toggle('on', x === b));
    sheet.querySelector('#f-icon')?.style.setProperty('--kc', COLOR[b.dataset.v]);
    buzz(5);
    edit({ color: b.dataset.v });
  });
  wireSegs(sheet, (name, value) => {
    edit({ [name]: value });
    // Show the effect it picked straight away.
    if (name === 'fx') {
      const el = $('canvas').querySelector(`.t[data-id="${t.id}"]`);
      if (el) react(el);
    }
  });
  for (const [id, field] of [['#f-hold', 'hold'], ['#f-hidecmd', 'hidecmd']]) {
    const sw = sheet.querySelector(id);
    sw?.addEventListener('click', () => {
      const on = !sw.classList.contains('on');
      sw.classList.toggle('on', on);
      sw.setAttribute('aria-checked', String(on));
      buzz(5);
      edit({ [field]: on });
    });
  }
  sheet.querySelector('#f-src')?.addEventListener('click', e => {
    const b = e.target.closest('button');
    if (!b) return;
    sheet.querySelectorAll('#f-src button').forEach(x => x.classList.toggle('on', x === b));
    buzz(5);
    // A tile still wearing its default name takes the name of what it shows.
    const named = [KIND[t.type], 'Scene', 'Counter', 'New key', 'New toggle'].includes(t.label);
    const label = named ? b.firstChild.textContent : t.label;
    edit(runs ? { ig: b.dataset.v, label } : { src: b.dataset.v, label });
    sheet.querySelector('#f-label').value = shownName(t.label);
  });
  sheet.querySelector('#f-new-counter')?.addEventListener('change', e => {
    const name = e.target.value.trim().slice(0, 60);
    if (!name) return;
    sheet.querySelectorAll('#f-src button').forEach(x => x.classList.toggle('on', x.dataset.v === name));
    edit({ src: name, label: t.label === KIND.counter ? name : t.label });
  });
  sheet.querySelector('#f-del').addEventListener('click', () => {
    closeSheet();
    removeTile(t.id);
  });
}

// ---- Adding to the deck ----

const LIB_TABS = [['ready', 'Ready-made'], ['integrations', 'Integrations'], ['panels', 'Panels'], ['keys', 'New']];
const LIB_NOTES = {
  ready: 'Works right away. InstantClone makes the integration, and your OBS scenes show up here.',
  integrations: 'Your integrations with a key trigger. A key runs its integration, and the integration can light the key back.',
  panels: 'Panels show the delay, chat, events, OBS\'s mixer, your goals, timers and counters. Drop one in, then pull its corner to fit.',
  keys: 'A new key makes a new integration for it. Give it steps in Integrations on your PC.',
};
let libTab = 'ready';

// What each panel starts as: wide enough for its words, as tall as it needs.
const PANEL_ADDS = {
  delay: { type: 'delay', label: 'Delay', icon: 'shield', color: 'cyan', w: 4, h: 2 },
  chat: { type: 'chat', label: 'Chat', icon: 'chat', color: 'violet', w: 4, h: 4 },
  alerts: { type: 'alerts', label: 'Events', icon: 'bell', color: 'amber', w: 4, h: 3 },
  mixer: { type: 'mixer', label: 'Mixer', icon: 'sliders', color: 'green', w: 4, h: 3 },
};

// Library entries named by OBS or a person (a scene, an integration...).
const NAMED_KINDS = ['scene', 'ig', 'goal', 'timer', 'counter'];

/** One thing to add. `label` is kept in English (data-label) so the tile
 * stores the deck's own words, and a name from OBS or a person isn't
 * translated. */
function libItem(kind, data, icon, color, label, note) {
  return `<button type="button" class="li" style="--kc:${colorOf(color)}" data-kind="${kind}" data-v="${esc(data)}" data-label="${esc(label)}"><span class="li-ic">${svg(icon)}</span><span class="li-n"${keepName(label, !data || !NAMED_KINDS.includes(kind))}>${esc(label)}</span>${note ? `<span class="li-s">${esc(note)}</span>` : ''}</button>`;
}

function libItems(tab) {
  const info = S.info || {};
  switch (tab) {
    case 'ready': return [
      libItem('act', 'on', 'shield', 'cyan', 'Arm delay'),
      libItem('act', 'cut', 'bolt', 'red', 'Cut now', 'Hold'),
      ...(info.ready || []).filter(r => r.id !== 'new').map(r => libItem('ready', r.id, r.icon, r.color, r.label)),
      ...(info.scenes || []).map((s, i) => libItem('scene', s, 'layers', Object.keys(COLOR)[i % 6], s, 'Scene')),
    ];
    case 'integrations': return (info.integrations || []).map(i => libItem('ig', i.id, 'bolt', 'violet', i.name, i.enabled ? '' : 'Off'));
    case 'panels': return [
      libItem('panel', 'delay', 'shield', 'cyan', 'Delay'),
      libItem('panel', 'chat', 'chat', 'violet', 'Chat'),
      libItem('panel', 'alerts', 'bell', 'amber', 'Events'),
      libItem('panel', 'mixer', 'sliders', 'green', 'Mixer'),
      ...(info.goals || []).map(g => libItem('goal', g.id, 'goal', 'green', g.name, 'Goal')),
      ...(info.timers || []).map(g => libItem('timer', g.id, 'clock', 'amber', g.name, 'Timer')),
      ...(info.counters || []).map(c => libItem('counter', c, 'count', 'pink', c, 'Counter')),
      libItem('counter', '', 'count', 'pink', 'New counter'),
    ];
    default: return [
      libItem('new', 'key', 'bolt', 'cyan', 'New key'),
      libItem('new', 'toggle', 'power', 'amber', 'New toggle'),
      libItem('scene', '', 'layers', 'violet', 'Scene key'),
    ];
  }
}

function openLibrary() {
  const items = libItems(libTab);
  const grid = items.length ? items.join('') : `<div class="lib-empty">${esc(libTab === 'integrations' ? 'No integrations with a key trigger yet. Ready keys make theirs for you.' : 'Nothing to add here yet.')}</div>`;
  openSheet(sheetHead('Add to this tab') + seg('lib', LIB_TABS, libTab) + `<p class="note">${esc(LIB_NOTES[libTab])}</p><div class="lib">${grid}</div>`, sheet => {
    wireSegs(sheet, (_, value) => {
      libTab = value;
      openLibrary();
    });
    sheet.querySelector('.lib').addEventListener('click', e => {
      const b = e.target.closest('.li');
      if (b) addFromLibrary(b, b.dataset.kind, b.dataset.v);
    });
  });
}

async function addFromLibrary(button, kind, value) {
  const label = button.dataset.label;
  switch (kind) {
    case 'act':
      addTile({ type: 'key', act: value, label, icon: value === 'cut' ? 'bolt' : 'shield', color: value === 'cut' ? 'red' : 'cyan', w: 2, hold: value === 'cut' });
      break;
    case 'scene':
      addTile({ type: 'scene', src: value, label: value || 'Scene', icon: 'layers', color: 'violet', w: 2 });
      break;
    case 'ig':
      addTile({ type: 'key', ig: value, label, icon: 'bolt', color: 'violet' });
      break;
    case 'panel':
      addTile(PANEL_ADDS[value] || PANEL_ADDS.delay);
      break;
    case 'goal':
      addTile({ type: 'goal', src: value, label, icon: 'goal', color: 'green', w: 2, h: 2 });
      break;
    case 'timer':
      addTile({ type: 'timer', src: value, label, icon: 'clock', color: 'amber', w: 2 });
      break;
    case 'counter':
      addTile({ type: 'counter', src: value, label: value || 'Counter', icon: 'count', color: 'pink', w: 2 });
      break;
    case 'ready':
    case 'new': {
      button.disabled = true;
      const ready = kind === 'new' ? 'new' : value;
      const r = await call('POST', '/make', { ready });
      button.disabled = false;
      if (!r.ok) return toast(r.error, true);
      const spec = r.data.tile;
      const type = kind === 'new' ? value : spec.type;
      addTile({ type, ig: r.data.ig, label: kind === 'new' ? (type === 'toggle' ? 'New toggle' : 'New key') : spec.label, icon: spec.icon, color: spec.color, hold: spec.hold });
      refreshInfo();
      break;
    }
  }
  closeSheet();
  const t = findTile(S.sel);
  // A tile that needs a pick opens its settings straight away.
  if (t && ((t.type === 'scene' && !t.src) || (t.type === 'counter' && !t.src))) setTimeout(() => openTileSheet(t), 300);
}

// ---- The whole deck's look ----

function openLookSheet() {
  const look = S.deck.look || {};
  const rows = [
    ['keys', 'Keys', [['mixed', 'Mixed'], ['glow', 'Glow'], ['flat', 'Flat'], ['solid', 'Solid']]],
    ['icons', 'Icons', [['line', 'Line'], ['bold', 'Bold'], ['duo', 'Duo'], ['badge', 'Badge']]],
    ['corners', 'Corners', [['round', 'Round'], ['soft', 'Soft'], ['square', 'Square']]],
    ['press', 'Tap', [['pop', 'Pop'], ['ripple', 'Ripple'], ['light', 'Light']]],
    ['motion', 'Motion', [['full', 'Full'], ['calm', 'Calm'], ['off', 'Off']]],
  ].map(([name, label, options]) => `<div class="frow"><span class="frow-k">${label}</span>${seg(name, options, look[name] || options[0][0])}</div>`);
  openSheet(sheetHead('Deck look') + rows.join('') + '<p class="note">Calm turns on by itself when your phone asks for less motion. Off still fills a key you hold.</p>', sheet => {
    wireSegs(sheet, (name, value) => {
      S.deck.look = { ...(S.deck.look || {}), [name]: value };
      changed();
    });
  });
}

// ---- A tab ----

function openTabSheet(i) {
  const tab = S.deck.tabs[i];
  const icons = TAB_ICONS.map(name => `<button type="button" class="${name === tab.icon ? 'on' : ''}" data-v="${name}" aria-label="${name}">${svg(name)}</button>`).join('');
  const html = sheetHead('Tab') + `<div class="frow"><span class="frow-k">Name</span><input class="ic-input" id="tab-name" maxlength="20" value="${esc(shownName(tab.name))}" aria-label="Tab name"></div>`
    + `<div class="frow"><span class="frow-k">Icon</span><div class="icp" id="tab-icon" style="--kc:var(--accent)">${icons}</div></div>`
    + `<div class="acts"><button type="button" class="ic-btn ic-btn-danger" id="tab-del"${S.deck.tabs.length < 2 ? ' disabled' : ''}>${svg('trash')}Remove tab</button><button type="button" class="ic-btn ic-btn-primary" data-close>Done</button></div>`;
  openSheet(html, sheet => {
    sheet.querySelector('#tab-name').addEventListener('input', e => {
      tab.name = e.target.value.slice(0, 20) || 'Tab';
      changed(`tab:${tab.id}`);
    });
    sheet.querySelector('#tab-icon').addEventListener('click', e => {
      const b = e.target.closest('button');
      if (!b) return;
      sheet.querySelectorAll('#tab-icon button').forEach(x => x.classList.toggle('on', x === b));
      tab.icon = b.dataset.v;
      changed();
    });
    sheet.querySelector('#tab-del').addEventListener('click', () => {
      if (tab.tiles.length && !confirm(`Remove ${tab.name} and its ${tab.tiles.length} tiles?`)) return;
      S.deck.tabs.splice(i, 1);
      S.tab = Math.max(0, i - 1);
      closeSheet();
      $('canvas').innerHTML = '';
      changed();
    });
  });
}

$('scrim').addEventListener('click', closeSheet);
