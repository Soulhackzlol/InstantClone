// Each tile type's markup, and how the live feed changes it. Markup is
// built once per look (`tileShape`); the feed only rewrites text, classes
// and sizes, so a key never flickers or loses a press mid-update.

const RING = 2 * Math.PI * 42;
const GOAL_BLOCKS = 10;
// Lines a Chat panel keeps drawn; older ones leave from the top.
const CHAT_KEEP = 60;
// Panels: they scroll and hold their own buttons, so the tile itself is
// never a key.
const PANELS = ['chat', 'alerts', 'mixer'];
const PANEL_HEAD = { chat: ['chat', 'Chat'], alerts: ['bell', 'Events'], mixer: ['sliders', 'Mixer'] };
const OUTCOME = { ok: ['Done', 'ok'], failed: ["Didn't work", 'fail'], busy: ['Busy, try again', 'fail'], cooldown: ['Too soon', 'fail'], off: ['Off on your PC', 'fail'] };

const HOLD_WHY = { crash: 'OBS dropped', freeze: 'OBS froze', stopped: 'OBS stopped' };

// Whether the reconnect screen was up and its delay is still being saved,
// and whether a delay just activated is still coming on (that is no wait).
let wasHeld = false, wasReady = false, landing = false;
function watchHold(f) {
  if (f.hold) wasHeld = true;
  else if (!f.wait_s) wasHeld = false;
  if (f.phase !== 'active' || !f.wait_s) landing = false;
  else if (wasReady) landing = true;
  wasReady = f.live !== false && (f.phase === 'ready' || f.phase === 'preparing');
}

/** How the delay stands, for the readout and the delay panel. `main` is
 * what its button does; blank shows no button. LIVE and ACTIVE are only
 * said when somebody can see the stream, as on the dashboard. */
function delayView(f) {
  const armed = f.armed_ms || 0, target = f.target_ms || 0, live = f.live !== false;
  const warn = 'var(--warn)', grey = 'var(--fg-3)';
  if (f.hold) {
    const why = HOLD_WHY[f.hold.reason] || HOLD_WHY.crash;
    // Viewers first see the rest of the delay. A frozen picture goes at once.
    const airs = f.phase === 'active' && f.hold.reason !== 'freeze' && f.current_ms > 500 ? fmtClock(f.current_ms) : '';
    return { word: 'HOLDING', color: warn, num: fmtClock(f.hold.left_s * 1000), sub: airs ? `Your delay is still airing. Reconnect screen in ${airs}.` : `${why}. Viewers see the reconnect screen.`, short: why, bar: false, main: '', btn: '', pm: false };
  }
  if (f.tail_s) return { word: 'ENDING', color: warn, num: fmtClock(f.tail_s * 1000), sub: 'OBS stopped. The stream ends once your delay has aired.', short: 'The delay is airing', bar: false, main: 'cut', btn: 'End now', pm: false };
  const cut = { bar: false, main: 'cut', btn: 'Cut now', pm: false };
  if (live && f.wait_s && (wasHeld || !f.on_air)) {
    const left = fmtClock(f.wait_s * 1000);
    return { word: wasHeld ? 'HOLDING' : 'NOT LIVE', color: warn, num: fmtDelay(target), sub: wasHeld ? `OBS is back. Viewers see you in ${left}.` : `Viewers see you in ${left}.`, short: `Viewers see you in ${left}`, ...cut };
  }
  switch (f.phase) {
    case 'active':
      if (!live) return { word: 'OFFLINE', color: grey, num: fmtDelay(target), sub: `Your next stream starts with this ${sayDelay(target)} delay.`, short: 'OBS isn\'t sending', ...cut };
      if (f.none) return { word: 'NOT LIVE', color: warn, num: fmtDelay(target), sub: 'No destination is connected.', short: 'Nothing is connected', ...cut };
      if (f.cut_pending) return { word: 'ACTIVE', color: 'var(--accent)', num: fmtDelay(f.current_ms || target), sub: `Back to live in ~${f.cut_s}s, once this airs.`, short: `Back to live in ~${f.cut_s}s`, ...cut };
      return { word: 'ACTIVE', color: 'var(--accent)', num: fmtDelay(f.current_ms || target), sub: f.wait_s && !landing ? `Moves to ${sayDelay(armed)} in ${fmtClock(f.wait_s * 1000)}.` : 'behind live', ...cut, pm: true };
    case 'ready': return live
      ? { word: 'ARMED', color: 'var(--accent)', num: fmtDelay(armed), sub: 'Ready. Press Activate to put viewers on the delay.', short: 'Not on yet', bar: false, main: 'on', btn: 'Activate', pm: true }
      : { word: 'OFFLINE', color: grey, num: fmtDelay(armed), sub: setSub(f), short: 'OBS isn\'t sending', bar: false, main: 'on', btn: 'Activate', pm: true };
    case 'preparing': return live
      ? { word: 'ARMING', color: warn, num: `${fmtDelay(f.fill_ms || 0)} / ${fmtDelay(armed)}`, sub: f.auto ? 'Live until it activates by itself.' : 'Live until you activate.', short: 'Filling up', bar: true, main: 'off', btn: 'Cancel', pm: false }
      : { word: 'OFFLINE', color: grey, num: fmtDelay(armed), sub: setSub(f), short: 'OBS isn\'t sending', bar: false, main: 'off', btn: 'Cancel', pm: false };
  }
  if (!live) return { word: 'OFFLINE', color: grey, num: '', sub: 'OBS isn\'t streaming to InstantClone', short: 'OBS isn\'t sending', bar: false, main: 'on', btn: 'Arm', pm: false };
  if (f.none) return { word: 'NOT LIVE', color: warn, num: '', sub: 'No destination is connected.', short: 'Nothing is connected', bar: false, main: 'on', btn: 'Arm', pm: false };
  return { word: 'LIVE', color: 'var(--live)', num: '', sub: 'No delay. Arm it from any deck.', bar: false, main: 'on', btn: 'Arm', pm: false };
}
/** A delay set before OBS sends anything. */
const setSub = f => `A ${sayDelay(f.armed_ms || 0)} delay is set. ${f.auto ? 'It activates by itself.' : "Press Activate once it's ready."}`;

/** Everything that changes a tile's markup (not its live values). */
function tileShape(t) {
  return [t.type, t.label, t.icon, t.img, t.emoji, t.color, t.fx, t.viz, t.act, t.hold, t.density, t.mark, t.hidecmd].join('|');
}

function tileClasses(t) {
  const cls = ['t', `ty-${t.type}`, `fx-${t.fx || 'glow'}`, `gv-${t.viz || 'ring'}`];
  if (t.act) cls.push(`act-${t.act}`);
  return cls.join(' ');
}

/** A scene key shows OBS's own name; other tiles keep a name a person gave. */
function labelKeep(t) {
  return keepName(t.label, t.type !== 'scene' && isOwnName(t.label));
}

/** A key's picture, emoji or icon, in that order. */
function keyIcon(t) {
  if (t.img) return `<img class="k-ic k-img" src="${BASE}/icon/${esc(t.img)}" alt="" draggable="false">`;
  if (t.emoji) return `<span class="k-ic k-emo" translate="no">${esc(t.emoji)}</span>`;
  return svg(t.icon, 'k-ic');
}

function keyMarkup(t, valued) {
  return `<div class="kt">${keyIcon(t)}${valued ? '<span class="k-val"></span>' : ''}`
    + `<span class="k-txt"><span class="k-label"${labelKeep(t)}>${esc(t.label)}</span><span class="k-sub"></span></span></div>`;
}

function tileInner(t) {
  let body;
  switch (t.type) {
    case 'counter':
      body = keyMarkup(t, true) + `<div class="ct"><div style="min-width:0"><span class="k-label"${labelKeep(t)}>${esc(t.label)}</span><span class="ct-v">0</span></div>`
        + '<div class="pm"><button type="button" data-act="sub" aria-label="One less">−</button><button type="button" data-act="add" aria-label="One more">+</button></div></div>';
      break;
    case 'goal':
      body = keyMarkup(t, true) + '<div class="gr">'
        + `<div class="gr-ring"><svg viewBox="0 0 104 104" aria-hidden="true"><circle class="bg" cx="52" cy="52" r="42"></circle><circle class="fg" cx="52" cy="52" r="42" stroke-dasharray="0 ${RING}"></circle></svg><div class="gr-mid"><b class="g-v"></b><span class="g-go"></span></div></div>`
        + '<div class="gr-bar"><b class="g-v"></b><span class="gb"><i></i></span><span class="gr-sub g-go"></span></div>'
        + `<div class="gr-blocks"><b class="g-v"></b><span class="gk">${'<i></i>'.repeat(GOAL_BLOCKS)}</span><span class="gr-sub g-go"></span></div>`
        + '<div class="gr-num"><b class="g-v"></b><span class="gr-sub g-go"></span></div>'
        + `<span class="k-label"${labelKeep(t)}>${esc(t.label)}</span></div>`;
      break;
    case 'delay': {
      const word = '<span class="dl-word"><i></i><span class="d-word"></span></span>';
      const btn = '<button type="button" class="sbtn" data-act="main"></button>';
      body = '<div class="dl">'
        + `<div class="dl-v dl-full"><div class="dl-l">${word}<span class="dl-num"></span><span class="dl-sub"></span><span class="dl-bar off"><i></i></span></div>`
        + `<div class="dl-r">${btn}<div class="dl-pm off"><button type="button" data-act="minus">−5s</button><button type="button" data-act="plus">+5s</button></div></div></div>`
        + `<div class="dl-v dl-sq">${word}<span class="dl-num"></span>${btn}</div>`
        + `<div class="dl-v dl-strip">${word}<span class="dl-num"></span>${btn}</div></div>`;
      break;
    }
    case 'timer':
      body = keyMarkup(t, true);
      break;
    case 'chat':
    case 'alerts':
    case 'mixer': {
      const [icon] = PANEL_HEAD[t.type];
      const skip = t.type === 'alerts' ? '<button type="button" class="pn-btn" data-act="skip">Skip alert</button>' : '';
      const onAir = t.type === 'chat' ? '<div class="pn-air" inert><div><span class="pn-air-t" translate="no"></span><button type="button" class="pn-btn" data-act="off-air">Take it off stream</button></div></div>' : '';
      body = `<div class="pn pn-${t.type} dn-${t.density || 'comfy'} mk-${t.mark || 'icon'}"><div class="pn-hd">${svg(icon, 'ic pn-ic')}`
        + `<span class="k-label"${labelKeep(t)}>${esc(t.label)}</span><span class="pn-note"></span>${skip}</div>${onAir}`
        + '<div class="pn-body"></div><p class="pn-empty" hidden></p></div>';
      return `<span class="hf"></span>${body}<span class="rs" aria-hidden="true">${svg('resize')}</span>`;
    }
    default:
      body = keyMarkup(t, false);
  }
  return `<span class="hf"></span>${body}<span class="rs" aria-hidden="true">${svg('resize')}</span>`;
}

function setText(el, text) {
  if (el && el.textContent !== text) el.textContent = text;
}

function setAll(root, sel, text) {
  root.querySelectorAll(sel).forEach(el => setText(el, text));
}

/** What a key's integration said: lit, a label, a flash, a run's outcome. */
function keyLook(t) {
  const keys = S.feed.keys || {};
  return (t.ig && keys[t.ig]) || {};
}

/** Live values onto a built tile. `el._flashes` remembers what was seen. */
function updateTile(el, t) {
  const f = S.feed;
  let on = false, sub = '', state = '', color = '';
  switch (t.type) {
    case 'key':
    case 'toggle': {
      if (t.act === 'on') {
        on = f.phase === 'active' || f.phase === 'preparing';
        sub = f.phase === 'active' ? 'On' : f.phase === 'preparing' ? 'Arming' : f.phase === 'ready' ? 'Tap to activate' : '';
      } else if (t.act === 'cut') {
        sub = f.cut_pending ? 'Cut after' : t.hold ? 'Hold to cut' : '';
      } else {
        const look = keyLook(t);
        on = !!look.lit;
        color = look.color || '';
        const out = OUTCOME[look.outcome];
        if (out) [sub, state] = out;
        // A toggle says where it stands, not that the press went through.
        if (t.type === 'toggle' && state !== 'fail') sub = on ? 'On' : '';
        // What its integration wrote on it, unless the press failed.
        if (look.label && state !== 'fail') sub = look.label;
        if (!t.ig) sub = 'Runs nothing yet';
        if (look.flashes && el._flashes !== undefined && look.flashes > el._flashes) react(el, look.flash_color);
        el._flashes = look.flashes || 0;
      }
      break;
    }
    case 'scene':
      on = !!t.src && f.scene === t.src;
      sub = on ? 'On air' : f.obs === 'connected' ? '' : 'OBS closed';
      break;
    case 'counter': {
      const n = (f.counters || {})[t.src] ?? 0;
      setText(el.querySelector('.k-val'), String(n));
      setText(el.querySelector('.ct-v'), String(n));
      break;
    }
    case 'goal': updateGoal(el, t); break;
    case 'timer': sub = updateTimer(el, t); break;
    case 'delay': updateDelay(el); break;
    case 'chat': updateChat(el, t); break;
    case 'alerts': updateEvents(el); break;
    case 'mixer': updateMixer(el); break;
  }
  if (el._on !== undefined && on && !el._on) react(el);
  el._on = on;
  el._color = colorOf(color || t.color);
  el.classList.toggle('on', on);
  el.classList.toggle('ok', state === 'ok');
  el.classList.toggle('fail', state === 'fail');
  el.style.setProperty('--kc', el._flashColor || el._color);
  if (!['counter', 'goal', 'delay', ...PANELS].includes(t.type)) setText(el.querySelector('.k-sub'), sub);
}

/** The key answers back, in `flashColor` for that moment when it has one. */
function react(el, flashColor) {
  el._flashColor = flashColor ? colorOf(flashColor) : '';
  el.classList.remove('react');
  void el.offsetWidth;
  el.classList.add('react');
  clearTimeout(el._reactTimer);
  el._reactTimer = setTimeout(() => {
    el.classList.remove('react');
    el._flashColor = '';
    if (el._color) el.style.setProperty('--kc', el._color);
  }, 1700);
}

function updateGoal(el, t) {
  const goal = (S.feed.goals?.goals || []).find(g => g.id === t.src);
  const value = goal?.value ?? 0, target = goal?.target || 0;
  const pct = target ? Math.min(1, value / target) : 0;
  const left = Math.max(0, target - value);
  const go = !goal ? 'Pick a goal' : left ? `${left} to go` : 'Reached!';
  setAll(el, '.g-v', target ? `${value}/${target}` : String(value));
  setAll(el, '.g-go', go);
  setText(el.querySelector('.k-val'), String(value));
  setText(el.querySelector('.k-sub'), go);
  el.querySelector('.gr-ring .fg')?.setAttribute('stroke-dasharray', `${(pct * RING).toFixed(1)} ${RING.toFixed(1)}`);
  const bar = el.querySelector('.gb i');
  if (bar) bar.style.width = `${Math.round(pct * 100)}%`;
  el.querySelectorAll('.gk i').forEach((b, i) => b.classList.toggle('on', i < Math.round(pct * GOAL_BLOCKS)));
}

function updateTimer(el, t) {
  const timer = (S.feed.goals?.timers || []).find(x => x.id === t.src);
  if (!timer) {
    setText(el.querySelector('.k-val'), '');
    return 'Pick a timer';
  }
  const left = timer.running ? timer.ends_at_ms - (Date.now() + S.skew) : timer.left_ms;
  setText(el.querySelector('.k-val'), fmtClock(left));
  if (timer.running && left > 0) return 'Running · tap to pause';
  return left > 0 ? 'Paused · tap to run' : 'Done';
}

function updateDelay(el) {
  const v = delayView(S.feed);
  el.querySelector('.dl').style.setProperty('--dc', v.color);
  setAll(el, '.d-word', v.word);
  setAll(el, '.dl-num', v.num || '0.0 s');
  setAll(el, '.dl-sub', v.sub);
  el.querySelector('.dl-full .dl-bar')?.classList.toggle('off', !v.bar);
  el.querySelector('.dl-pm')?.classList.toggle('off', !v.pm);
  el.querySelectorAll('.sbtn').forEach(b => {
    setText(b, v.btn);
    b.hidden = !v.main;
    b.className = `sbtn ${v.main === 'cut' || v.main === 'off' ? 'cut' : 'arm'}`;
    b.dataset.main = v.main;
  });
}

// ---- Panels ----

/** Say why a panel is empty, or hide the line when it isn't. */
function panelEmpty(el, text) {
  const p = el.querySelector('.pn-empty');
  setText(p, text);
  p.hidden = !text;
}

/** A name's colour, the same for the same name on every phone. */
function nameHue(name) {
  let h = 0;
  for (const c of name.toLowerCase()) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}

// Chat lines the feed sent, newest last. The feed sends each line once
// (its `chat` event), so the deck keeps them here for redrawn panels.
let chatLines = [];
// Bumped when the lines start over (a new feed): panels redraw from scratch.
let chatGen = 0;
let chatFresh = true;

/** A new feed: its first chat lines replace the old ones, since the app
 * may have restarted and numbered them again. */
function chatFeedOpened() {
  chatFresh = true;
}

function takeChat(lines) {
  if (chatFresh) {
    chatFresh = false;
    chatLines = [];
    chatGen++;
  }
  chatLines = chatLines.concat(lines).slice(-CHAT_KEEP);
}

/** Lines a moderator took down go at once, the drawn ones too. */
function dropChat(ids) {
  const gone = new Set(ids);
  chatLines = chatLines.filter(l => !gone.has(l.id));
  document.querySelectorAll('.cm[data-id]').forEach(el => { if (gone.has(+el.dataset.id)) el.remove(); });
}

/** A line's text, its emotes as pictures. The app sends each emote's
 * word and picture; a channel emoji (`:name:`) may touch other text. */
function lineHtml(l) {
  const emotes = new Map(l.emotes || []);
  if (!emotes.size) return esc(l.text);
  const pic = name => `<img class="em" src="${esc(emotes.get(name))}" alt="${esc(name)}" title="${esc(name)}" decoding="async" referrerpolicy="no-referrer">`;
  return l.text.split(/(\s+)/).map(word => {
    if (emotes.has(word)) return pic(word);
    if (!word.includes(':')) return esc(word);
    return word.split(/(:[^:\s]+:)/).map(part => emotes.has(part) ? pic(part) : esc(part)).join('');
  }).join('');
}

// An emote picture that can't load shows its name instead.
document.addEventListener('error', e => {
  if (e.target instanceof HTMLImageElement && e.target.classList.contains('em')) e.target.replaceWith(e.target.alt);
}, true);

/** New chat lines are added at the bottom; the list only follows them
 * while it is scrolled to the bottom, so reading back isn't interrupted. */
function updateChat(el, t) {
  const chat = S.feed.panels?.chat;
  if (!chat) return;
  const body = el.querySelector('.pn-body');
  if (el._chatGen !== chatGen) {
    el._chatGen = chatGen;
    el._chatLast = 0;
    body.textContent = '';
  }
  const lines = chatLines.filter(l => !(t.hidecmd && l.text.startsWith('!')));
  const last = el._chatLast || 0;
  const fresh = lines.filter(l => l.id > last);
  const platforms = new Set(lines.map(l => l.platform));
  el.querySelector('.pn').classList.toggle('one-platform', platforms.size <= 1);
  // Your Twitch channels: a line says which once there are two.
  const twitch = new Set(lines.filter(l => l.platform === 'twitch' && !l.via).map(l => l.channel || ''));
  el.querySelector('.pn').classList.toggle('two-twitch', twitch.size > 1);
  if (fresh.length) {
    const stick = body.scrollTop + body.clientHeight >= body.scrollHeight - 24;
    const html = fresh.map(l => `<div class="cm r-${l.role || 'none'}" data-id="${l.id}"><i class="cm-p p-${esc(l.platform)}" aria-label="${esc(l.platform)}"></i>`
      + `<b translate="no" style="--nh:${nameHue(l.user)}">${esc(l.user)}</b>${l.via ? ` <i class="cm-v" translate="no">· ${esc(l.via)}</i>` : l.platform === 'twitch' && l.channel ? ` <i class="cm-v cm-o" translate="no">· ${esc(l.channel)}</i>` : ''} <span translate="no">${lineHtml(l)}</span></div>`).join('');
    body.insertAdjacentHTML('beforeend', html);
    while (body.childElementCount > CHAT_KEEP) body.firstElementChild.remove();
    el._chatLast = fresh[fresh.length - 1].id;
    if (stick) body.scrollTop = body.scrollHeight;
  }
  updateOnAir(el, chat.featured);
  const quiet = chat.signed_in ? 'Chat is quiet. New messages show up here.'
    : 'Connect a chat on your PC (Integrations, Connections) to see it here.';
  panelEmpty(el, body.childElementCount ? '' : quiet);
}

/** The message on stream: marked in the list, and over it with the way to
 * take it off, wherever the list is scrolled. */
function updateOnAir(el, featured) {
  const id = featured ? featured.id : 0;
  el.querySelectorAll('.cm').forEach(row => row.classList.toggle('live', +row.dataset.id === id));
  if (el._onAir === id) return;
  el._onAir = id;
  // An open button says what a tap does: that just changed.
  closeChatAsk();
  const bar = el.querySelector('.pn-air');
  bar.classList.toggle('on', !!id);
  bar.inert = !id;
  if (id) bar.querySelector('.pn-air-t').innerHTML = `<b>${esc(featured.user)}</b> ${lineHtml(featured)}`;
}

/** How long ago, short: now, 4m, 2h. */
function ago(atMs) {
  const s = Math.max(0, (Date.now() + S.skew - atMs) / 1000);
  if (s < 60) return 'now';
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  return `${Math.floor(s / 3600)}h`;
}

/** Newest event on top, each with Replay when its run showed an alert. */
function updateEvents(el) {
  const events = S.feed.panels?.alerts;
  if (!events) return;
  const body = el.querySelector('.pn-body');
  const key = events.length ? `${events[events.length - 1].id}:${events.length}` : '';
  if (el._eventsKey !== key) {
    el._eventsKey = key;
    body.innerHTML = events.slice().reverse().map(e => `<div class="er">${e.group ? `<span class="er-g" translate="no">${esc(e.group)}</span>` : ''}`
      + `<span class="er-t" translate="no">${esc(e.text)}</span><span class="er-a" data-at="${e.at_ms}"></span>`
      + `${e.replay ? `<button type="button" class="pn-btn" data-act="replay" data-id="${e.id}" aria-label="Replay">${svg('replay')}</button>` : ''}</div>`).join('');
  }
  body.querySelectorAll('.er-a').forEach(a => setText(a, ago(Number(a.dataset.at))));
  panelEmpty(el, events.length ? '' : 'No events yet. The Twitch alerts module lists each one here; a \"Dock event\" step adds your own.');
}

/** OBS's fader is cubic: its position is the cube root of the volume. */
function faderOf(mul) {
  return Math.cbrt(Math.max(0, mul));
}

function dbText(mul) {
  return mul <= 0.0001 ? '-inf' : `${(20 * Math.log10(mul)).toFixed(1)} dB`;
}

/** A row per source with sound. A fader being dragged keeps the finger's
 * value until it is let go, so the feed can't pull it back. */
function updateMixer(el) {
  const mixer = S.feed.panels?.mixer;
  if (!mixer) return;
  const body = el.querySelector('.pn-body');
  const names = mixer.map(m => m.name).join('\n');
  if (el._mixNames !== names) {
    el._mixNames = names;
    body.innerHTML = mixer.map(m => `<div class="mx" data-src="${esc(m.name)}"><button type="button" class="mx-m" data-act="mute" aria-label="Mute">${svg('mic', 'ic mx-on')}${svg('micoff', 'ic mx-off')}</button>`
      + `<div class="mx-c"><span class="mx-n"><b translate="no">${esc(m.name)}</b><small></small></span>`
      + '<input type="range" class="mx-f" min="0" max="1" step="0.005" aria-label="Volume"></div></div>').join('');
  }
  mixer.forEach((m, i) => {
    const row = body.children[i];
    if (!row) return;
    row.classList.toggle('muted', m.muted);
    row.querySelector('.mx-m').setAttribute('aria-pressed', String(m.muted));
    const fader = row.querySelector('.mx-f');
    if (!fader._held) {
      fader.value = String(faderOf(m.mul));
      setText(row.querySelector('small'), m.muted ? 'Muted' : dbText(m.mul));
    }
    fader.style.setProperty('--v', `${Number(fader.value) * 100}%`);
  });
  const obsOff = S.feed.obs !== 'connected';
  setText(el.querySelector('.pn-note'), obsOff ? 'OBS closed' : '');
  panelEmpty(el, mixer.length ? '' : obsOff ? "OBS isn't connected. Is OBS open, with its WebSocket server on?" : 'OBS has no sources with sound.');
}

function renderReadout() {
  const v = delayView(S.feed);
  $('rd').style.setProperty('--dc', v.color);
  setText($('rd-word'), v.word);
  setText($('rd-num'), v.num);
  setText($('rd-sub'), v.short || v.sub);
  $('rd-bar').classList.toggle('off', !v.bar);
}
