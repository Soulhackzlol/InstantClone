/*
  InstantClone Overlay Studio - author-time runtime + baker.

  This file is loaded ONLY in the dashboard (Studio editor). It is never
  loaded by a live overlay in OBS. Its job:

    1. Describe the widget catalogue, animation library, and the editable
       per-state property set (so the Studio UI can build its palette and
       property panel from one source of truth).
    2. bake(doc) -> a self-contained static HTML string. That string is
       what gets saved as overlays/<slug>.html and served to OBS. It
       inlines only the CSS + JS the doc actually uses, animates on the
       compositor (transform/opacity), pauses when idle, and talks to the
       existing /events SSE stream. Its cost profile matches a hand-written
       static overlay - the editor's complexity never reaches the stream.

  The Studio canvas is just an iframe whose srcdoc = bake(doc); during a
  drag the editor pokes the (same-origin) canvas DOM directly for
  smoothness, then re-bakes on commit.
*/
'use strict';
(function icOverlayModule(root) {

  // ---- Enumerations surfaced to the Studio UI ----

  // The six editable delay-states. Idle folds in "ingest offline".
  const STATES = [
    { key: 'idle',      label: 'Idle',      hint: 'Live with no delay, or OBS not streaming' },
    { key: 'preparing', label: 'Arming',    hint: 'Buffer filling toward the armed delay' },
    { key: 'ready',     label: 'Ready',     hint: 'Armed - waiting for Activate' },
    { key: 'active',    label: 'Active',    hint: 'Delay is live' },
    { key: 'error',     label: 'Error',     hint: 'A destination dropped while publishing' }
  ];

  const ANCHORS = [
    'top-left', 'top', 'top-right',
    'left', 'center', 'right',
    'bottom-left', 'bottom', 'bottom-right'
  ];

  // Animation library. is_loop = continuous (duration is a tempo);
  // one-shots play once on state entry (duration is a length).
  const ANIMS = [
    // `plain`: no strength to set (a fade is a fade).
    { key: 'instant',     label: 'None',        loop: false, plain: true },
    { key: 'fade',        label: 'Fade',        loop: false, plain: true },
    { key: 'slide-up',    label: 'Slide up',    loop: false },
    { key: 'slide-down',  label: 'Slide down',  loop: false },
    { key: 'slide-left',  label: 'Slide left',  loop: false },
    { key: 'slide-right', label: 'Slide right', loop: false },
    { key: 'scale-in',    label: 'Pop in',      loop: false },
    // `over`: plays on a layer that is already there, on top of how it came
    // in. The ones that move it (`moves`) add to that motion.
    { key: 'pulse',       label: 'Pulse',       loop: true, over: true, moves: true },
    { key: 'breathe',     label: 'Breathe',     loop: true, over: true },
    { key: 'glow',        label: 'Glow',        loop: true, over: true },
    { key: 'flash',       label: 'Flash',       loop: false, over: true },
    { key: 'shake',       label: 'Shake',       loop: false, over: true, moves: true },
    { key: 'glitch',      label: 'Glitch',      loop: false, over: true, moves: true },
    // The alerts themes' motions, for any layer: drawn on from the left,
    // opened like a shutter, grown from a dot, stamped down, boinged out.
    { key: 'wipe',        label: 'Wipe on',     loop: false, plain: true },
    { key: 'shutter',     label: 'Shutter',     loop: false, plain: true },
    { key: 'grow',        label: 'Grow from a dot', loop: false, plain: true },
    { key: 'stamp',       label: 'Stamp',       loop: false },
    { key: 'boing',       label: 'Boing',       loop: false },
    // Words only: scrambled letters that settle, or typed one at a time.
    { key: 'decode',      label: 'Decode',      loop: false, plain: true, words: true },
    { key: 'typewriter',  label: 'Typewriter',  loop: false, plain: true, words: true }
  ];
  // The layers with words those two can change.
  const WORD_KINDS = ['StatePill', 'Text', 'Banner'];

  const EASINGS = [
    { key: 'linear',      css: 'linear' },
    { key: 'ease-out',    css: 'cubic-bezier(.2,.7,.2,1)' },
    { key: 'ease-in',     css: 'cubic-bezier(.5,0,.75,0)' },
    { key: 'ease-in-out', css: 'cubic-bezier(.65,0,.35,1)' },
    { key: 'spring',      css: 'cubic-bezier(.16,1,.3,1)' },
    { key: 'sharp',       css: 'cubic-bezier(.8,0,.2,1)' }
  ];

  // /state fields a data widget can bind to. value() pulls a display
  // number; unit is the default suffix the widget shows.
  const BINDINGS = {
    target_delay_ms: { label: 'Delay (active)',  unit: 's', kind: 'sec' },
    armed_delay_ms:  { label: 'Armed delay',     unit: 's', kind: 'sec' },
    buffer_fill_ms:  { label: 'Buffer fill',     unit: 's', kind: 'sec' },
    bitrate_kbps:    { label: 'Bitrate',         unit: 'kbps', kind: 'int' },
    cuts:            { label: 'Cut count',       unit: '', kind: 'int' },
    dest_alive:      { label: 'Destinations up', unit: '', kind: 'int' }
  };

  // Widget catalogue. `fields` lists which editable controls the Studio
  // property panel shows for this kind beyond the universal ones
  // (anchor/offset/size + per-state visible/color/opacity/anim).
  const KINDS = [
    { key: 'DelayReadout',      label: 'Delay readout',  group: 'data',  fields: ['bind', 'font', 'unit'] },
    { key: 'StatePill',         label: 'State pill',      group: 'data',  fields: ['font', 'text'] },
    { key: 'BufferBar',         label: 'Buffer bar',      group: 'data',  fields: [], size: 'box' },
    { key: 'BufferRing',        label: 'Buffer ring',     group: 'data',  fields: ['font'], size: 'square' },
    { key: 'BitrateMeter',      label: 'Graph meter',     group: 'data',  fields: ['bind'], size: 'box' },
    { key: 'DestinationStatus', label: 'Destinations',    group: 'data',  fields: [] },
    { key: 'CutCounter',        label: 'Cut counter',     group: 'data',  fields: ['font', 'text'] },
    { key: 'SessionElapsed',    label: 'Session timer',   group: 'data',  fields: ['font'] },
    // Goals and timers (the app's goals.rs): which one a widget shows is its
    // `goal` / `timer`, blank for the first. A goal bar resizes by its box,
    // a timer by its font, like the other text widgets.
    { key: 'Goal',              label: 'Goal bar',        group: 'stream', fields: ['goal'], size: 'box' },
    { key: 'Timer',             label: 'Timer',           group: 'stream', fields: ['timer', 'font'] },
    // The pins their step lets on stream (the app's pins.rs): a stack of
    // cards, as wide as its box.
    { key: 'Pins',              label: 'Pins',            group: 'stream', fields: ['font'], size: 'width' },
    // Chat on stream (the app's chat_log.rs and votes.rs): the lines as they
    // are said, the one the streamer picked, and what chat is voting on.
    { key: 'Chat',              label: 'Chat',            group: 'stream', fields: ['font'], size: 'box' },
    { key: 'ChatFeature',       label: 'Featured message', group: 'stream', fields: ['font'], size: 'width' },
    { key: 'Vote',              label: 'Chat vote',       group: 'stream', fields: ['font'], size: 'width' },
    { key: 'Text',              label: 'Text',            group: 'deco',  fields: ['font', 'text'] },
    { key: 'Icon',              label: 'Icon',            group: 'deco',  fields: ['icon'], size: 'square' },
    { key: 'Shape',             label: 'Shape',           group: 'deco',  fields: ['shape'], size: 'box' },
    { key: 'Divider',           label: 'Divider',         group: 'deco',  fields: [], size: 'box' },
    { key: 'CornerFrame',       label: 'Corner frame',    group: 'deco',  fields: [], full: true },
    { key: 'PulsingDot',        label: 'Pulsing dot',     group: 'ambient', fields: [], size: 'square' },
    { key: 'Heartbeat',         label: 'Heartbeat ring',  group: 'ambient', fields: [], size: 'square' },
    { key: 'Banner',            label: 'Lower-third',     group: 'ambient', fields: ['font', 'text'] },
    { key: 'EdgeAccent',        label: 'Edge accent',     group: 'ambient', fields: [], full: true, cost: 'mid' },
    { key: 'BackgroundTint',    label: 'Background wash', group: 'ambient', fields: [], full: true, cost: 'mid' },
    { key: 'LiquidFill',        label: 'Liquid fill',     group: 'ambient', fields: [], full: true, cost: 'mid' },
    { key: 'Image',             label: 'Image',           group: 'media', fields: ['src'], size: 'width' },
    { key: 'AlertCard',         label: 'Alert card',      group: 'alert', fields: ['card'], size: 'box' },
    { key: 'CustomHTML',        label: 'Custom HTML',     group: 'power', fields: ['custom'], size: 'box', cost: 'opt' }
  ];

  // What of its size (w.size) a layer is drawn by: 'box' (both), 'width' (as
  // tall as what is in it), 'square' (one number), or '' (its words' size,
  // or the whole screen). Text and an Image go by how they are set.
  function sizing(w) {
    if (w.kind === 'Text') return w.fit || w.wrap ? 'width' : '';
    if (w.kind === 'Image' && w.cover) return 'box';
    return kindOf(w).size || '';
  }
  function kindOf(w) { return KINDS.find(function (k) { return k.key === w.kind; }) || {}; }

  const ICONS = ['bolt', 'eye', 'star', 'clock', 'shield', 'dot', 'live', 'wifi', 'alert', 'play'];

  // Fonts a text widget can use, from Google Fonts (as the alerts page offers
  // them), each with the weights it has: a one-weight font asks for none.
  const FONTS = {
    'Inter': 'wght@400;500;600;700;800', 'Poppins': 'wght@400;600;700;800', 'Montserrat': 'wght@400;600;700;800',
    'Fredoka': 'wght@400;600;700', 'Rubik': 'wght@400;600;700;800', 'Bebas Neue': '', 'Oswald': 'wght@400;600;700',
    'Bangers': '', 'Orbitron': 'wght@400;600;700;800', 'Press Start 2P': '', 'Permanent Marker': '',
    'Roboto Mono': 'wght@400;600;700', 'Chakra Petch': 'wght@400;500;600;700', 'Playfair Display': 'wght@400;700',
    'Special Elite': ''
  };
  // The PC's own font (Segoe UI on Windows), which loads from nowhere.
  const SYSTEM_FONT = 'system';
  function fontLink(families) {
    if (!families.length) return '';
    const q = families.map(function (name) {
      return 'family=' + name.split(' ').join('+') + (FONTS[name] ? ':' + FONTS[name] : '');
    }).join('&');
    return '<link rel="stylesheet" href="https://fonts.googleapis.com/css2?' + q + '&display=swap">\n';
  }
  // A colour as the page can use it: a theme token (@live) is the theme's.
  function themed(c, theme) {
    if (typeof c !== 'string' || c.charAt(0) !== '@') return c;
    return Object.assign(defaultTheme(), theme || {})[c.slice(1)] || c;
  }
  // `#rrggbb` at `alpha`, for backgrounds that let the scene show through.
  function rgba(hex, alpha) {
    const m = /^#([0-9a-f]{6})$/i.exec(hex || '');
    if (!m) return hex || 'transparent';
    const n = parseInt(m[1], 16);
    return 'rgba(' + (n >> 16) + ',' + ((n >> 8) & 255) + ',' + (n & 255) + ',' + r(Math.max(0, Math.min(1, alpha))) + ')';
  }
  const SHAPES = ['rect', 'card', 'circle', 'pill', 'line'];

  // ---- Chat layers: what the Studio offers, and the marks they draw ----
  const CHAT_KINDS = ['Chat', 'ChatFeature', 'Vote'];
  const CHAT_LOOKS = [{ key: 'clean', label: 'Clean' }, { key: 'cards', label: 'Bubbles' }, { key: 'panel', label: 'Panel' }];
  const CHAT_IN = [{ key: 'up', label: 'Rise' }, { key: 'side', label: 'Slide in' }, { key: 'pop', label: 'Pop' }, { key: 'fade', label: 'Fade' }, { key: 'none', label: 'Just appear' }];
  const CHAT_OUT = [{ key: 'fade', label: 'Fade' }, { key: 'side', label: 'Slide out' }, { key: 'shrink', label: 'Shrink' }, { key: 'none', label: 'Just go' }];
  // Each platform's colour and mark, and each role's: a glyph cut from its
  // colour (24 box).
  const CHAT_MARKS = {
    p: {
      twitch: ['#a970ff', 'M4.3 3 3 6.4V19h4.4v2.4h2.4L12.2 19h3.6l4.9-4.9V3zm14.8 10.4-2.8 2.8h-4.4l-2.4 2.4v-2.4H5.8V4.6h13.3zM15.2 7.3h1.6v4.8h-1.6zm-4.4 0h1.6v4.8h-1.6z'],
      kick: ['#53fc18', 'M4 3h5v5h2V6h2V4h2V3h5v6h-2v2h-2v2h2v2h2v6h-5v-1h-2v-2h-2v-2H9v5H4z'],
      youtube: ['#ff4e45', 'M21.6 7.2a2.5 2.5 0 0 0-1.8-1.8C18.2 5 12 5 12 5s-6.2 0-7.8.4A2.5 2.5 0 0 0 2.4 7.2 26 26 0 0 0 2 12c0 1.7.1 3.3.4 4.8a2.5 2.5 0 0 0 1.8 1.8c1.6.4 7.8.4 7.8.4s6.2 0 7.8-.4a2.5 2.5 0 0 0 1.8-1.8c.3-1.5.4-3.1.4-4.8s-.1-3.3-.4-4.8zM10 15.1V8.9l5.3 3.1z'],
      tiktok: ['#25f4ee', 'M12.53.02C13.84 0 15.14.01 16.44 0c.08 1.53.63 3.09 1.75 4.17 1.12 1.11 2.7 1.62 4.24 1.79v4.03c-1.44-.05-2.89-.35-4.2-.97-.57-.26-1.1-.59-1.62-.93-.01 2.92.01 5.84-.02 8.75-.08 1.4-.54 2.79-1.35 3.94-1.31 1.92-3.58 3.17-5.91 3.21-1.43.08-2.86-.31-4.08-1.03-2.02-1.19-3.44-3.37-3.65-5.71-.02-.5-.03-1-.01-1.49.18-1.9 1.12-3.72 2.58-4.96 1.66-1.44 3.98-2.13 6.15-1.72.02 1.48-.04 2.96-.04 4.44-.99-.32-2.15-.23-3.02.37-.63.41-1.11 1.04-1.36 1.75-.21.51-.15 1.07-.14 1.61.24 1.64 1.82 3.02 3.5 2.87 1.12-.01 2.19-.66 2.77-1.61.19-.33.4-.67.41-1.06.1-1.79.06-3.57.07-5.36.01-4.03-.01-8.05.02-12.07z']
    },
    r: {
      broadcaster: ['#ff6b6b', 'M2 7.5A1.5 1.5 0 0 1 3.5 6h10A1.5 1.5 0 0 1 15 7.5v9a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 2 16.5zM16 10.2l5-3v9.6l-5-3z'],
      mod: ['#3ddc84', 'M12 2 4 5v6.1c0 5 3.4 9.4 8 10.9 4.6-1.5 8-5.9 8-10.9V5z'],
      vip: ['#ff7ad1', 'M12 2.5 21.5 12 12 21.5 2.5 12z'],
      sub: ['#b99aff', 'm12 2 3.1 6.3 6.9 1-5 4.9 1.2 6.8L12 17.8 5.8 21l1.2-6.8-5-4.9 6.9-1z']
    }
  };
  function maskUrl(path) {
    return 'url("data:image/svg+xml,%3Csvg xmlns=\'http://www.w3.org/2000/svg\' viewBox=\'0 0 24 24\'%3E%3Cpath fill-rule=\'evenodd\' d=\'' + path + '\'/%3E%3C/svg%3E")';
  }
  function oneOf(list, key) { return list.some(function (x) { return x.key === key; }) ? key : list[0].key; }
  // What a chat layer's script needs to know, as its data attribute.
  function chatRules(w) {
    return JSON.stringify({
      stay: Math.max(0, +w.stay || 0),
      shield: w.shield ? Math.max(1, Math.min(30, +w.shield_secs || 4)) : 0,
      deleted: ['vanish', 'note', 'cover'].indexOf(w.deleted) >= 0 ? w.deleted : 'vanish',
      gone: w.gone_text || 'message deleted',
      top: !!w.from_top, reply: !w.noreplies, cmds: !!w.show_commands, bots: !!w.show_bots,
      skip: Object.keys(CHAT_MARKS.p).filter(function (p) { return w['no_' + p]; }),
      count: w.count === 'votes' || w.count === 'both' ? w.count : 'percent'
    });
  }
  // How a line, a card or a vote comes in and goes: the keyframes of both,
  // named after the layer, since each has its own.
  const CHAT_MOVES = {
    up: 'opacity:0;transform:translateY(.7em)', side: 'opacity:0;transform:translateX(-1.6em)',
    pop: 'opacity:0;transform:scale(.8)', shrink: 'opacity:0;transform:scale(.9)', fade: 'opacity:0', none: ''
  };
  function chatMoves(w, sel) {
    const n = cssId(w.id), comes = oneOf(CHAT_IN, w.comes), goes = oneOf(CHAT_OUT, w.goes);
    return '@keyframes ic-ci-' + n + '{from{' + CHAT_MOVES[comes] + '}}@keyframes ic-co-' + n + '{to{' + CHAT_MOVES[goes] + '}}' +
      (comes === 'none' ? '' : sel + '.new{animation:ic-ci-' + n + ' .42s ' + (comes === 'pop' ? 'cubic-bezier(.34,1.4,.64,1)' : 'cubic-bezier(.16,1,.3,1)') + ' both}') +
      (goes === 'none' ? '' : sel + '.bye{animation:ic-co-' + n + ' .3s cubic-bezier(.4,0,1,1) both}');
  }
  // What a chat line and the featured message share: the platform's mark,
  // the role's, the name, the words and their emotes.
  function chatParts(w, id) {
    const mark = 'display:inline-block;width:.84em;height:.84em;margin-right:.32em;vertical-align:-.07em;';
    const names = w.names === 'platform' ? 'var(--pc)' : w.names === 'one' ? 'currentColor' : 'var(--nc,currentColor)';
    let css = id + ' .nm,' + id + ' .tx,' + id + ' .rp{unicode-bidi:isolate}' + id + ' .pm{' + mark + 'background:var(--pc);-webkit-mask:var(--pm) center/contain no-repeat;mask:var(--pm) center/contain no-repeat}' +
      id + ' .rb{' + mark + 'background:var(--rc);-webkit-mask:var(--ri) center/contain no-repeat;mask:var(--ri) center/contain no-repeat}' +
      id + ' [data-r=""] .rb' + (w.nobadges ? ',' + id + ' .rb' : '') + (w.nomarks ? ',' + id + ' .pm' : '') + '{display:none}' +
      id + ' .nm{font-weight:800;color:' + names + '}' +
      id + ' .tx{color:' + resolveColor(w.ink || '@ink') + '}' +
      id + ' .em{height:1.5em;width:auto;max-width:6em;margin:-.28em .04em;vertical-align:middle;object-fit:contain}' +
      id + ' .rp{display:block;font-size:.7em;font-weight:600;opacity:.72;color:' + resolveColor(w.ink || '@ink') + ';white-space:nowrap;overflow:hidden;text-overflow:ellipsis}' +
      id + ' .rp::before{content:"";display:inline-block;width:1em;height:1em;margin-right:.35em;vertical-align:-.14em;background:currentColor;' +
      '-webkit-mask:' + maskUrl(REPLY_MARK) + ' center/contain no-repeat;mask:' + maskUrl(REPLY_MARK) + ' center/contain no-repeat}';
    Object.keys(CHAT_MARKS.p).forEach(function (p) { css += id + ' [data-p="' + p + '"]{--pc:' + CHAT_MARKS.p[p][0] + ';--pm:' + maskUrl(CHAT_MARKS.p[p][1]) + '}'; });
    Object.keys(CHAT_MARKS.r).forEach(function (k) { css += id + ' [data-r="' + k + '"]{--rc:' + CHAT_MARKS.r[k][0] + ';--ri:' + maskUrl(CHAT_MARKS.r[k][1]) + '}'; });
    return css;
  }
  const REPLY_MARK = 'M10 8V3L2 11l8 8v-5c5.5 0 9 1.8 11.5 5.5C20.5 13.5 17 8.5 10 8z';
  const CHAT_SHADOW = 'text-shadow:0 1px 2px rgba(0,0,0,.75),0 0 14px rgba(0,0,0,.45)';
  function chatCard(w, theme, dflt) { return rgba(themed(w.track || '#0a0c10', theme), w.trackOpacity != null ? +w.trackOpacity : dflt); }

  // ---- Defaults ----

  function defaultWidget(kind, id) {
    const k = KINDS.find(function (x) { return x.key === kind; }) || KINDS[0];
    const SIZES = {
      Icon: { w: 48, h: 48 }, PulsingDot: { w: 16, h: 16 }, BufferRing: { w: 120, h: 120 },
      Heartbeat: { w: 110, h: 110 }, BitrateMeter: { w: 180, h: 36 }, BufferBar: { w: 180, h: 10 },
      Shape: { w: 120, h: 60 }, Divider: { w: 160, h: 2 }, Image: { w: 200, h: 200 }, CustomHTML: { w: 320, h: 120 },
      AlertCard: { w: 1120, h: 360 },
      Goal: { w: 460, h: 14 }, Pins: { w: 380, h: 60 },
      Chat: { w: 460, h: 540 }, ChatFeature: { w: 760, h: 120 }, Vote: { w: 440, h: 260 }
    };
    const w = {
      id: id,
      kind: kind,
      anchor: k.full ? 'center' : 'top-left',
      offset: { x: 96, y: 62 },
      size: SIZES[kind] || { w: 200, h: 80 },
      font_px: 34,
      bind: kind === 'DelayReadout' ? 'target_delay_ms' : (kind === 'BitrateMeter' ? 'bitrate_kbps' : 'target_delay_ms'),
      unit: 's',
      icon: 'bolt',
      shape: 'rect',
      src: '',
      base: { color: '#5ac8fa', opacity: 1, text: null, anim: { style: 'fade', duration_ms: 400, easing: 'ease-out', delay_ms: 0 } },
      states: { idle: { visible: false } },
      custom: kind === 'CustomHTML' ? defaultCustom() : null
    };
    if (kind === 'StatePill' || kind === 'Text') { w.base.text = 'DELAY'; }
    // The meter smooths its line by default so a steady signal reads calm
    // (0 = raw/jittery, ~1 = glassy). Tunable in the Studio.
    if (kind === 'BitrateMeter') { w.smooth = 0.6; }
    // Goals, timers, pins and chat are about the stream, not the delay: they
    // show in every state, and don't fade in again each time it changes.
    if (kind === 'Goal' || kind === 'Timer' || kind === 'Pins' || CHAT_KINDS.indexOf(kind) >= 0) {
      w.states = {};
      w.base.anim = { style: 'instant', duration_ms: 400, easing: 'ease-out', delay_ms: 0 };
      w.goal = ''; w.timer = ''; w.always = true;
    }
    if (kind === 'Pins') { w.font_px = 26; w.base.color = '@accent'; }
    // Where each usually goes: chat in a bottom corner, the message picked
    // at the bottom in the middle (from the middle to its left edge), a vote
    // in a top corner.
    if (kind === 'Chat') { w.font_px = 26; w.base.color = '@accent'; w.look = 'clean'; w.anchor = 'bottom-left'; w.offset = { x: 96, y: 62 }; }
    if (kind === 'ChatFeature') { w.font_px = 36; w.base.color = '@accent'; w.anchor = 'bottom'; w.offset = { x: -380, y: 90 }; w.comes = 'pop'; }
    if (kind === 'Vote') { w.font_px = 26; w.base.color = '@accent'; w.anchor = 'top-right'; w.offset = { x: 96, y: 62 }; w.comes = 'side'; }
    if (kind === 'Timer') { w.font_px = 72; w.end = ''; w.base.color = '@ink'; }
    // An alert card comes in and goes its theme's way, by itself: the layer
    // itself just stays (see ALERT_THEMES).
    if (kind === 'AlertCard') {
      w.card = { theme: 'island' }; w.always = true; w.states = {};
      w.base.anim = { style: 'instant', duration_ms: 400, easing: 'ease-out', delay_ms: 0 };
    }
    // A goal bar fills from the accent into green, with a light passing over.
    if (kind === 'Goal') Object.assign(w.base, { color: '@accent', grad: '@live', grad_anim: 'shine', grad_speed: 4.5, grad_angle: 90 });
    return w;
  }

  // How a part of a goal or timer overlay arrives when the overlay opens (a
  // scene switch in OBS): one after another, `n` steps in. It plays once:
  // the same in every state, so the delay changing never replays it.
  // (At the shared strength: a tuned one bakes keyframes per state, and a
  // new name in each state would replay the entrance at every change.)
  function arrive(n) { return { style: 'slide-up', duration_ms: 560, easing: 'spring', delay_ms: n * 90 }; }
  // The card behind a goal or a timer: dark glass the scene shows through.
  function backCard(id, anchor, offset, size) {
    const w = defaultWidget('Shape', id);
    w.states = {}; w.always = true; w.shape = 'card';
    w.anchor = anchor; w.offset = offset; w.size = size;
    w.base.color = '#0a0c10'; w.base.opacity = 0.62; w.base.anim = arrive(0);
    return w;
  }
  // A layer of words on stream at all times: a goal's name or its numbers.
  function streamText(id, text, o) {
    const w = defaultWidget('Text', id);
    w.states = {}; w.always = true;
    w.base.anim = arrive(o.step || 1);
    w.base.text = text; w.anchor = o.anchor; w.offset = o.offset;
    w.font_px = o.font_px; w.font_weight = '700'; w.base.color = o.color;
    if (o.uppercase) { w.uppercase = true; w.letter_spacing = 3; }
    return w;
  }

  // An overlay for one goal or one timer, ready to save: what the dashboard
  // makes when it is first put on stream. Each part is its own layer, to
  // move, restyle or delete: a goal's bar, its name and its numbers; a
  // timer's name and its clock.
  function trackerDoc(kind, id, name) {
    const d = defaultDoc(name);
    d.purpose = 'goals';
    if (kind === 'Goal') {
      // Bottom centre. Centre anchors start at the middle, so each part is
      // half its width back; the numbers end where the bar does (960 - 310
      // from the right edge).
      const bar = defaultWidget('Goal', 'w4');
      bar.goal = id; bar.anchor = 'bottom'; bar.offset = { x: -310, y: 72 }; bar.size = { w: 620, h: 14 };
      bar.base.anim = arrive(3);
      d.widgets.push(backCard('w1', 'bottom', { x: -340, y: 48 }, { w: 680, h: 96 }),
        streamText('w2', '{{goal.' + id + '.name}}', { anchor: 'bottom', offset: { x: -310, y: 98 }, font_px: 26, color: '@ink', step: 1 }),
        streamText('w3', '{{goal.' + id + '}} / {{goal.' + id + '.target}}', { anchor: 'bottom-right', offset: { x: 650, y: 98 }, font_px: 26, color: '@accent', step: 2 }),
        bar);
    } else {
      // Top right, the name over the clock.
      const clock = defaultWidget('Timer', 'w3');
      clock.timer = id; clock.anchor = 'top-right'; clock.offset = { x: 64, y: 82 }; clock.base.anim = arrive(2);
      d.widgets.push(backCard('w1', 'top-right', { x: 40, y: 36 }, { w: 340, h: 140 }),
        streamText('w2', '{{timer.' + id + '.name}}', { anchor: 'top-right', offset: { x: 66, y: 56 }, font_px: 20, color: '@ink', uppercase: true, step: 1 }),
        clock);
    }
    return d;
  }

  // The alerts page's themes, each a built-in alert design: its card, as a
  // layer, at the bottom of the screen, where the alerts page put it. Each
  // keeps its theme's own motion; everything about it can be changed, and
  // anything can go around it.
  const ALERT_THEMES = ['island', 'signal', 'banner', 'bubble', 'minimal', 'paper', 'cinema'];
  // One theme's card as a single Alert card layer: the alerts page's own
  // card, with its look (what a look from before designs becomes).
  function alertCardDoc(theme) {
    const d = defaultDoc(theme.charAt(0).toUpperCase() + theme.slice(1));
    d.purpose = 'alerts';
    const w = defaultWidget('AlertCard', 'w1');
    w.card = { theme: theme }; w.anchor = 'bottom'; w.offset = { x: -560, y: 36 };
    d.widgets.push(w);
    return d;
  }

  // A ready-made alert design's layer, at the bottom of the screen (x from
  // the middle to its left edge, y up from the bottom): it waits hidden,
  // and comes in its own way (`anim`, `ms`, after `delay`) as an alert plays.
  function alertLayer(kind, id, o) {
    const w = defaultWidget(kind, id);
    w.always = true; w.states = { idle: { visible: false } };
    w.anchor = 'bottom'; w.offset = { x: o.x, y: o.y };
    if (o.w) w.size = { w: o.w, h: o.h || w.size.h };
    w.base.color = o.color || '@accent';
    if (o.op != null) w.base.opacity = o.op;
    w.base.anim = { style: o.anim || 'fade', duration_ms: o.ms || 450, easing: o.ease || 'spring', delay_ms: o.delay || 0 };
    ['name', 'radius', 'border', 'border_color', 'shadow', 'shape', 'nopic', 'with_message'].forEach(function (k) { if (o[k] != null) w[k] = o[k]; });
    return w;
  }
  // The alert's picture, filling its box.
  function alertPicture(id, o) {
    const w = alertLayer('Image', id, o);
    w.src = '{{alert.image}}'; w.cover = true;
    return w;
  }
  // What the alert says (`text`), kept inside its width: long words shrink.
  function alertWords(id, text, o) {
    const w = alertLayer('Text', id, Object.assign({ h: Math.round(o.px * 1.15) }, o));
    w.base.text = text; w.fit = true; w.text_align = o.align || 'left';
    w.font_px = o.px; w.font_family = o.font; w.font_weight = String(o.weight || 700);
    if (o.caps) { w.uppercase = true; w.letter_spacing = o.ls != null ? o.ls : 2; }
    else if (o.ls != null) w.letter_spacing = o.ls;
    return w;
  }
  // The viewer's own words (a cheer's or a resub's), over the card: up to
  // three lines in its width, and only there when the alert has some.
  function alertMessage(id, o) {
    const w = alertWords(id, '{{alert.message}}', Object.assign({ name: 'Message', px: 22, weight: 500, color: '#ffffff', align: 'center', with_message: true, delay: 650 }, o));
    delete w.fit; w.wrap = true;
    return w;
  }
  // Each ready-made design: its sound, its colours (accent, words) and its
  // layers.
  const ALERT_LOOKS = {
    island: { sound: 'chime', accent: '#5ac8fa', ink: '#ffffff', layers: function () { return [
      alertLayer('Shape', 'w1', { name: 'Card', x: -300, y: 64, w: 600, h: 96, color: '#000000', op: 0.96, radius: 48, border: 1, border_color: '#2a2d33', shadow: true, anim: 'grow', ms: 800 }),
      alertPicture('w2', { x: -286, y: 78, w: 68, h: 68, radius: 34, anim: 'scale-in', ms: 420, delay: 320 }),
      alertWords('w3', '{{alert.title}}', { nopic: 84, x: -202, y: 118, w: 430, px: 17, font: 'Inter', weight: 500, color: '#9aa0a8', delay: 360 }),
      alertWords('w4', '{{alert.text}}', { nopic: 84, x: -202, y: 80, w: 430, px: 30, font: 'Inter', color: '@ink', delay: 420 }),
      alertLayer('PulsingDot', 'w5', { name: 'Live dot', x: 256, y: 105, w: 14, h: 14, delay: 520 }),
      alertMessage('w6', { x: -300, y: 174, w: 600, font: 'Inter' })
    ]; } },
    signal: { sound: 'zap', accent: '#3ee0c5', ink: '#eef4ff', layers: function () { return [
      alertLayer('Shape', 'w1', { name: 'Panel', x: -320, y: 60, w: 640, h: 116, color: '#0b0f14', op: 0.88, radius: 0, border: 2, border_color: '@accent', anim: 'wipe', ms: 450, ease: 'sharp' }),
      alertLayer('Shape', 'w2', { name: 'Edge', x: -320, y: 60, w: 8, h: 116, radius: 0, anim: 'shutter', ms: 300, delay: 250 }),
      alertPicture('w3', { x: -296, y: 76, w: 84, h: 84, radius: 0, border: 2, border_color: '@accent', delay: 350 }),
      alertWords('w4', '{{alert.title}}', { nopic: 100, x: -196, y: 128, w: 470, px: 15, font: 'Roboto Mono', weight: 600, color: '@accent', caps: true, ls: 4, delay: 300 }),
      alertWords('w5', '{{alert.text}}', { nopic: 100, x: -196, y: 78, w: 470, px: 38, font: 'Chakra Petch', color: '@ink', anim: 'decode', ms: 700, delay: 380 }),
      alertMessage('w6', { x: -320, y: 190, w: 640, font: 'Chakra Petch', align: 'left' })
    ]; } },
    banner: { sound: 'fanfare', accent: '#fcd34d', ink: '#0b0d12', layers: function () { return [
      alertLayer('Shape', 'w1', { name: 'Band', x: -350, y: 60, w: 700, h: 112, radius: 0, shadow: true, anim: 'wipe', ms: 500, ease: 'sharp' }),
      alertLayer('Shape', 'w2', { name: 'Title tag', nopic: 104, x: -232, y: 126, w: 250, h: 34, color: '@ink', radius: 0, anim: 'wipe', ms: 350, ease: 'sharp', delay: 250 }),
      alertPicture('w3', { x: -336, y: 72, w: 88, h: 88, radius: 0, border: 3, border_color: '@ink', delay: 300 }),
      alertWords('w4', '{{alert.title}}', { nopic: 104, x: -222, y: 129, w: 230, px: 24, font: 'Bebas Neue', weight: 400, color: '@accent', ls: 3, shadow: false, delay: 380 }),
      alertWords('w5', '{{alert.text}}', { nopic: 104, x: -232, y: 64, w: 560, px: 58, font: 'Bebas Neue', weight: 400, color: '@ink', ls: 1, shadow: false, anim: 'slide-right', ms: 420, delay: 300 }),
      alertMessage('w6', { x: -350, y: 186, w: 700, font: 'Inter', align: 'left' })
    ]; } },
    bubble: { sound: 'pop', accent: '#a78bfa', ink: '#1b1d24', layers: function () { return [
      alertLayer('Shape', 'w1', { name: 'Bubble', x: -300, y: 70, w: 600, h: 118, color: '#ffffff', radius: 46, shadow: true, anim: 'boing', ms: 700 }),
      alertLayer('Shape', 'w2', { name: 'Tail', x: -262, y: 50, w: 26, h: 26, color: '#ffffff', shape: 'circle', anim: 'boing', ms: 500, delay: 120 }),
      alertLayer('Shape', 'w3', { name: 'Small tail', x: -284, y: 34, w: 14, h: 14, color: '#ffffff', shape: 'circle', anim: 'boing', ms: 500, delay: 180 }),
      alertPicture('w4', { x: -284, y: 86, w: 86, h: 86, radius: 43, border: 4, border_color: '@accent', anim: 'scale-in', ms: 400, delay: 250 }),
      alertWords('w5', '{{alert.title}}', { nopic: 102, x: -182, y: 136, w: 440, px: 18, font: 'Fredoka', weight: 600, color: '@accent', caps: true, ls: 1, shadow: false, delay: 300 }),
      alertWords('w6', '{{alert.text}}', { nopic: 102, x: -182, y: 86, w: 440, px: 36, font: 'Fredoka', color: '@ink', shadow: false, anim: 'slide-up', delay: 340 }),
      alertMessage('w7', { x: -300, y: 202, w: 600, font: 'Fredoka' })
    ]; } },
    minimal: { sound: 'blip', accent: '#5ac8fa', ink: '#ffffff', layers: function () { return [
      alertLayer('Shape', 'w1', { name: 'Line', x: -300, y: 70, w: 5, h: 104, radius: 3, anim: 'shutter', ms: 400 }),
      alertPicture('w2', { x: -282, y: 76, w: 92, h: 92, radius: 14, delay: 200 }),
      alertWords('w3', '{{alert.title}}', { nopic: 108, x: -174, y: 140, w: 500, px: 16, font: 'Inter', weight: 700, color: '@accent', caps: true, ls: 4, anim: 'slide-right', delay: 150 }),
      alertWords('w4', '{{alert.text}}', { nopic: 108, x: -174, y: 78, w: 500, px: 48, font: 'Inter', weight: 800, color: '@ink', anim: 'slide-right', ms: 500, delay: 230 }),
      alertMessage('w5', { x: -300, y: 188, w: 600, font: 'Inter', align: 'left' })
    ]; } },
    paper: { sound: 'whoosh', accent: '#e2553d', ink: '#1d1a16', layers: function () { return [
      alertLayer('Shape', 'w1', { name: 'Paper', x: -310, y: 62, w: 620, h: 128, color: '#f4efe4', radius: 3, shadow: true, anim: 'stamp', ms: 450 }),
      alertLayer('Shape', 'w2', { name: 'Tape', x: -65, y: 176, w: 130, h: 30, op: 0.85, radius: 2, anim: 'stamp', ms: 350, delay: 250 }),
      alertPicture('w3', { x: -292, y: 80, w: 92, h: 92, radius: 2, border: 5, border_color: '#ffffff', shadow: true, anim: 'stamp', ms: 400, delay: 150 }),
      alertWords('w4', '{{alert.title}}', { nopic: 112, x: -180, y: 138, w: 440, px: 18, font: 'Special Elite', weight: 400, color: '@accent', caps: true, ls: 2, shadow: false, anim: 'typewriter', ms: 500, delay: 300 }),
      alertWords('w5', '{{alert.text}}', { nopic: 112, x: -180, y: 82, w: 440, px: 40, font: 'Permanent Marker', weight: 400, color: '@ink', shadow: false, anim: 'stamp', ms: 400, delay: 380 }),
      alertMessage('w6', { x: -310, y: 218, w: 620, font: 'Special Elite' })
    ]; } },
    cinema: { sound: 'bell', accent: '#d4b06a', ink: '#f4ede1', layers: function () { return [
      alertLayer('Shape', 'w1', { name: 'Letterbox', x: -380, y: 50, w: 760, h: 150, color: '#0a0908', op: 0.9, radius: 2, anim: 'shutter', ms: 700, ease: 'ease-in-out' }),
      alertLayer('Divider', 'w2', { name: 'Top line', x: -280, y: 180, w: 560, h: 2, ms: 600, delay: 450 }),
      alertLayer('Divider', 'w3', { name: 'Bottom line', x: -280, y: 66, w: 560, h: 2, ms: 600, delay: 450 }),
      alertPicture('w4', { x: -50, y: 214, w: 100, h: 100, radius: 50, border: 2, border_color: '@accent', ms: 600, delay: 300 }),
      alertWords('w5', '{{alert.title}}', { x: -300, y: 146, w: 600, px: 16, font: 'Playfair Display', color: '@accent', caps: true, ls: 6, align: 'center', ms: 600, delay: 500 }),
      alertWords('w6', '{{alert.text}}', { x: -310, y: 86, w: 620, px: 44, font: 'Playfair Display', color: '@ink', align: 'center', ms: 800, delay: 650 }),
      alertMessage('w7', { x: -380, y: 326, w: 760, font: 'Playfair Display', delay: 900 })
    ]; } }
  };
  // A ready-made alert design: the theme built from layers (its shapes, the
  // picture, the title, the words), each to move, restyle or delete. The
  // theme's accent and words colours are the design's own (Theme tab).
  function alertPreset(theme) {
    const look = ALERT_LOOKS[theme] || ALERT_LOOKS.island;
    const d = defaultDoc(theme.charAt(0).toUpperCase() + theme.slice(1));
    d.purpose = 'alerts';
    d.theme.accent = look.accent; d.theme.ink = look.ink;
    d.sound = look.sound;
    d.widgets = look.layers();
    return d;
  }

  // The old card's entrances, as a layer's.
  const LOOK_ENTRANCES = { slide: 'slide-up', pop: 'scale-in', fade: 'fade', zoom: 'scale-in', bounce: 'boing', drop: 'slide-down' };

  // A look from before designs (the alerts page's theme and what was
  // changed on it, or an Alert card layer's) as that theme's ready-made
  // layers, with its colours, font, entrance, sound, size and place carried
  // over. What layers can't be stays a card (null), exactly as it was:
  // custom CSS (written for the card's markup), the picture on top, or a
  // card's colour on a theme with no card (minimal).
  function alertLookDoc(look) {
    if (look.css || look.picture === 'top') return null;
    const d = alertPreset(ALERT_THEMES.indexOf(look.theme) >= 0 ? look.theme : 'island');
    const hex = function (c) { return /^#[0-9a-f]{6}$/i.test(c || '') ? c : ''; };
    const set = function (v) { return v != null && v !== ''; };
    if (hex(look.accent)) d.theme.accent = look.accent;
    if (hex(look.text)) d.theme.ink = look.text;
    if (look.sound) d.sound = look.sound;
    // The card is the first wide shape; shapes painted like it (a bubble's
    // tails) take its new colour too.
    const card = d.widgets.filter(function (w) { return w.kind === 'Shape' && w.size.w >= 300; })[0];
    if (!card && (hex(look.background) || set(look.opacity) || set(look.radius))) return null;
    if (card && LOOK_ENTRANCES[look.animation]) card.base.anim.style = LOOK_ENTRANCES[look.animation];
    if (card) {
      const was = card.base.color;
      d.widgets.forEach(function (w) {
        if (w.kind === 'Shape' && w.base.color === was && hex(look.background)) w.base.color = look.background;
      });
      if (set(look.opacity)) card.base.opacity = Math.max(0, Math.min(100, +look.opacity)) / 100;
      if (set(look.radius)) card.radius = Math.max(0, +look.radius);
    }
    if (FONTS[look.font] != null || look.font === SYSTEM_FONT) {
      d.widgets.forEach(function (w) { if (w.kind === 'Text') w.font_family = look.font; });
    }
    const scale = Math.max(50, Math.min(200, +look.scale || 100)) / 100;
    if (scale !== 1) {
      const sized = function (n) { return Math.round(n * scale); };
      d.widgets.forEach(function (w) {
        w.offset = { x: sized(w.offset.x), y: sized(w.offset.y) };
        w.size = { w: sized(w.size.w), h: sized(w.size.h) };
        ['font_px', 'radius', 'border', 'nopic', 'letter_spacing'].forEach(function (k) { if (w[k] != null) w[k] = sized(w[k]); });
      });
    }
    placeAlertLayers(d.widgets, look.position, look.align);
    return d;
  }

  // Move a ready-made design's layers (made at the bottom middle) to the
  // top or the middle of the screen, or to its left or right side, as one
  // piece, the old card's margin from the edge kept. The viewer's message
  // isn't always there: it doesn't count in the piece's size, and from the
  // top it goes under the card.
  function placeAlertLayers(widgets, position, align) {
    const vert = position === 'top' ? 'top' : position === 'middle' ? '' : 'bottom';
    const side = align === 'left' || align === 'right' ? align : '';
    if (vert === 'bottom' && !side) return;
    const card = widgets.filter(function (w) { return !w.with_message; });
    const left = Math.min.apply(null, card.map(function (w) { return w.offset.x; }));
    const right = Math.max.apply(null, card.map(function (w) { return w.offset.x + w.size.w; }));
    const low = Math.min.apply(null, card.map(function (w) { return w.offset.y; }));
    const high = Math.max.apply(null, card.map(function (w) { return w.offset.y + w.size.h; }));
    const margin = 36, gap = 12, half = Math.round((high - low) / 2);
    widgets.forEach(function (w) {
      let x = w.offset.x, y = w.offset.y;
      if (side === 'left') x = margin + (w.offset.x - left);
      if (side === 'right') x = margin + (right - w.offset.x - w.size.w);
      // From the top or the middle: what was highest is nearest the edge,
      // and the message goes under the card, where a long one grows away
      // from it (its top edge is the one that stays put).
      if (vert === 'top') y = w.with_message ? high + gap : low + (high - w.offset.y - w.size.h);
      if (!vert) y = w.with_message ? high - low - half + gap : (high - w.offset.y - w.size.h) - half;
      w.anchor = vert && side ? vert + '-' + side : vert || side || 'center';
      w.offset = { x: x, y: y };
    });
  }

  // An alert design to start from: the alert's picture beside its title and
  // words, on a dark card at the top of the screen. Each part waits hidden
  // and comes in, one after another, when an alert plays.
  function alertDoc(name) {
    const d = defaultDoc(name);
    d.purpose = 'alerts'; d.sound = 'chime';
    const waits = function (w, step) {
      w.always = true; w.states = { idle: { visible: false } }; w.base.anim = arrive(step);
      return w;
    };
    const card = backCard('w1', 'top', { x: -300, y: 90 }, { w: 600, h: 150 });
    const pic = defaultWidget('Image', 'w2');
    pic.src = '{{alert.image}}'; pic.anchor = 'top'; pic.offset = { x: -276, y: 114 }; pic.size = { w: 102, h: 102 };
    const title = streamText('w3', '{{alert.title}}', { anchor: 'top', offset: { x: -152, y: 122 }, font_px: 22, color: '@accent', uppercase: true });
    const words = streamText('w4', '{{alert.text}}', { anchor: 'top', offset: { x: -152, y: 156 }, font_px: 42, color: '@ink' });
    d.widgets.push(waits(card, 0), waits(pic, 1), waits(title, 2), waits(words, 3));
    return d;
  }

  function defaultCustom() {
    return {
      html: '<div class="box">{{phase}} - {{delay}}s</div>',
      css: '.box{font:600 28px Inter,sans-serif;color:#5ac8fa;padding:10px 16px;\n  background:rgba(10,12,16,.6);border-radius:12px}',
      js: '// window.ic is live. Example:\n// ic.onUpdate(s => { /* s.delay, s.phase, s.bufferPct ... */ });'
    };
  }

  function defaultTheme() {
    return { accent: '#5ac8fa', live: '#54e38e', warn: '#ffb73a', error: '#ff5a5a', ink: '#f4f6f9', grey: '#8a8f9a' };
  }
  function defaultDoc(name) {
    return {
      name: name || 'Untitled overlay',
      version: 1,
      canvas: { w: 1920, h: 1080, safe_area: true },
      theme: defaultTheme(),
      widgets: []
    };
  }
  // The CSS custom properties that back the colour tokens (@accent, etc.).
  function themeCss(theme) {
    const t = Object.assign(defaultTheme(), theme || {});
    return 'body{' + Object.keys(t).map(function (k) { return '--ic-' + k + ':' + t[k]; }).join(';') + '}';
  }

  // ---- Small shared helpers (pure) ----

  // NOTE: string-based replaces (split/join), not regex literals. The
  // build-time minifier in build.rs misparses a `/"/g`-style regex (the
  // quote opens a phantom string), so we avoid regex with quote chars in
  // this file's top-level code. Regexes that live inside the String.raw
  // runtime templates are fine - those lines pass through verbatim.
  function esc(s) {
    return String(s == null ? '' : s)
      .split('&').join('&amp;').split('<').join('&lt;')
      .split('>').join('&gt;').split('"').join('&quot;');
  }
  function easingCss(key) {
    const e = EASINGS.find(function (x) { return x.key === key; });
    return e ? e.css : 'ease';
  }
  function anchorAxes(anchor) {
    const parts = anchor.split('-');
    return {
      vert: parts.length === 2 ? parts[0] : (anchor === 'top' || anchor === 'bottom' ? anchor : 'cv'),
      horiz: parts.length === 2 ? parts[1] : (anchor === 'left' || anchor === 'right' ? anchor : 'ch')
    };
  }
  // Just the offset declarations (top/left/right/bottom/margin) for an
  // anchor+offset - used both by the base position and by per-state
  // position overrides (which animate via the `.icw` layout transition).
  function offsetDecls(anchor, off) {
    const a = anchorAxes(anchor);
    let css = '';
    if (a.vert === 'top') css += 'top:' + off.y + 'px;';
    else if (a.vert === 'bottom') css += 'bottom:' + off.y + 'px;';
    else css += 'margin-top:' + off.y + 'px;';
    if (a.horiz === 'left') css += 'left:' + off.x + 'px;';
    else if (a.horiz === 'right') css += 'right:' + off.x + 'px;';
    else css += 'margin-left:' + off.x + 'px;';
    return css;
  }
  function anchorCss(anchor, off) {
    const a = anchorAxes(anchor);
    let css = 'position:fixed;';
    if (a.vert === 'cv') css += 'top:50%;';
    if (a.horiz === 'ch') css += 'left:50%;';
    return css + offsetDecls(anchor, off);
  }

  // ---- Animation keyframes (compositor-only: transform/opacity) ----
  // Emitted only for styles a doc actually uses.

  // Opacity-using keyframes reference var(--ic-op,1) so the per-state opacity
  // the user sets still applies while an opacity animation runs (otherwise the
  // animation would override it and the opacity control would look broken).
  // Parameterised keyframe bodies. `a` is an intensity multiplier (1 = the
  // default look); a state can dial each animation subtle (e.g. .4) or strong
  // (e.g. 2). round() keeps the emitted CSS tidy.
  function r(n) { return Math.round(n * 1000) / 1000; }
  const KEYFRAME_FN = {
    'slide-up': function (a) { return 'from{opacity:0;transform:translateY(' + r(40 * a) + 'px)}to{opacity:var(--ic-op,1);transform:none}'; },
    'slide-down': function (a) { return 'from{opacity:0;transform:translateY(' + r(-40 * a) + 'px)}to{opacity:var(--ic-op,1);transform:none}'; },
    'slide-left': function (a) { return 'from{opacity:0;transform:translateX(' + r(48 * a) + 'px)}to{opacity:var(--ic-op,1);transform:none}'; },
    'slide-right': function (a) { return 'from{opacity:0;transform:translateX(' + r(-48 * a) + 'px)}to{opacity:var(--ic-op,1);transform:none}'; },
    'scale-in': function (a) { return 'from{opacity:0;transform:scale(' + r(Math.max(0, 1 - 0.2 * a)) + ')}to{opacity:var(--ic-op,1);transform:none}'; },
    pulse: function (a) { return '0%,100%{transform:scale(1)}50%{transform:scale(' + r(1 + 0.07 * a) + ')}'; },
    breathe: function (a) { return '0%,100%{opacity:calc(var(--ic-op,1)*' + r(Math.max(0, 1 - 0.22 * a)) + ')}50%{opacity:var(--ic-op,1)}'; },
    glow: function (a) { return '0%,100%{opacity:calc(var(--ic-op,1)*' + r(Math.max(0, 1 - 0.45 * a)) + ')}50%{opacity:var(--ic-op,1)}'; },
    flash: function (a) { return '0%{opacity:var(--ic-op,1)}30%{opacity:calc(var(--ic-op,1)*' + r(Math.max(0, 1 - 0.85 * a)) + ')}100%{opacity:var(--ic-op,1)}'; },
    shake: function (a) { return '0%,100%{transform:translateX(0)}15%{transform:translateX(' + r(-12 * a) + 'px)}45%{transform:translateX(' + r(12 * a) + 'px)}70%{transform:translateX(' + r(-7 * a) + 'px)}'; },
    glitch: function (a) { return '0%,100%{transform:translate(0)}20%{transform:translate(' + r(-8 * a) + 'px,' + r(3 * a) + 'px)}40%{transform:translate(' + r(8 * a) + 'px,' + r(-3 * a) + 'px)}60%{transform:translate(' + r(-5 * a) + 'px,' + r(-3 * a) + 'px)}80%{transform:translate(' + r(5 * a) + 'px,' + r(3 * a) + 'px)}'; },
    // (Each ends clipped 80px out, so a layer's drop shadow shows whole.)
    wipe: function () { return 'from{clip-path:inset(-80px calc(100% + 80px) -80px -80px)}to{clip-path:inset(-80px)}'; },
    shutter: function () { return 'from{clip-path:inset(50% -80px 50% -80px)}to{clip-path:inset(-80px)}'; },
    grow: function () { return 'from{opacity:0;clip-path:inset(45% 45% round 999px)}30%{opacity:var(--ic-op,1)}70%{clip-path:inset(-2% -2% round 24px)}to{opacity:var(--ic-op,1);clip-path:inset(-80px round 0)}'; },
    stamp: function (a) { return 'from{opacity:0;transform:scale(' + r(1 + 0.8 * a) + ')}60%{opacity:var(--ic-op,1);transform:scale(' + r(1 - 0.03 * a) + ')}to{opacity:var(--ic-op,1);transform:none}'; },
    boing: function (a) { return '0%{opacity:0;transform:scale(0)}35%{opacity:var(--ic-op,1);transform:scale(' + r(1 + 0.12 * a) + ',' + r(1 - 0.12 * a) + ')}55%{transform:scale(' + r(1 - 0.07 * a) + ',' + r(1 + 0.07 * a) + ')}72%{transform:scale(' + r(1 + 0.04 * a) + ',' + r(1 - 0.03 * a) + ')}100%{opacity:var(--ic-op,1);transform:none}'; },
    // The words do the moving (textFx in the runtime): the layer just shows.
    decode: function () { return 'from,to{opacity:var(--ic-op,1)}'; },
    typewriter: function () { return 'from,to{opacity:var(--ic-op,1)}'; }
  };
  // Default (intensity 1) keyframes registered globally, plus the two that
  // take no intensity (fade, animated-gradient).
  const KEYFRAMES = {
    fade: '@keyframes ic-fade{from{opacity:0}to{opacity:var(--ic-op,1)}}',
    gradshift: '@keyframes ic-gradshift{0%{background-position:0% 50%}100%{background-position:200% 50%}}',
    gradwave: '@keyframes ic-gradwave{0%{background-position:0% 50%}100%{background-position:100% 50%}}',
    gradshine: '@keyframes ic-gradshine{0%{background-position:150% 0,0 0}100%{background-position:-50% 0,0 0}}'
  };
  Object.keys(KEYFRAME_FN).forEach(function (k) { KEYFRAMES[k] = '@keyframes ic-' + k + '{' + KEYFRAME_FN[k](1) + '}'; });

  function animOf(a) { return ANIMS.find(function (x) { return x.key === a.style; }) || {}; }
  // One animation -> a single CSS `animation` value (no property prefix).
  // One that plays over a layer already there leaves it alone until its
  // delay is up, or a slide before it would never be seen.
  function animValue(a, name) {
    if (!a || a.style === 'instant') return '';
    const dur = (a.duration_ms || 400) + 'ms';
    const ease = easingCss(a.easing || 'ease-out');
    const meta = animOf(a);
    const iter = meta.loop ? 'infinite' : '1';
    const delay = (a.delay_ms || 0) + 'ms';
    return (name || ('ic-' + a.style)) + ' ' + dur + ' ' + ease + ' ' + delay + ' ' + iter + (meta.over ? ' forwards' : ' both');
  }
  // The animation list for a state: per-state `anims` (array) or `anim`
  // (single), falling back to the widget's base animation.
  function animsForState(w, sp, stateKey) {
    if (sp.anims) return sp.anims;
    if (sp.anim) return [sp.anim];
    if (stateKey === 'idle' && !w.always) return [];
    if (w.base.anims) return w.base.anims;
    if (w.base.anim) return [w.base.anim];
    return [];
  }

  // ---- Base CSS (always present, tiny) ----

  const BASE_CSS = [
    '*{box-sizing:border-box}',
    "html,body{margin:0;padding:0;background:transparent;width:100%;height:100%;",
    "font-family:'Inter','SF Pro Display',-apple-system,Segoe UI,Roboto,sans-serif;",
    "-webkit-font-smoothing:antialiased;font-feature-settings:'tnum' 1}",
    // Colour crossfades and the widget glides to its per-state position
    // between phases. Transforms stay free for the keyframe animations. No
    // will-change: it would hold a GPU layer per widget for good (a full
    // screen one for the edge, wash and tide), and OBS shares that GPU.
    '.icw{transition:color .45s cubic-bezier(.2,.7,.2,1),filter .45s ease,' +
      'opacity .45s cubic-bezier(.2,.7,.2,1),' +
      'top .5s cubic-bezier(.2,.8,.2,1),left .5s cubic-bezier(.2,.8,.2,1),' +
      'right .5s cubic-bezier(.2,.8,.2,1),bottom .5s cubic-bezier(.2,.8,.2,1),' +
      'margin-top .5s cubic-bezier(.2,.8,.2,1),margin-left .5s cubic-bezier(.2,.8,.2,1)}',
    '.icw .v{font-variant-numeric:tabular-nums;line-height:1}',
    // A goal bar or timer whose goal or timer no longer exists.
    '.icw.ic-none{visibility:hidden}',
    // Auto-hide: fade + gentle drift out, then stop painting (visibility).
    '.icw.ic-gone{opacity:0 !important;visibility:hidden;transform:translateY(8px);transition:opacity .8s ease,transform .8s ease,visibility 0s linear .8s;pointer-events:none}',
    // LiquidFill recedes smoothly first (height -> 0 over .6s), THEN fades,
    // so the tide visibly drains before disappearing.
    '.icw[data-kind="LiquidFill"].ic-gone{transform:none;transition:opacity .5s ease .65s !important}',
    '.icw[data-kind="LiquidFill"].ic-gone .liquid{height:0 !important}',
    // Exit animations. We animate (not transition) the auto-hide exit because
    // the widget is usually mid state-animation, and a transition fired in the
    // same frame as stopping that animation gets skipped - so every exit used
    // to "just pop". A forwards keyframe always runs and holds the hidden pose.
    '@keyframes ic-x-fade{to{opacity:0}}',
    '@keyframes ic-x-down{to{opacity:0;transform:translateY(48px)}}',
    '@keyframes ic-x-up{to{opacity:0;transform:translateY(-48px)}}',
    '@keyframes ic-x-pop{to{opacity:0;transform:scale(.78)}}'
  ].join('\n');

  // ---- Per-widget HTML + CSS ----

  function widgetInner(w) {
    switch (w.kind) {
      case 'DelayReadout':
        return '<span class="v">0.0</span><span class="u">' + esc(w.unit || 's') + '</span>';
      case 'StatePill':
      case 'Text':
      case 'CutCounter':
        return '<span class="lbl">' + esc(w.base.text || '') + '</span>';
      case 'SessionElapsed':
        return '<span class="v">0:00</span>';
      case 'Goal':
        return '<span class="g"><span class="trk"><span class="fill"></span></span><span class="add"></span></span>';
      case 'Timer':
        return '<span class="t"><span class="v">0:00</span><span class="add"></span></span>';
      case 'Pins':
        return '<span class="ps"></span>';
      case 'Chat':
        return '<span class="cw"><span class="cl"></span></span>';
      case 'ChatFeature':
      case 'Vote':
        return '<span class="cs"></span>';
      case 'BufferBar':
        return '<span class="fill"></span>';
      case 'BufferRing':
        return '<svg viewBox="0 0 100 100"><circle class="trk" cx="50" cy="50" r="46"/>' +
          '<circle class="arc" cx="50" cy="50" r="46" stroke-dasharray="289" stroke-dashoffset="289"/></svg>' +
          (w.notext ? '' : '<span class="v">0.0</span>');
      case 'BitrateMeter': {
        const shade = 'ica-' + cssId(w.id);
        return '<svg viewBox="0 0 100 32" preserveAspectRatio="none"><defs><linearGradient id="' + shade + '" x1="0" y1="0" x2="0" y2="1">' +
          '<stop offset="0" stop-color="currentColor" stop-opacity=".3"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs>' +
          '<polygon class="area" points="" fill="url(#' + shade + ')"/><polyline class="spark" points=""/></svg>';
      }
      case 'DestinationStatus':
        return '<span class="dots"></span>';
      case 'Icon':
        return iconSvg(w.icon || 'bolt');
      case 'Shape':
        return '';
      case 'Divider':
        return '';
      case 'CornerFrame':
        return '<i class="c tl"></i><i class="c tr"></i><i class="c bl"></i><i class="c br"></i>';
      case 'PulsingDot':
        return '<span class="dot"></span>';
      case 'Heartbeat':
        return '<span class="ring r1"></span><span class="ring r2"></span><span class="core"></span>';
      case 'LiquidFill':
        return '<span class="liquid"><span class="wave"></span></span>';
      case 'Banner':
        return '<span class="lbl">' + esc(shownText(w)) + '</span>';
      case 'EdgeAccent':
        return '';
      case 'BackgroundTint':
        return '';
      case 'AlertCard':
        // The alerts page draws the card, in this layer's look (alerts.html
        // ?embed); the runtime tells it when (cardEls).
        return '<iframe class="ic-card" src="/alerts?embed" data-look="' + esc(JSON.stringify(w.card || {})) + '" tabindex="-1" aria-hidden="true"></iframe>';
      case 'Image':
        // A picture said in words ({{alert.image}}) is filled in live.
        if (/\{\{/.test(w.src || '')) return '<img data-src-tpl="' + esc(w.src) + '" alt="">';
        return w.src ? '<img src="' + esc(w.src) + '" alt="">' : '';
      case 'CustomHTML':
        return ''; // hydrated by the runtime into a sandboxed iframe
      default:
        return '';
    }
  }

  // The words a text widget starts with. A lower-third left blank says what
  // it is for, rather than showing an empty strip.
  function shownText(w) {
    return w.base.text || (w.kind === 'Banner' ? 'ON A DELAY' : '');
  }

  // CSS for one widget kind, scoped to #<id>. Compositor-only animation.
  function widgetCss(w, theme) {
    const id = '#' + cssId(w.id);
    const fp = (w.font_px || 34);
    let css = '';
    switch (w.kind) {
      case 'DelayReadout':
        css = id + '{display:flex;align-items:baseline;gap:5px;color:currentColor}' +
          id + ' .v{font-size:' + fp + 'px;font-weight:700;letter-spacing:-1.4px;text-shadow:0 0 16px currentColor}' +
          id + ' .u{font-size:' + Math.round(fp * 0.46) + 'px;font-weight:500;opacity:.7}';
        break;
      case 'StatePill':
        // A clear status badge: glassy fill, a colour-matched ring, a glowing
        // leading dot - readable on any scene.
        css = id + '{display:inline-flex;align-items:center;gap:9px;padding:9px 18px;border-radius:999px;' +
          'background:rgba(8,10,14,.72);box-shadow:0 6px 24px rgba(0,0,0,.4), inset 0 0 0 1.5px currentColor;' +
          'font-size:' + Math.round(fp * 0.5) + 'px;font-weight:800;letter-spacing:1.6px;text-transform:uppercase}' +
          id + '::before{content:"";width:' + Math.round(fp * 0.28) + 'px;height:' + Math.round(fp * 0.28) + 'px;border-radius:50%;' +
          'background:currentColor;box-shadow:0 0 10px currentColor;flex:none}' +
          id + ' .lbl{color:currentColor;text-shadow:0 0 12px currentColor}';
        break;
      case 'Text':
        // Kept to its width (fit): as wide as its box, aligned in it, and
        // shrunk (--ic-fit, set by the runtime) when the words are longer.
        // The shadow keeps words readable over a game; on a card of their
        // own it can go (shadow: false).
        css = id + '{font-size:' + (w.fit ? 'calc(' + fp + 'px * var(--ic-fit,1))' : fp + 'px') + ';font-weight:600;color:currentColor;white-space:nowrap' +
          (w.shadow === false ? '' : ';text-shadow:0 1px 2px rgba(0,0,0,.55),0 1px 12px rgba(0,0,0,.4)') + '}';
        if (w.fit) css += id + '{width:' + r(+w.size.w) + 'px;line-height:' + Math.round(fp * 1.15) + 'px;text-align:' + (['center', 'right'].indexOf(w.text_align) >= 0 ? w.text_align : 'left') + '}';
        // Wrapped instead: onto up to three lines in its width, the rest
        // cut with an ellipsis. Anchored at the bottom, it grows upwards.
        else if (w.wrap) {
          // One line tall even with no words yet, so the Studio's handle
          // sits on it.
          css += id + '{width:' + r(+w.size.w) + 'px;white-space:normal;line-height:' + Math.round(fp * 1.25) + 'px;min-height:' + Math.round(fp * 1.25) + 'px;text-align:' + (['center', 'right'].indexOf(w.text_align) >= 0 ? w.text_align : 'left') + '}' +
            id + ' .lbl{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;overflow:hidden;overflow-wrap:anywhere}';
        }
        break;
      case 'CutCounter':
        css = id + '{display:inline-flex;align-items:baseline;gap:6px;font-size:' + fp + 'px;font-weight:700;color:currentColor}';
        break;
      case 'SessionElapsed':
        css = id + '{font-size:' + fp + 'px;font-weight:600;color:currentColor;font-variant-numeric:tabular-nums}';
        break;
      case 'Goal': {
        // The bar fills by sliding (a transform), which the compositor does
        // alone. Its words are Text layers of their own.
        const round = w.radius != null ? Math.max(0, +w.radius) + 'px' : '999px';
        const track = rgba(themed(w.track || '#0a0c10', theme), w.trackOpacity != null ? +w.trackOpacity : 0.6);
        css = '@keyframes ic-goal-hit{0%,100%{transform:scale(1)}40%{transform:scale(1.035)}}' +
          id + '{width:' + w.size.w + 'px;color:currentColor}' +
          id + ' .g{position:relative;display:block;transform-origin:center}' +
          // What was just added, rising from the end of the fill.
          '@keyframes ic-goal-add{0%{opacity:0;transform:translate(-50%,8px)}18%,65%{opacity:1;transform:translate(-50%,0)}100%{opacity:0;transform:translate(-50%,-14px)}}' +
          id + ' .add{position:absolute;bottom:100%;left:var(--ic-p,0%);margin-bottom:8px;transform:translate(-50%,0);opacity:0;' +
          'font-weight:800;font-size:' + Math.max(14, Math.round(w.size.h * 1.3)) + 'px;line-height:1;color:var(--ic-live);white-space:nowrap;text-shadow:0 1px 2px rgba(0,0,0,.6);pointer-events:none}' +
          id + ' .add.on{animation:ic-goal-add 1.6s cubic-bezier(.2,.7,.2,1) 1 both}' +
          id + ' .g.hit{animation:ic-goal-hit .7s cubic-bezier(.2,.7,.2,1) 1}' +
          id + ' .trk{position:relative;display:block;height:' + Math.max(3, w.size.h) + 'px;border-radius:' + round + ';overflow:hidden;' +
          'background:' + track + ';box-shadow:inset 0 0 0 1px rgba(255,255,255,.14)}' +
          id + ' .fill{position:absolute;inset:0;border-radius:' + round + ';background:currentColor;transform:translateX(-100%);' +
          'transition:transform var(--ic-sm,.7s) cubic-bezier(.16,1,.3,1)}';
        break;
      }
      case 'Timer':
        css = '@keyframes ic-time-add{0%{opacity:0;transform:translateY(40%)}18%,70%{opacity:1;transform:none}100%{opacity:0;transform:translateY(-60%)}}' +
          id + '{display:inline-block;color:currentColor;font-weight:700}' +
          id + ' .t{position:relative;display:block}' +
          id + ' .v{display:block;font-size:' + fp + 'px;letter-spacing:-.02em;white-space:nowrap;' +
          'text-shadow:0 2px 3px rgba(0,0,0,.5),0 0 18px rgba(0,0,0,.35);transition:opacity .45s ease}' +
          id + '.over .v{opacity:.6}' +
          // The last minute: the warning colour, and a beat each second.
          '@keyframes ic-time-beat{0%{transform:scale(1.045)}100%{transform:scale(1)}}' +
          'body[data-state] ' + id + '.soon .v{color:var(--ic-warn);-webkit-text-fill-color:currentColor;background:none;' +
          'animation:ic-time-beat 1s cubic-bezier(.2,.7,.2,1) infinite}' +
          // Time someone just added, beside the clock for a moment.
          id + ' .add{position:absolute;left:100%;top:0;margin-left:.5em;font-size:' + Math.round(fp * 0.34) + 'px;font-weight:800;' +
          'white-space:nowrap;opacity:0;color:var(--ic-live);text-shadow:0 1px 2px rgba(0,0,0,.6)}' +
          id + ' .add.on{animation:ic-time-add 1.8s cubic-bezier(.2,.7,.2,1) 1 both}';
        break;
      case 'Pins':
        // Its colour is the clocks': the words stay readable on the card.
        css = '@keyframes ic-pin-in{0%{opacity:0;transform:translateY(-.6em) scale(.97)}}' +
          '@keyframes ic-pin-out{to{opacity:0;transform:scale(.97)}}' +
          '@keyframes ic-pin-hit{40%{transform:scale(1.03)}}' +
          id + '{width:' + w.size.w + 'px;color:currentColor;font-size:' + fp + 'px;font-weight:700;line-height:1.2}' +
          id + ' .ps{display:flex;flex-direction:column;gap:.35em}' +
          id + ' .pn{display:flex;align-items:center;gap:.7em;padding:.5em .75em;border-radius:.55em;' +
          'background:' + rgba(themed(w.track || '#0a0c10', theme), w.trackOpacity != null ? +w.trackOpacity : 0.72) + ';box-shadow:inset 0 0 0 1px rgba(255,255,255,.14);' +
          'animation:ic-pin-in .5s cubic-bezier(.16,1,.3,1) 1 both}' +
          id + ' .pn.hit{animation:ic-pin-hit .5s cubic-bezier(.2,.7,.2,1) 1}' +
          id + ' .pn.bye{animation:ic-pin-out .35s ease-in 1 both}' +
          id + ' .w{flex:1;min-width:0;padding-bottom:.08em;color:var(--ic-ink);overflow-wrap:anywhere;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;overflow:hidden}' +
          id + ' .n{flex:none;font-size:1.1em;font-variant-numeric:tabular-nums;letter-spacing:-.02em}' +
          id + ' .n:empty{display:none}' +
          id + ' .pn.soon .n{color:var(--ic-warn)}';
        break;
      case 'Chat': {
        const look = oneOf(CHAT_LOOKS, w.look), cards = look === 'cards', top = !!w.from_top, right = !!w.align_right;
        const card = chatCard(w, theme, 0.72), gap = r(w.gap != null ? Math.max(0, +w.gap) : (cards ? 0.35 : 0.28));
        css = chatMoves(w, id + ' .cm') + chatParts(w, id) +
          // Its box is fixed: new lines push the old ones out of it, and the
          // last of them fades at the edge.
          id + '{width:' + w.size.w + 'px;height:' + Math.max(60, w.size.h) + 'px;box-sizing:border-box;color:currentColor;' +
          'font-size:' + fp + 'px;font-weight:600;line-height:1.3;' + (look === 'panel' ? 'background:' + card + ';border-radius:.7em;border:.6em solid transparent;' : '') + '}' +
          id + ' .cl{position:absolute;left:0;right:0;' + (top ? 'top' : 'bottom') + ':0;display:flex;flex-direction:column;align-items:' + (right ? 'flex-end' : 'flex-start') + '}' +
          id + ' .cw{position:relative;display:block;height:100%;overflow:hidden;-webkit-mask:linear-gradient(to ' + (top ? 'top' : 'bottom') + ',transparent,#000 2.2em);mask:linear-gradient(to ' + (top ? 'top' : 'bottom') + ',transparent,#000 2.2em)}' +
          id + ' .cm{display:block;flex:none;max-width:100%;box-sizing:border-box;' + (top ? 'margin-bottom' : 'margin-top') + ':' + gap + 'em;overflow-wrap:anywhere;' +
          'transform-origin:' + (right ? '100%' : '0') + ' 100%;' + (right ? 'text-align:right;' : '') +
          (cards ? 'padding:.36em .62em .4em;border-radius:.6em;background:' + card + ';box-shadow:inset 0 0 0 1px rgba(255,255,255,.1)' : CHAT_SHADOW) + '}' +
          id + ' .hd{' + (w.stacked ? 'display:block' : 'margin-right:.4em') + '}' +
          // A line a moderator took down, when it stays: said so, or covered.
          id + ' .cm.gone .tx{font-style:italic;font-weight:500;opacity:.6}' +
          id + ' .cm.cover .tx{color:transparent;text-shadow:none;border-radius:.2em;-webkit-box-decoration-break:clone;box-decoration-break:clone;' +
          'background:linear-gradient(currentColor,currentColor) 0 50%/0 62% no-repeat;background-image:linear-gradient(' + resolveColor(w.ink || '@ink') + ',' + resolveColor(w.ink || '@ink') + ');opacity:.55;transition:background-size .4s cubic-bezier(.2,.7,.2,1)}' +
          id + ' .cm.cover.on .tx{background-size:100% 62%}' +
          id + ' .cm.cover .em{visibility:hidden}';
        break;
      }
      case 'ChatFeature':
        css = chatMoves(w, id + ' .fc') + chatParts(w, id) +
          id + '{width:' + w.size.w + 'px;color:currentColor;font-size:' + fp + 'px;font-weight:700;line-height:1.25}' +
          id + ' .cs{display:grid;justify-items:center}' +
          id + ' .fc{grid-area:1/1;box-sizing:border-box;max-width:100%;padding:.55em .85em .65em;border-radius:.6em;overflow-wrap:anywhere;' +
          'background:' + chatCard(w, theme, 0.82) + ';box-shadow:inset 0 0 0 1px rgba(255,255,255,.14),0 14px 40px rgba(0,0,0,.35)}' +
          id + ' .hd{display:block;font-size:.66em;margin-bottom:.18em}' +
          id + ' .tx{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:4;overflow:hidden}';
        break;
      case 'Vote':
        css = chatMoves(w, id + ' .vc') +
          '@keyframes ic-vote-win{40%{transform:scale(1.025)}}' +
          id + '{width:' + w.size.w + 'px;color:currentColor;font-size:' + fp + 'px;font-weight:700;line-height:1.25}' +
          id + ' .cs{display:grid}' +
          id + ' .vc{grid-area:1/1;align-self:start;position:relative;overflow:hidden;box-sizing:border-box;padding:.7em .75em .75em;border-radius:.6em;' +
          'background:' + chatCard(w, theme, 0.8) + ';box-shadow:inset 0 0 0 1px rgba(255,255,255,.14)}' +
          // The time left, running out along the top.
          id + ' .vt{position:absolute;left:0;top:0;width:100%;height:.14em;background:currentColor;transform-origin:0 50%}' +
          id + ' .vh{display:flex;gap:.6em;align-items:baseline;margin-bottom:.45em}' +
          id + ' .vq{flex:1;min-width:0;overflow-wrap:anywhere;color:' + resolveColor(w.ink || '@ink') + '}' +
          id + ' .vk{flex:none;font-variant-numeric:tabular-nums}' +
          id + ' .vr{position:relative;display:flex;align-items:center;gap:.5em;overflow:hidden;margin-top:.3em;padding:.34em .55em;border-radius:.4em;' +
          'background:rgba(255,255,255,.08);transition:opacity .5s ease}' +
          id + ' .vr>:not(.vb){position:relative;color:' + resolveColor(w.ink || '@ink') + '}' +
          id + ' .vb{position:absolute;inset:0;background:currentColor;opacity:.42;transform:translateX(-100%);' +
          'transition:transform .7s cubic-bezier(.16,1,.3,1),background-color .4s ease}' +
          id + ' .vn{flex:none;min-width:.8em;opacity:.7;font-variant-numeric:tabular-nums}' +
          id + ' .va{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}' +
          id + ' .vv{flex:none;font-variant-numeric:tabular-nums}' +
          id + ' .vc.over .vr{opacity:.5}' +
          id + ' .vc.over .vr.win{opacity:1;animation:ic-vote-win .6s cubic-bezier(.2,.7,.2,1) 1}' +
          id + ' .vc.over .vr.win .vb{background-color:' + resolveColor(w.win_color || '@live') + ';opacity:.6}';
        break;
      case 'BufferBar':
        css = id + '{width:' + w.size.w + 'px;height:' + Math.max(3, w.size.h) + 'px;border-radius:999px;overflow:hidden;' +
          'background:rgba(255,255,255,.12);box-shadow:inset 0 0 0 1px rgba(255,255,255,.08)}' +
          id + ' .fill{display:block;height:100%;border-radius:999px;background:currentColor;transform:translateX(-100%);' +
          'transition:transform var(--ic-sm,.42s) cubic-bezier(.16,1,.3,1)}';
        break;
      case 'BufferRing':
        css = id + '{position:relative;width:' + w.size.w + 'px;height:' + w.size.w + 'px;color:currentColor}' +
          id + ' svg{position:absolute;inset:0;transform:rotate(-90deg)}' +
          id + ' circle{fill:none;stroke-width:var(--ic-ring-w,4)}' +
          id + ' .trk{stroke:rgba(255,255,255,.10)}' +
          id + ' .arc{stroke:currentColor;stroke-linecap:round;transition:stroke-dashoffset var(--ic-sm,.42s) cubic-bezier(.16,1,.3,1)}' +
          id + ' .v{position:absolute;inset:0;display:flex;align-items:center;justify-content:center;' +
          'font-size:' + Math.round(fp * 0.9) + 'px;font-weight:700}';
        break;
      case 'BitrateMeter':
        css = id + '{width:' + w.size.w + 'px;height:' + Math.max(16, w.size.h) + 'px;color:currentColor}' +
          id + ' svg{width:100%;height:100%}' +
          // non-scaling-stroke keeps the line crisp when the graph is stretched tall.
          id + ' .spark{fill:none;stroke:currentColor;stroke-width:2;vector-effect:non-scaling-stroke;stroke-linejoin:round;stroke-linecap:round}';
        break;
      case 'DestinationStatus':
        css = '@keyframes ic-dot-down{50%{opacity:.4}}' +
          id + ' .dots{display:inline-flex;gap:8px}' +
          id + ' .dots i{width:11px;height:11px;border-radius:50%;background:rgba(255,255,255,.22);' +
          'transition:background-color .4s ease,box-shadow .4s ease}' +
          id + ' .dots i.up{background:currentColor;box-shadow:0 0 8px currentColor}' +
          id + ' .dots i.down{background:var(--ic-error);box-shadow:0 0 8px var(--ic-error);animation:ic-dot-down 1.4s ease-in-out infinite}';
        break;
      case 'Icon':
        css = id + '{display:inline-flex;color:currentColor}' +
          id + ' svg{width:' + w.size.w + 'px;height:' + w.size.w + 'px;display:block}';
        break;
      case 'Shape':
        css = id + '{width:' + w.size.w + 'px;height:' + w.size.h + 'px;background:currentColor;' +
          shapeRadius(w.shape) + '}' + edgeCss(w, id);
        break;
      case 'Divider':
        css = id + '{width:' + w.size.w + 'px;height:' + Math.max(1, w.size.h) + 'px;border-radius:2px;' +
          'background:linear-gradient(90deg,transparent,currentColor 18%,currentColor 82%,transparent)}';
        break;
      case 'CornerFrame':
        css = id + '{position:fixed;inset:0;pointer-events:none;color:currentColor}' +
          id + ' .c{position:absolute;width:var(--ic-cf-size,46px);height:var(--ic-cf-size,46px);' +
          'border:var(--ic-cf-w,3px) solid currentColor;opacity:.85}' +
          id + ' .tl{top:24px;left:24px;border-right:0;border-bottom:0}' +
          id + ' .tr{top:24px;right:24px;border-left:0;border-bottom:0}' +
          id + ' .bl{bottom:24px;left:24px;border-right:0;border-top:0}' +
          id + ' .br{bottom:24px;right:24px;border-left:0;border-top:0}';
        break;
      case 'PulsingDot':
        css = '@keyframes ic-dot-ring{0%{transform:scale(1);opacity:.7}100%{transform:scale(2.6);opacity:0}}' +
          id + ' .dot{position:relative;display:block;width:' + Math.max(10, w.size.h) + 'px;height:' + Math.max(10, w.size.h) + 'px;' +
          'border-radius:50%;background:currentColor;box-shadow:0 0 10px currentColor}' +
          id + ' .dot::after{content:"";position:absolute;inset:0;border-radius:50%;border:2px solid currentColor;' +
          'animation:ic-dot-ring 2s cubic-bezier(.2,.7,.2,1) infinite}';
        break;
      case 'Heartbeat': {
        const hb = Math.max(40, w.size.w);
        css = id + '{position:relative;width:' + hb + 'px;height:' + hb + 'px;color:currentColor;' +
          'display:flex;align-items:center;justify-content:center}' +
          id + ' .core{width:32%;height:32%;border-radius:50%;background:currentColor;' +
          'box-shadow:0 0 18px currentColor;animation:ic-beat calc(1.5s / var(--ic-spd-mul,1)) ease-in-out infinite}' +
          id + ' .ring{position:absolute;left:50%;top:50%;width:' + hb + 'px;height:' + hb + 'px;margin:' + (-hb / 2) + 'px;' +
          'border:2px solid currentColor;border-radius:50%;opacity:0;animation:ic-ripple calc(2.4s / var(--ic-spd-mul,1)) ease-out infinite}' +
          id + ' .r2{animation-delay:1.2s}';
        break;
      }
      case 'Banner':
        css = id + '{display:inline-flex;align-items:center;padding:11px 24px;border-radius:12px;' +
          'background:linear-gradient(90deg,rgba(8,10,14,.85),rgba(8,10,14,.45));color:currentColor;' +
          'box-shadow:0 8px 30px rgba(0,0,0,.45), inset 0 0 0 1px currentColor;' +
          'font-size:' + Math.round(fp * 0.6) + 'px;font-weight:800;letter-spacing:1.2px;text-shadow:0 0 14px currentColor}';
        break;
      case 'EdgeAccent':
        // Crisp inner line + a soft inward glow falloff = expressive border.
        // --ic-edge-w: line thickness, --ic-glow: glow reach.
        css = id + '{position:fixed;inset:0;pointer-events:none;' +
          'box-shadow:inset 0 0 0 var(--ic-edge-w,3px) currentColor, ' +
          'inset 0 0 var(--ic-glow,38px) -6px currentColor, inset 0 0 140px -52px currentColor}';
        break;
      case 'BackgroundTint':
        css = id + '{position:fixed;inset:0;pointer-events:none;' +
          'background:radial-gradient(120% 80% at 50% 120%, currentColor, transparent 70%)}';
        break;
      case 'LiquidFill':
        // A tide that rises with the buffer and ripples when live. The
        // .liquid height is driven by applyData (buffer fraction).
        // Tunable: --ic-sm (rise smoothness), --ic-spd-mul (wave speed),
        // --ic-wav (wave intensity). Fallbacks keep the original look.
        css = id + '{position:fixed;inset:0;pointer-events:none;overflow:hidden}' +
          id + ' .liquid{position:absolute;left:0;right:0;bottom:0;height:0;' +
          'background:linear-gradient(to top, currentColor, transparent);opacity:.3;' +
          'transition:height var(--ic-sm,.6s) cubic-bezier(.2,.8,.2,1)}' +
          // Wave (--ic-wav) drives the CREST geometry: height + how it sits, so
          // 0 reads as a flat surface and 2 as a tall choppy crest - not just a
          // fade. Opacity stays constant.
          id + ' .wave{position:absolute;left:-25%;right:-25%;top:calc(-14px * var(--ic-wav,1));' +
          'height:calc(28px * var(--ic-wav,1));background:currentColor;' +
          'border-radius:45%;opacity:.5;animation:ic-tide calc(5s / var(--ic-spd-mul,1)) ease-in-out infinite}' +
          'body[data-state="active"] ' + id + ' .liquid{animation:ic-swell calc(5s / var(--ic-spd-mul,1)) ease-in-out infinite}';
        break;
      case 'Image':
        // Filling its box (cover): its width and height, cropped to them.
        css = id + ' img{width:' + w.size.w + 'px;height:' + (w.cover ? r(+w.size.h) + 'px;object-fit:cover' : 'auto') + ';display:block}' +
          edgeCss(w, id + ' img');
        break;
      case 'AlertCard':
        css = id + '{width:' + w.size.w + 'px;height:' + w.size.h + 'px}' +
          id + ' iframe{width:100%;height:100%;border:0;display:block;background:transparent;color-scheme:normal}';
        break;
      case 'CustomHTML':
        css = id + '{width:' + w.size.w + 'px;height:' + w.size.h + 'px}' +
          id + ' iframe{width:100%;height:100%;border:0;background:transparent}';
        break;
    }
    // Widget-local keyframes, declared lazily next to the widget CSS.
    if (w.kind === 'Heartbeat') {
      css = '@keyframes ic-ripple{0%{transform:scale(.22);opacity:.6}100%{transform:scale(1);opacity:0}}' +
        '@keyframes ic-beat{0%,100%{transform:scale(1)}12%{transform:scale(1.32)}24%{transform:scale(1)}38%{transform:scale(1.22)}52%{transform:scale(1)}}' + css;
    }
    if (w.kind === 'LiquidFill') {
      css = '@keyframes ic-tide{0%,100%{transform:translateX(calc(-4% * var(--ic-wav,1))) rotate(calc(-1deg * var(--ic-wav,1)))}50%{transform:translateX(calc(4% * var(--ic-wav,1))) rotate(calc(1deg * var(--ic-wav,1)))}}' +
        '@keyframes ic-swell{0%,100%{transform:translateY(0)}50%{transform:translateY(calc(-1.2% * var(--ic-wav,1)))}}' + css;
    }
    // Typography controls (text-bearing widgets). Weight targets the inner
    // text nodes so it overrides the per-widget defaults.
    if (['DelayReadout', 'StatePill', 'Text', 'CutCounter', 'SessionElapsed', 'Banner', 'Timer', 'Pins'].concat(CHAT_KINDS).indexOf(w.kind) >= 0) {
      if (w.font_weight) css += id + ',' + id + ' .v,' + id + ' .lbl,' + id + ' .u{font-weight:' + w.font_weight + '}';
      if (w.letter_spacing != null) css += id + ',' + id + ' .v{letter-spacing:' + w.letter_spacing + 'px}';
      if (w.uppercase) css += id + '{text-transform:uppercase}';
      else if (w.uppercase === false && w.kind === 'StatePill') css += id + '{text-transform:none}';
      if (FONTS[w.font_family] != null) css += id + '{font-family:"' + w.font_family + '",sans-serif}';
      else if (w.font_family === SYSTEM_FONT) css += id + '{font-family:system-ui,"Segoe UI",sans-serif}';
    }
    // An alert with no picture: this layer moves left by `nopic` px, into
    // the picture's place (the translate property, so motions still apply).
    if (+w.nopic) css += 'body[data-nopic] ' + id + '{translate:' + r(-w.nopic) + 'px 0}';
    // Only there when the alert brings a message of the viewer's.
    if (w.with_message) css += 'body[data-nomsg] ' + id + '{display:none}';
    return css;
  }

  // A box's own corners (px, over its shape's), ring and drop shadow: a
  // Shape's, or an Image's picture (`sel`).
  function edgeCss(w, sel) {
    let css = '';
    if (w.radius != null && w.radius !== '') css += 'border-radius:' + Math.max(0, +w.radius) + 'px;';
    if (+w.border > 0) css += 'box-sizing:border-box;border:' + r(+w.border) + 'px solid ' + resolveColor(w.border_color || '@ink') + ';';
    if (w.shadow) css += 'box-shadow:0 14px 40px rgba(0,0,0,.42),0 3px 10px rgba(0,0,0,.28);';
    return css ? sel + '{' + css + '}' : '';
  }
  function shapeRadius(shape) {
    if (shape === 'circle') return 'border-radius:50%';
    if (shape === 'pill') return 'border-radius:999px';
    if (shape === 'line') return 'border-radius:2px';
    if (shape === 'card') return 'border-radius:18px';
    return 'border-radius:6px';
  }
  function cssId(id) { return String(id).replace(/[^a-zA-Z0-9_-]/g, ''); }

  // Per-state CSS: color / opacity / visibility / animation keyed on
  // body[data-state]. This is what makes the overlay JS-light - the
  // compositor handles all the per-state visual transitions.
  function stateCss(w) {
    const id = '#' + cssId(w.id);
    const safeId = (w.id || 'w').replace(/[^a-zA-Z0-9_-]/g, '');
    let customKf = '';
    let usesAnim = {};
    // Each state's look: the parts of the widget it styles (' .fill', or ''
    // for the widget itself) and their declarations.
    const looks = STATES.map(function (st) {
      const own = (w.states && w.states[st.key]) || {};
      // "Same look in every state": only whether it shows is per state.
      const sp = w.always ? { visible: own.visible } : own;
      const merged = mergeProps(w.base, sp);
      const parts = [];
      let rule = '';
      // Animations the gradient brings, on the widget itself: they join its
      // own, which would otherwise replace them.
      let extra = [];
      if (merged.visible === false) {
        // Fade out (then stop painting) instead of snapping off, so a widget
        // that drops out in a phase leaves smoothly. visibility flips after the
        // opacity fade so it costs nothing once hidden.
        rule += 'opacity:0;visibility:hidden;pointer-events:none;transition:opacity .45s ease,visibility 0s linear .45s;';
      } else {
        if (merged.color != null) rule += 'color:' + resolveColor(merged.color) + ';';
        // Opacity goes through --ic-op so opacity animations compose with it.
        const op = merged.opacity != null ? merged.opacity : 1;
        rule += '--ic-op:' + op + ';opacity:var(--ic-op);';
        // Per-state gradient (a second colour). Text widgets clip the
        // gradient onto the glyph spans directly (clipping on the flex
        // wrapper renders blank), a goal bar paints its fill, and solid
        // widgets get a gradient background.
        // One look in every state: one set of glow keyframes, the same name in
        // each state, so a delay change never restarts the glow.
        const g = merged.grad ? gradientCss(merged, safeId + (w.always ? '' : st.key)) : null;
        const inner = g && (TEXT_KINDS.indexOf(w.kind) >= 0 || w.kind === 'Goal');
        // Per-state glow: a drop-shadow halo in the widget's own colour, or
        // in the gradient's colours, on whatever the gradient paints.
        if (merged.glow && !inner) rule += g ? g.glow : 'filter:drop-shadow(0 0 ' + merged.glow + 'px currentColor);';
        if (g) {
          if (customKf.indexOf(g.kf) < 0) customKf += g.kf;
          g.uses.forEach(function (k) { usesAnim[k] = true; });
          if (TEXT_KINDS.indexOf(w.kind) >= 0) {
            parts.push([[' .v', ' .lbl', ' .u'], g.paint + '-webkit-background-clip:text;background-clip:text;-webkit-text-fill-color:transparent;color:transparent;' +
              animDecl(g.moves.concat(g.glowMoves)) + g.glow]);
          } else if (w.kind === 'Goal') {
            // The fill is clipped inside its track: the glow goes on the track.
            parts.push([[' .fill'], g.paint + animDecl(g.moves)], [[' .trk'], g.glow + animDecl(g.glowMoves)]);
          } else if (w.kind === 'Shape' || w.kind === 'Banner' || w.kind === 'Divider') {
            rule += g.paint;
            extra = g.moves.concat(g.glowMoves);
          }
        }
        // Per-state position: the widget moves to a new spot in this state
        // and slides there via the `.icw` layout transition.
        if (sp.offset && !kindOf(w).full) rule += offsetDecls(w.anchor, sp.offset);
        const list = animsForState(w, sp, st.key).filter(function (a) { return a && a.style !== 'instant'; });
        const named = [];
        if (list.length) {
          list.forEach(function (a, idx) {
            // intensity: 1 uses the shared keyframe; anything else bakes a
            // per-state scaled variant so each animation tunes independently.
            const amp = (a.amount != null && a.amount > 0) ? a.amount : 1;
            let name = 'ic-' + a.style;
            if (amp !== 1 && KEYFRAME_FN[a.style]) {
              // One look in every state: one name, so a delay change
              // never plays it again.
              name = 'ic-' + a.style + '-' + safeId + (w.always ? '' : st.key) + idx;
              const kf = '@keyframes ' + name + '{' + KEYFRAME_FN[a.style](amp) + '}';
              if (customKf.indexOf(kf) < 0) customKf += kf;
            } else {
              usesAnim[a.style] = true;
            }
            const v = animValue(a, name);
            if (v) named.push(v);
          });
        }
        rule += animDecl(named.concat(extra));
        // Several at once: a pulse on a layer sliding in adds to the slide,
        // where the last one named would win.
        if (list.length > 1 && list.some(function (a) { return animOf(a).moves; })) {
          rule += 'animation-composition:' + list.map(function (a) { return animOf(a).moves ? 'add' : 'replace'; })
            .concat(extra.map(function () { return 'replace'; })).join(',') + ';';
        }
      }
      parts.push([[''], rule]);
      return { key: st.key, parts: parts.filter(function (p) { return p[1]; }) };
    });
    // One rule for the states that look alike: a widget with one look in
    // every state gets one rule, not five copies of it.
    const groups = [];
    looks.forEach(function (look) {
      const sig = JSON.stringify(look.parts);
      const same = groups.find(function (g) { return g.sig === sig; });
      if (same) same.keys.push(look.key);
      else groups.push({ sig: sig, keys: [look.key], parts: look.parts });
    });
    let out = '';
    groups.forEach(function (g) {
      const heads = g.keys.length === STATES.length ? ['body[data-state] ']
        : g.keys.map(function (k) { return 'body[data-state="' + k + '"] '; });
      g.parts.forEach(function (p) {
        const sels = [];
        heads.forEach(function (head) { p[0].forEach(function (sub) { sels.push(head + id + sub); }); });
        out += sels.join(',') + '{' + p[1] + '}';
      });
    });
    return { css: out + customKf, anims: usesAnim };
  }

  // Goal bars, timers and the words that say them were styled per delay
  // state at first: a look set while the Studio showed "Active" never
  // reached OBS while you weren't live. They have one look for every state
  // now, and an old one keeps the look it was given: its most styled
  // state's, Active first.
  const LOOK_KEYS = ['color', 'opacity', 'glow', 'grad', 'grad_anim', 'grad_speed', 'grad_angle', 'anims', 'anim', 'text'];
  function aboutStream(w) {
    return w.kind === 'Goal' || w.kind === 'Timer' || w.kind === 'Pins' || CHAT_KINDS.indexOf(w.kind) >= 0 || /\{\{(goal|timer)\./.test((w.base && w.base.text) || '');
  }
  // One look in every state, the one state `from` had: it becomes the
  // widget's own, and the states keep only whether it shows. (The Studio's
  // "Same look in every delay state" switch, and the upgrade below.)
  function oneLook(w, from) {
    const states = w.states || {}, look = states[from] || {};
    LOOK_KEYS.forEach(function (k) { if (look[k] != null) w.base[k] = JSON.parse(JSON.stringify(look[k])); });
    if (look.anims) delete w.base.anim;
    else if (look.anim) delete w.base.anims;
    Object.keys(states).forEach(function (k) {
      LOOK_KEYS.concat(['hide_after_ms', 'exit', 'offset']).forEach(function (x) { delete states[k][x]; });
    });
    w.always = true;
  }
  // The other way: each state starts from the shared look, as its own to
  // change. What a state can only add to (a gradient, a glow) leaves the
  // widget's own look, or no state could be without it.
  function ownLooks(w) {
    if (!w.states) w.states = {};
    STATES.forEach(function (st) {
      const own = w.states[st.key] || (w.states[st.key] = {});
      LOOK_KEYS.forEach(function (k) { if (k !== 'text' && w.base[k] != null) own[k] = JSON.parse(JSON.stringify(w.base[k])); });
    });
    ['glow', 'grad', 'grad_anim', 'grad_speed', 'grad_angle'].forEach(function (k) { delete w.base[k]; });
    w.always = false;
  }
  // One state's look given to every other, whole: what it doesn't set, they
  // no longer do. Which states show the widget stays as it is.
  function copyLook(w, from) {
    if (!w.states) w.states = {};
    const src = w.states[from] || {}, keys = LOOK_KEYS.concat(['hide_after_ms', 'exit', 'offset']);
    const look = {};
    keys.forEach(function (k) { if (src[k] != null) look[k] = src[k]; });
    delete look.anim;
    look.anims = animsForState(w, src, from);
    STATES.forEach(function (st) {
      if (st.key === from) return;
      const to = w.states[st.key] || (w.states[st.key] = {});
      keys.forEach(function (k) { delete to[k]; });
      Object.assign(to, JSON.parse(JSON.stringify(look)));
    });
  }
  function upgradeWidget(w) {
    if (w.always !== undefined || !aboutStream(w)) return;
    const states = w.states || {};
    const styled = function (k) { return LOOK_KEYS.filter(function (x) { return (states[k] || {})[x] != null; }).length; };
    oneLook(w, Object.keys(states).reduce(function (best, k) { return styled(k) > styled(best) ? k : best; }, 'active'));
  }
  // The page of the Overlay tab an overlay says it is on: 'delay' (it shows
  // the delay), 'goals' (a goal's or a timer's own overlay, on its card),
  // 'alerts' (an alert design, which the alerts page plays) or 'custom'
  // (anything else), set where it was made. The app has the last word
  // (web.rs overlay_kind); one from before pages is a delay overlay.
  const PURPOSES = ['delay', 'goals', 'alerts', 'custom'];
  function docPurpose(doc) {
    return PURPOSES.indexOf(doc.purpose) >= 0 ? doc.purpose : 'delay';
  }
  // A saved overlay brought up to date, in place, as the Studio opens it.
  function upgradeDoc(doc) {
    (doc.widgets || []).forEach(function (w) { if (w && w.base) upgradeWidget(w); });
    return doc;
  }

  function animDecl(list) { return list.length ? 'animation:' + list.join(',') + ';' : ''; }

  // A state's gradient: how it paints and how it moves. Flow slides it
  // across on a loop, wave sways it back and forth, shine sweeps a light
  // over it. A glow takes its colours: following them as they move, under
  // `key`'s own keyframes, or in the first colour while it stays still.
  function gradientCss(m, key) {
    const c1 = resolveColor(m.color), c2 = resolveColor(m.grad);
    const angle = (m.grad_angle != null ? +m.grad_angle : 135) + 'deg';
    const motion = m.grad_anim === true ? 'flow' : (m.grad_anim || '');
    const secs = Math.max(0.5, m.grad_speed != null ? +m.grad_speed : 3.5);
    const g = { paint: '', moves: [], glowMoves: [], glow: '', kf: '', uses: [] };
    if (motion === 'shine') {
      g.paint = 'background:linear-gradient(100deg,transparent 35%,rgba(255,255,255,.85) 50%,transparent 65%),' +
        'linear-gradient(' + angle + ',' + c1 + ',' + c2 + ');background-size:250% 100%,100% 100%;background-repeat:no-repeat;';
      g.moves.push('ic-gradshine ' + r(secs) + 's ease-in-out infinite');
      g.uses.push('gradshine');
    } else if (motion === 'wave') {
      g.paint = 'background:linear-gradient(' + angle + ',' + c1 + ',' + c2 + ');background-size:200% 100%;';
      g.moves.push('ic-gradwave ' + r(secs) + 's ease-in-out infinite alternate');
      g.uses.push('gradwave');
    } else {
      // 3-stop loop so a flowing gradient wraps seamlessly.
      g.paint = 'background:linear-gradient(' + angle + ',' + c1 + ',' + c2 + ',' + c1 + ');background-size:200% 100%;';
      if (motion === 'flow') { g.moves.push('ic-gradshift ' + r(secs) + 's linear infinite'); g.uses.push('gradshift'); }
    }
    if (!m.glow) return g;
    const halo = function (c) { return 'filter:drop-shadow(0 0 ' + m.glow + 'px ' + c + ')'; };
    if (motion === 'flow' || motion === 'wave') {
      const name = 'ic-glow-' + key;
      g.kf = '@keyframes ' + name + '{0%,100%{' + halo(c1) + '}50%{' + halo(c2) + '}}';
      // A wave goes there and back in two passes; a flow in one.
      g.glowMoves.push(name + ' ' + r(motion === 'wave' ? secs * 2 : secs) + 's ease-in-out infinite');
    } else {
      g.glow = halo(c1) + ';';
    }
    return g;
  }

  function mergeProps(base, over) {
    return {
      visible: over.visible != null ? over.visible : true,
      color: over.color != null ? over.color : base.color,
      opacity: over.opacity != null ? over.opacity : base.opacity,
      glow: over.glow != null ? over.glow : base.glow,
      grad: over.grad != null ? over.grad : base.grad,
      grad_anim: over.grad_anim != null ? over.grad_anim : base.grad_anim,
      grad_speed: over.grad_speed != null ? over.grad_speed : base.grad_speed,
      grad_angle: over.grad_angle != null ? over.grad_angle : base.grad_angle,
      text: over.text != null ? over.text : base.text
    };
  }

  // Colour tokens (@accent, @live, @warn, @error, @ink, @grey) resolve to
  // the overlay's theme variables so one theme drives every widget.
  function resolveColor(c) {
    if (typeof c === 'string' && c.charAt(0) === '@') return 'var(--ic-' + c.slice(1) + ')';
    return c;
  }
  // Text widgets whose glyphs can take a gradient (background-clip:text).
  const TEXT_KINDS = ['DelayReadout', 'StatePill', 'Text', 'CutCounter', 'SessionElapsed', 'Banner', 'Timer'];

  // ---- Icons (curated, currentColor) ----
  function iconSvg(name) {
    const P = 'fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"';
    const paths = {
      bolt: '<path d="M13 3 4 14h7l-1 7 9-11h-7z"/>',
      eye: '<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7z"/><circle cx="12" cy="12" r="3"/>',
      star: '<path d="M12 3l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9 6.8 19.1l1-5.8L3.5 9.2l5.9-.9z"/>',
      clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
      shield: '<path d="M12 3l7 3v6c0 5-3.5 7.5-7 9-3.5-1.5-7-4-7-9V6z"/>',
      dot: '<circle cx="12" cy="12" r="4" fill="currentColor" stroke="none"/>',
      live: '<circle cx="12" cy="12" r="3" fill="currentColor" stroke="none"/><path d="M5 8a9 9 0 0 0 0 8M19 8a9 9 0 0 1 0 8"/>',
      wifi: '<path d="M5 12a10 10 0 0 1 14 0M8 15a6 6 0 0 1 8 0"/><circle cx="12" cy="18" r="1" fill="currentColor" stroke="none"/>',
      alert: '<path d="M12 4 3 19h18z"/><path d="M12 10v4M12 17h.01"/>',
      play: '<path d="M7 5l12 7-12 7z"/>'
    };
    return '<svg viewBox="0 0 24 24" ' + P + '>' + (paths[name] || paths.bolt) + '</svg>';
  }

  // ---- The live runtime that ships INSIDE every baked overlay ----
  // Self-contained: SSE subscribe, state mapping, body[data-state],
  // data-bound widget updates, cut/error detection, CustomHTML bridge.
  // Kept deliberately small. Stored as a string so bake() can inline it.
  const RUNTIME_JS = String.raw`
'use strict';
(function(){
  var body=document.body;
  // Stays up (skips the baked per-state auto-hide timers): "Auto-hide when
  // live" turned off for this overlay, or ?autohide=off on one source's URL.
  var AUTOHIDE=!body.hasAttribute('data-stays-up')&&new URLSearchParams(location.search).get('autohide')!=='off';
  var forced=new URLSearchParams(location.search).get('state'); // sim override
  // An alert design waits, hidden ("idle"), until the alerts page (or the
  // Studio) hands it an alert: it shows ("active") for the alert's length,
  // then leaves. The delay's own state never moves it.
  var ALERTS=body.getAttribute('data-purpose')==='alerts', ALERT=null, alertT=0;
  if(ALERTS&&!forced) forced='idle';
  // The feed counts each overlay's saves since the app started, under a short
  // key of its file name (web.rs overlay_key, FNV-1a). A count that changes
  // under this page means it was saved: take the new one (takeSaved).
  var SELF=(function(){
    var m=/\/overlay\/([^\/]+)\.html$/.exec(location.pathname); if(!m) return '';
    var s=decodeURIComponent(m[1]), h=0x811c9dc5;
    for(var i=0;i<s.length;i++){ h^=s.charCodeAt(i); h=Math.imul(h,0x01000193)>>>0; }
    return ('0000000'+h.toString(16)).slice(-8);
  })(), SAVED=null;

  function deriveState(s){
    if(!s.ingest_alive) return 'idle';
    if(s.destinations_total>0 && s.destinations_alive===0) return 'error';
    if(s.phase==='preparing') return 'preparing';
    if(s.phase==='ready') return 'ready';
    if(s.phase==='active') return 'active';
    return 'idle';
  }

  var tweens={};
  function tweenNum(el,to,dp){
    var from=parseFloat(el.getAttribute('data-n')||'0')||0;
    if(Math.abs(to-from)<0.05){ if(el.textContent!==to.toFixed(dp)){el.textContent=to.toFixed(dp);el.setAttribute('data-n',to);} return; }
    var k=el.__k||(el.__k=Math.random());
    cancelAnimationFrame(tweens[k]);
    var t0=performance.now(),dur=400;
    function step(now){
      var t=Math.min(1,(now-t0)/dur),e=1-Math.pow(1-t,3);
      var v=from+(to-from)*e; el.textContent=v.toFixed(dp); el.setAttribute('data-n',v);
      if(t<1) tweens[k]=requestAnimationFrame(step);
    }
    tweens[k]=requestAnimationFrame(step);
  }

  function secs(s,bind){
    if(bind==='armed_delay_ms') return (s.armed_delay_ms||0)/1000;
    if(bind==='buffer_fill_ms') return (s.buffer_fill_ms||0)/1000;
    if(bind==='target_delay_ms') return (s.target_delay_ms||s.armed_delay_ms||s.current_delay_ms||0)/1000;
    return (s[bind]||0)/1000;
  }

  var sessionStart=0, sessionT=0;

  // Phase-aware readout: the default (target_delay_ms) ramps with the
  // buffer while arming, settles to the armed value when ready, and shows
  // the live delay when active - so a "delay readout" counts up as it arms.
  function readout(s,bind){
    if(bind==='bitrate_kbps') return {v:(s.stats&&s.stats.bitrate_kbps)||0,dp:0};
    if(bind==='cuts') return {v:(s.stats&&s.stats.cuts)||0,dp:0};
    if(bind==='dest_alive') return {v:s.destinations_alive||0,dp:0};
    if(bind==='armed_delay_ms') return {v:(s.armed_delay_ms||0)/1000,dp:1};
    if(bind==='buffer_fill_ms') return {v:(s.buffer_fill_ms||0)/1000,dp:1};
    if(s.phase==='preparing') return {v:(s.buffer_fill_ms||0)/1000,dp:1};
    if(s.phase==='ready') return {v:(s.armed_delay_ms||0)/1000,dp:1};
    return {v:(s.target_delay_ms||s.armed_delay_ms||0)/1000,dp:1};
  }

  function applyData(s){
    // DelayReadout
    var rd=document.querySelectorAll('[data-kind="DelayReadout"]');
    rd.forEach(function(el){
      var bind=el.getAttribute('data-bind')||'target_delay_ms';
      var r=readout(s,bind); var v=el.querySelector('.v'); if(v) tweenNum(v,r.v,r.dp);
    });
    // BufferBar + BufferRing fraction
    var frac=0;
    if(s.phase==='preparing'){var tgt=s.armed_delay_ms||s.buffer_target_ms||1;frac=Math.max(0,Math.min(1,(s.buffer_fill_ms||0)/tgt));}
    else if(s.phase==='ready'||s.phase==='active'){frac=1;}
    document.querySelectorAll('[data-kind="BufferBar"] .fill').forEach(function(f){f.style.transform='translateX('+(frac*100-100).toFixed(1)+'%)';});
    // LiquidFill: a full-screen tide that rises with the buffer (full when
    // live). Skip while the widget is auto-hiding so the recede plays out.
    document.querySelectorAll('[data-kind="LiquidFill"] .liquid').forEach(function(l){
      var host=l.parentNode; if(host && (host.classList.contains('ic-gone')||host.hasAttribute('data-ic-gone'))) return;
      // Fixed level overrides the buffer-following fill.
      var lvl=host&&host.getAttribute('data-level');
      if(lvl!=null&&lvl!==''){ l.style.height=lvl+'%'; return; }
      l.style.height=(Math.max(frac, s.phase==='active'||s.phase==='ready'?1:frac)*100).toFixed(1)+'%';
    });
    document.querySelectorAll('[data-kind="BufferRing"]').forEach(function(el){
      var arc=el.querySelector('.arc'); if(arc) arc.style.strokeDashoffset=String(289*(1-frac));
      var rr=readout(s,'target_delay_ms'); var v=el.querySelector('.v'); if(v) tweenNum(v,rr.v,rr.dp);
    });
    // Graph meter - each meter keeps its own history of its bound variable
    // and auto-scales (min..max) so any metric draws a readable curve.
    document.querySelectorAll('[data-kind="BitrateMeter"]').forEach(function(el){
      var bind=el.getAttribute('data-bind')||'bitrate_kbps';
      var hist=el.__spark||(el.__spark=[]);
      hist.push(readout(s,bind).v); if(hist.length>48) hist.shift();
      // Smoothing: an EMA over the window damps jitter so a rock-steady signal
      // reads as a calm line, not amplified noise. 0 = raw, ~1 = glassy.
      var sm=parseFloat(el.getAttribute('data-smooth')); if(isNaN(sm)) sm=0.6;
      var a=Math.max(0,Math.min(0.95,sm)), prev=hist[0], line=[];
      for(var i=0;i<hist.length;i++){ prev=i?prev*a+hist[i]*(1-a):hist[i]; line.push(prev); }
      var mx=Math.max.apply(null,line), mn=Math.min.apply(null,line);
      // Range floor: tiny variation must NOT blow up to full height - a stable
      // stream should look stable. Only a real swing earns the full vertical.
      var rng=Math.max(mx-mn, mx*0.18, 1);
      var pts=line.map(function(y,i){return (i/(Math.max(1,line.length-1))*100).toFixed(1)+','+(30-((y-mn)/rng)*28).toFixed(1);}).join(' ');
      var p=el.querySelector('.spark'); if(p) p.setAttribute('points',pts);
      var area=el.querySelector('.area'); if(area) area.setAttribute('points',pts+' 100,32 0,32');
    });
    // CutCounter
    var cuts=(s.stats&&s.stats.cuts)||0;
    document.querySelectorAll('[data-kind="CutCounter"] .lbl').forEach(function(l){setText(l,(l.getAttribute('data-tpl')||'{n}').replace('{n}',cuts));});
    // DestinationStatus: a dot each (one grey while there are none). A dot
    // that changes keeps its element, so its colour fades across.
    var dests=s.destinations||[];
    document.querySelectorAll('[data-kind="DestinationStatus"] .dots').forEach(function(d){
      var n=Math.max(1,dests.length);
      while(d.children.length<n) d.appendChild(document.createElement('i'));
      while(d.children.length>n) d.removeChild(d.lastChild);
      for(var i=0;i<n;i++){ var c=dests[i]?(dests[i].alive?'up':'down'):''; if(d.children[i].className!==c) d.children[i].className=c; }
    });
    // SessionElapsed: from when the stream began, which the app says, so a
    // page opened mid-stream (a scene switch in OBS) doesn't start from 0.
    sessionStart=s.ingest_alive?(s.live_since_ms||sessionStart||Date.now()):0;
    sessionTick();
  }
  // It ticks by itself, a wake-up a second and only while there is one.
  function sessionTick(){
    clearTimeout(sessionT);
    var els=document.querySelectorAll('[data-kind="SessionElapsed"] .v'); if(!els.length) return;
    var gone=sessionStart?Math.max(0,Date.now()-sessionStart):0;
    els.forEach(function(v){ setText(v,clockText(Math.floor(gone/1000)*1000)); });
    if(sessionStart) sessionT=setTimeout(sessionTick,1000-gone%1000);
  }

  // ---- goals and timers ----
  // The feed says where each stands only when that changes: a running timer
  // comes as the moment it ends, and the page counts down by itself, one
  // wake-up a second and only while a clock on it is running. A page with
  // no goal bar, no timer and no pins does none of this.
  var GOALS=[], TIMERS=[], PINS=[], PREVIEW=false, clockT=0;
  var goalEls=[].slice.call(document.querySelectorAll('[data-kind="Goal"]'));
  var timerEls=[].slice.call(document.querySelectorAll('[data-kind="Timer"]'));
  var pinEls=[].slice.call(document.querySelectorAll('[data-kind="Pins"]'));
  // The timers this page's words say ({{timer.subathon}}), so those words
  // tick with the clock. Words are baked in, so they are read once; in the
  // Studio's preview an edit changes them in place, so they are read anew.
  var wordTimers=null;
  function timerWords(){
    if(wordTimers&&!PREVIEW) return wordTimers;
    var ids={}, said=/\{\{timer\.(\w+)/g, m;
    document.querySelectorAll('[data-has-txt]').forEach(function(el){
      for(var i=0;i<el.attributes.length;i++){ while((m=said.exec(el.attributes[i].value))) ids[m[1]]=1; }
    });
    return (wordTimers=Object.keys(ids));
  }
  // Each goal and timer by name, for text: {{goal.subs}} is the count, and
  // .target, .left, .percent and .name the rest; {{timer.subathon}} the clock.
  function trackerView(view){
    GOALS.forEach(function(g){
      var k='goal.'+g.id, p=Math.max(0,Math.min(1,g.value/(g.target||1)));
      view[k]=g.value; view[k+'.target']=g.target; view[k+'.left']=Math.max(0,g.target-g.value);
      view[k+'.percent']=Math.floor(p*100); view[k+'.name']=g.name;
    });
    TIMERS.forEach(function(t){
      var k='timer.'+t.id;
      view[k]=clockText(t.running?Math.max(0,t.ends_at_ms-Date.now()):t.left_ms); view[k+'.name']=t.name;
    });
    return view;
  }
  // What the Studio shows while there is no goal or timer yet.
  var SAMPLE_GOAL={name:'Sub goal',value:32,target:50}, SAMPLE_TIMER={name:'Subathon',running:false,left_ms:5025000};
  function pick(list,id){
    if(!id) return list[0]||null;
    for(var i=0;i<list.length;i++){ if(list[i].id===id) return list[i]; }
    return null;
  }
  function part(el,cls){ var k='__'+cls; return el[k]||(el[k]=el.querySelector('.'+cls)); }
  function setText(el,t){ if(el&&el.__t!==t){ el.__t=t; el.textContent=t; } }
  function clockText(ms){
    var t=Math.ceil(ms/1000), h=Math.floor(t/3600), m=Math.floor(t/60)%60, s=t%60;
    return (h?h+':'+(m<10?'0':'')+m:m)+':'+(s<10?'0':'')+s;
  }
  function replay(el,cls){ el.classList.remove(cls); void el.offsetWidth; el.classList.add(cls); }
  function paintGoals(){
    goalEls.forEach(function(el){
      var g=pick(GOALS,el.getAttribute('data-goal'))||(PREVIEW?SAMPLE_GOAL:null);
      el.classList.toggle('ic-none',!g); if(!g) return;
      var p=Math.max(0,Math.min(1,g.value/(g.target||1)));
      // More than before (not the first look): say how much, at the fill's end.
      var had=el.__v; el.__v=g.value;
      if(had!=null&&g.value>had){ var add=part(el,'add'); el.style.setProperty('--ic-p',(p*100).toFixed(1)+'%'); add.textContent='+'+(g.value-had); replay(add,'on'); }
      var was=el.__p; if(was===p) return; el.__p=p;
      part(el,'fill').style.transform='translateX('+(p*100-100).toFixed(2)+'%)';
      // Reached just now, not already full when the page opened.
      if(p>=1&&was!=null&&was<1) replay(part(el,'g'),'hit');
    });
  }
  function paintTimers(){
    timerEls.forEach(function(el){
      var t=pick(TIMERS,el.getAttribute('data-timer'))||(PREVIEW?SAMPLE_TIMER:null);
      el.classList.toggle('ic-none',!t); if(!t) return;
      var left=t.running?Math.max(0,t.ends_at_ms-Date.now()):t.left_ms;
      var over=left<=0, end=el.getAttribute('data-end');
      setText(part(el,'v'),over&&end?end:clockText(left));
      el.classList.toggle('over',over);
      el.classList.toggle('soon',t.running&&!over&&left<=60000);
      // It only goes up while running when someone added time: say so. Not
      // from 0:00, where it went up because it was started again.
      var was=el.__left; el.__left=left;
      if(t.running&&was>0&&left-was>1500){ var add=part(el,'add'); add.textContent='+'+clockText(left-was); replay(add,'on'); }
    });
  }
  // The pins up now, or in the Studio's preview, two to style.
  var SAMPLE_PINS=null;
  function pinsNow(){
    if(PINS.length||!PREVIEW) return PINS;
    var now=Date.now();
    if(!SAMPLE_PINS||SAMPLE_PINS[0].ends_at_ms<=now) SAMPLE_PINS=[{id:1,text:'No scope',at_ms:now,ends_at_ms:now+95000},{id:2,text:'Coffee break after this one',at_ms:now,ends_at_ms:0}];
    return SAMPLE_PINS;
  }
  // A card per pin: in as it is put up, a beat when it is asked for again,
  // out when it is done or its time is up.
  function paintPins(){
    var list=pinsNow();
    pinEls.forEach(function(el){
      var box=part(el,'ps'), cards=el.__cards||(el.__cards={}), up={};
      list.forEach(function(p){
        up[p.id]=1;
        var c=cards[p.id];
        if(!c){
          c=cards[p.id]=document.createElement('span'); c.className='pn'; c.__at=p.at_ms;
          var w=document.createElement('span'), n=document.createElement('span');
          w.className='w'; n.className='n'; c.appendChild(w); c.appendChild(n); box.appendChild(c);
        }
        var left=p.ends_at_ms?Math.max(0,p.ends_at_ms-Date.now()):-1;
        setText(part(c,'w'),p.text); setText(part(c,'n'),left<0?'':clockText(left));
        c.classList.toggle('soon',left>=0&&left<=10000);
        if(c.__at!==p.at_ms){ c.__at=p.at_ms; replay(c,'hit'); }
      });
      Object.keys(cards).forEach(function(id){
        if(up[id]) return;
        var c=cards[id]; delete cards[id]; c.classList.remove('hit'); c.classList.add('bye');
        setTimeout(function(){ c.remove(); },350);
      });
    });
  }
  // One wake-up a second, just after the shown second ends, while a clock
  // this page shows (a Timer's, or one its words say) is running. A feed
  // message has just written the words (render), so only a wake-up does.
  function tick(woke){
    clearTimeout(clockT); clockT=0;
    var words=timerWords();
    if(!timerEls.length&&!words.length&&!pinEls.length) return;
    paintTimers();
    paintPins();
    if(woke&&words.length) applyText(curState,buildView(window.__ic_last||{},curState));
    var shown=timerEls.map(function(el){ return pick(TIMERS,el.getAttribute('data-timer')); }), next=0;
    function wakeBy(end){
      var left=end-Date.now();
      if(left>0){ var wait=(left%1000)+25; if(!next||wait<next) next=wait; }
    }
    TIMERS.forEach(function(t){
      if(t.running&&(shown.indexOf(t)>=0||words.indexOf(t.id)>=0)) wakeBy(t.ends_at_ms);
    });
    if(pinEls.length) pinsNow().forEach(function(p){ wakeBy(p.ends_at_ms); });
    if(next) clockT=setTimeout(function(){ tick(true); },next);
  }

  // ---- chat ----
  // The lines as they are said, the message the streamer picked and what
  // chat votes on, from a feed of their own: a page with none of these
  // layers never asks for it.
  var chatEls=[].slice.call(document.querySelectorAll('[data-kind="Chat"]'));
  var pickEls=[].slice.call(document.querySelectorAll('[data-kind="ChatFeature"]'));
  var voteEls=[].slice.call(document.querySelectorAll('[data-kind="Vote"]'));
  var hasChat=chatEls.length+pickEls.length+voteEls.length>0;
  // Bots that answer commands, hidden unless the layer shows them.
  var CHAT_BOTS=' nightbot streamelements moobot fossabot streamlabs soundalerts wizebot botrix kickbot sery_bot pretzelrocks commanderroot ';
  // Lines a layer keeps, and how old one may be to show as the page opens.
  var CHAT_KEEP=40, CHAT_OLD_MS=1800000, CHAT_OUT_MS=300;
  var chatFeed=null, chatNewest=0, PICKED=null, VOTE=null, sideT=0, demoT=0;
  // A layer's own rules (chatRules). Read when they are needed: the
  // Studio's preview changes them in place.
  function rulesOf(el){
    var said=el.getAttribute('data-chat')||'{}';
    if(el.__said!==said){ el.__said=said; try{ el.__rules=JSON.parse(said); }catch(_){ el.__rules={}; } }
    return el.__rules;
  }
  function span(cls,text){ var s=document.createElement('span'); s.className=cls; if(text!=null) s.textContent=text; return s; }
  // A name in its owner's colour, lighter when it is too dark to read on
  // stream; in one of its own, always the same, when they chose none.
  function nameColor(l){
    var m=/^#([0-9a-f]{6})$/i.exec(l.color||'');
    if(!m){ var h=0; for(var i=0;i<l.user.length;i++) h=(h*31+l.user.charCodeAt(i))>>>0; return 'hsl('+(h%360)+',78%,73%)'; }
    var n=parseInt(m[1],16), c=[n>>16,(n>>8)&255,n&255], light=c[0]*0.2126+c[1]*0.7152+c[2]*0.0722;
    var t=light<150?(150-light)/(255-light):0;
    return 'rgb('+c.map(function(x){ return Math.round(x+(255-x)*t); }).join(',')+')';
  }
  // A line's words, its emotes as pictures. Everything a viewer typed goes
  // in as text, never as HTML.
  function chatWords(l,into,reply){
    var pics={}, said='', text=l.text;
    // The answer's own first word, which its reply line already says.
    if(reply) text=text.replace(/^@\S+\s+/,'');
    (l.emotes||[]).forEach(function(e){ pics['$'+e[0]]=e[1]; });
    function flush(){ if(said){ into.appendChild(document.createTextNode(said)); said=''; } }
    function put(word){
      var url=pics['$'+word];
      if(!url){ said+=word; return; }
      flush();
      var img=document.createElement('img');
      img.className='em'; img.alt=word; img.referrerPolicy='no-referrer'; img.decoding='async';
      img.onerror=function(){ img.replaceWith(document.createTextNode(word)); };
      img.src=url; into.appendChild(img);
    }
    text.split(/(\s+)/).forEach(function(word){
      if(pics['$'+word]||word.indexOf(':')<0) put(word); else word.split(/(:[^:\s]+:)/).forEach(put);
    });
    flush();
  }
  function chatLine(cls,l,rules){
    var c=span(cls), hd=span('hd'), nm=span('nm',l.user), tx=span('tx'), reply=l.reply_to&&rules.reply;
    c.setAttribute('data-p',l.platform); c.setAttribute('data-r',l.role||'');
    c.style.setProperty('--nc',nameColor(l));
    if(reply) c.appendChild(span('rp',l.reply_to));
    hd.appendChild(span('pm')); hd.appendChild(span('rb')); hd.appendChild(nm);
    chatWords(l,tx,reply);
    c.appendChild(hd); c.appendChild(tx);
    return c;
  }
  function chatShows(l,rules){
    if(rules.skip.indexOf(l.platform)>=0) return false;
    if(!rules.cmds&&l.text.charAt(0)==='!') return false;
    return rules.bots||CHAT_BOTS.indexOf(' '+l.user.toLowerCase()+' ')<0;
  }
  // The lines already there move to their new places instead of jumping,
  // from wherever the last move had taken them.
  function glide(el,by){
    var box=part(el,'cl'), at=0;
    if(el.__glide){ at=new DOMMatrixReadOnly(getComputedStyle(box).transform).m42; el.__glide.cancel(); }
    if(!by&&!at) return;
    el.__glide=box.animate([{transform:'translateY('+(at+by)+'px)'},{transform:'none'}],{duration:420,easing:'cubic-bezier(.16,1,.3,1)'});
    el.__glide.onfinish=function(){ el.__glide=null; };
  }
  function chatPut(el,lines,still){
    var box=part(el,'cl'), rules=rulesOf(el), before=box.offsetHeight, up=el.__up||(el.__up={});
    lines.forEach(function(l){
      var c=chatLine('cm'+(still?'':' new'),l,rules);
      up[l.id]=c; c.__id=l.id;
      if(rules.top) box.insertBefore(c,box.firstChild); else box.appendChild(c);
      if(rules.stay) setTimeout(function(){ chatDrop(el,c); },Math.max(500,rules.stay*1000-(still?l.__age||0:0)));
    });
    var grew=Math.min(box.offsetHeight-before,el.clientHeight||0);
    if(!still&&grew>0) glide(el,rules.top?-grew:grew);
    while(box.children.length>CHAT_KEEP){ var old=rules.top?box.lastChild:box.firstChild; if(up[old.__id]===old) delete up[old.__id]; old.remove(); }
  }
  // A line goes its way, then its place closes.
  function chatDrop(el,c){
    if(c.__bye||!c.parentNode) return;
    c.__bye=true;
    if(el.__up&&el.__up[c.__id]===c) delete el.__up[c.__id];
    c.classList.remove('new'); c.classList.add('bye');
    var h=c.offsetHeight;
    var shut=c.animate([{height:h+'px',overflow:'hidden'},{height:'0px',marginTop:'0px',marginBottom:'0px',paddingTop:'0px',paddingBottom:'0px',overflow:'hidden'}],{duration:260,delay:CHAT_OUT_MS-40,easing:'cubic-bezier(.4,0,.2,1)',fill:'forwards'});
    shut.onfinish=function(){ c.remove(); };
  }
  function chatTake(lines,now){
    chatEls.forEach(function(el){
      var rules=rulesOf(el), wait=el.__wait||(el.__wait={}), ready=[];
      lines.forEach(function(l){
        var age=Math.max(0,now-l.at_ms);
        if(!chatShows(l,rules)||age>CHAT_OLD_MS||(rules.stay&&age>rules.stay*1000)) return;
        var left=rules.shield*1000-age;
        // The mod shield: the line waits off screen, and one removed
        // meanwhile was never on stream.
        if(left>0){ wait[l.id]=setTimeout(function(){ delete wait[l.id]; chatPut(el,[l]); },left); return; }
        l.__age=age; ready.push(l);
      });
      // What was said before the page opened is there already.
      if(ready.length) chatPut(el,ready,!el.__opened);
      el.__opened=true;
    });
  }
  function chatRemoved(ids){
    chatEls.forEach(function(el){
      var rules=rulesOf(el), up=el.__up||{}, wait=el.__wait||{};
      ids.forEach(function(id){
        if(wait[id]){ clearTimeout(wait[id]); delete wait[id]; }
        var c=up[id]; if(!c) return;
        if(rules.deleted==='vanish'){ chatDrop(el,c); return; }
        delete up[id];
        if(rules.deleted==='note'){
          var before=part(el,'cl').offsetHeight;
          var rp=c.querySelector('.rp'); if(rp) rp.remove();
          c.querySelector('.tx').textContent=rules.gone; c.classList.add('gone');
          if(!rules.top) glide(el,part(el,'cl').offsetHeight-before);
        } else { c.classList.add('cover'); void c.offsetWidth; c.classList.add('on'); }
      });
    });
  }
  // One card at a time in a layer: the last goes as the next comes.
  function chatSwap(el,card){
    var was=el.__card; el.__card=card;
    if(was){ was.classList.remove('new'); was.classList.add('bye'); setTimeout(function(){ was.remove(); },CHAT_OUT_MS); }
    if(card) part(el,'cs').appendChild(card);
  }
  function paintPicked(){
    var now=Date.now(), f=PICKED&&PICKED.ends_at_ms>now?PICKED:null;
    pickEls.forEach(function(el){
      var key=f?f.id+':'+f.ends_at_ms:''; if((el.__key||'')===key) return;
      el.__key=key; chatSwap(el,f?chatLine('fc new',f,rulesOf(el)):null);
    });
  }
  function voteCard(v){
    var c=span('vc new'), hd=span('vh');
    c.appendChild(span('vt')); hd.appendChild(span('vq',v.question)); hd.appendChild(span('vk')); c.appendChild(hd);
    v.answers.forEach(function(a,i){
      var row=span('vr'); row.appendChild(span('vb')); row.appendChild(span('vn',String(i+1)));
      row.appendChild(span('va',a.text)); row.appendChild(span('vv')); c.appendChild(row);
    });
    var left=v.ends_at_ms-Date.now(), bar=c.firstChild;
    if(left>0) bar.animate([{transform:'none'},{transform:'scaleX(0)'}],{duration:left,fill:'forwards'}); else bar.style.transform='scaleX(0)';
    return c;
  }
  function paintVotes(){
    var v=VOTE;
    voteEls.forEach(function(el){
      var key=v?JSON.stringify([v.question,v.ends_at_ms,v.answers.map(function(a){ return a.text; })]):'';
      if((el.__key||'')!==key){ el.__key=key; chatSwap(el,v?voteCard(v):null); void el.offsetWidth; }
      if(!v) return;
      var c=el.__card, how=rulesOf(el).count, best=0, left=v.ends_at_ms-Date.now();
      v.answers.forEach(function(a){ best=Math.max(best,a.votes); });
      setText(part(c,'vk'),v.over||left<=0?'':clockText(left));
      c.classList.toggle('over',!!v.over);
      [].forEach.call(c.querySelectorAll('.vr'),function(row,i){
        var n=v.answers[i].votes, p=v.total?n/v.total*100:0, pct=Math.round(p)+'%';
        part(row,'vb').style.transform='translateX('+(p-100).toFixed(2)+'%)';
        setText(part(row,'vv'),how==='votes'?String(n):how==='both'?n+' · '+pct:pct);
        row.classList.toggle('win',!!v.over&&n>0&&n===best);
      });
    });
  }
  // The picked message and the vote, and a wake-up for what runs out: the
  // message, or the vote's clock, one a second.
  function paintSide(){
    clearTimeout(sideT); sideT=0;
    if(pickEls.length) paintPicked();
    if(voteEls.length) paintVotes();
    var now=Date.now(), next=0;
    if(PICKED&&PICKED.ends_at_ms>now) next=PICKED.ends_at_ms-now+20;
    if(voteEls.length&&VOTE&&!VOTE.over&&VOTE.ends_at_ms>now){ var beat=((VOTE.ends_at_ms-now)%1000)+25; next=next?Math.min(next,beat):beat; }
    if(next) sideT=setTimeout(paintSide,next);
  }
  function takeChat(j){
    var lines=j.lines||[];
    // Ids that count from the start again: the app restarted, so what is up
    // is not what they name.
    if(lines.length&&lines[0].id<=chatNewest) chatEls.forEach(function(el){ el.__up={}; });
    if(lines.length) chatNewest=lines[lines.length-1].id;
    if(chatEls.length){ chatTake(lines,j.now||Date.now()); if(j.removed&&j.removed.length) chatRemoved(j.removed); }
    PICKED=j.featured||null; VOTE=j.vote||null;
    paintSide();
  }
  function chatConnect(){
    // The key the app put in this page as it served it (web.rs chat_key).
    var key=document.querySelector('meta[name="ic-key"]');
    if(PREVIEW||!key||!window.EventSource) return;
    var url='/overlay-chat-events?key='+key.content+(pickEls.length?'&featured=1':'');
    var es=chatFeed=new EventSource(url);
    es.onmessage=function(e){ if(PREVIEW) return; try{ takeChat(JSON.parse(e.data)); }catch(_){} };
    // A dropped feed comes back by itself. One the app turned away does not:
    // it restarted, and this page's key is from before, so load it again.
    es.onerror=function(){
      if(es.readyState!==2) return;
      setTimeout(function(){
        fetch(url).then(function(r){ if(r.body) r.body.cancel(); if(r.status===403) location.reload(); else chatConnect(); }).catch(chatConnect);
      },3000);
    };
  }
  // This overlay was saved again. One of chat layers alone takes its new look
  // as it runs, so what is up on stream stays up and moves to its new place;
  // anything the look can't carry (another script, a layer more or less)
  // loads the page again, as every other overlay does.
  function takeSaved(){
    var again=function(){ location.reload(); }, layers=function(d){ return [].slice.call(d.querySelectorAll('.icw')); }, mine=layers(document);
    if(!hasChat||mine.length!==chatEls.length+pickEls.length+voteEls.length){ again(); return; }
    // (?look leaves the chat key out: a page may only read it without.)
    fetch(location.pathname+'?look=1',{cache:'no-store'}).then(function(r){ return r.text(); }).then(function(html){
      var next=new DOMParser().parseFromString(html,'text/html'), news=layers(next);
      var said=function(d,q,a){ var n=d.querySelector(q); return n?n.getAttribute(a):''; };
      var same=news.length===mine.length&&said(next,'meta[name="ic-build"]','content')===said(document,'meta[name="ic-build"]','content')&&
        said(next,'link[rel="stylesheet"]','href')===said(document,'link[rel="stylesheet"]','href')&&
        news.every(function(n,i){ return n.id===mine[i].id&&n.getAttribute('data-kind')===mine[i].getAttribute('data-kind'); });
      if(!same){ again(); return; }
      document.querySelector('style').textContent=next.querySelector('style').textContent;
      news.forEach(function(n,i){ ['style','data-chat'].forEach(function(a){ mine[i].setAttribute(a,n.getAttribute(a)||''); }); });
      paintSide();
    }).catch(again);
  }
  // The preview's own chat: a few lines that come round again, one of them
  // taken down, a message picked and a vote that fills up and ends.
  var SAMPLE_CHAT=[
    {platform:'twitch',user:'Nat',role:'sub',color:'#ff7f50',text:'that clutch was unreal'},
    {platform:'kick',user:'kova',role:'',color:'',text:'gg'},
    {platform:'youtube',user:'Rhen Alvarez',role:'',color:'',text:'what sens do you play on?'},
    {platform:'twitch',user:'mirelle',role:'mod',color:'#5f9ea0',reply_to:'Rhen Alvarez',text:'@Rhen 0.35 at 800 dpi'},
    {platform:'tiktok',user:'dai.plays',role:'',color:'',text:'first time here, this is so good'},
    {platform:'twitch',user:'xo_vex',role:'',color:'#8a2be2',text:'buy followers at spam.example',bad:true},
    {platform:'twitch',user:'Tomasz',role:'vip',color:'#1e90ff',text:'one more map!'}
  ];
  // The samples' words in the dashboard's language: the lines' in order,
  // then the picked message and the vote's question.
  var demoN=0, DEMO_WORDS=[];
  function chatDemoLine(now,at){
    var s=SAMPLE_CHAT[demoN%SAMPLE_CHAT.length], l={id:++demoN,at_ms:at};
    for(var k in s) l[k]=s[k];
    l.text=DEMO_WORDS[(demoN-1)%SAMPLE_CHAT.length]||s.text;
    chatTake([l],now);
    if(s.bad) setTimeout(function(){ chatRemoved([l.id]); },1500);
  }
  function chatDemo(){
    if(demoT) return;
    if(chatFeed) chatFeed.close();
    clearTimeout(sideT);
    chatEls.forEach(function(el){ part(el,'cl').textContent=''; el.__up={}; el.__opened=false; });
    var now=Date.now(), round=0;
    if(chatEls.length) for(var i=0;i<5;i++) chatDemoLine(now,now-60000);
    PICKED=pickEls.length?{id:1,platform:'twitch',user:'mirelle',role:'mod',color:'#5f9ea0',text:DEMO_WORDS[SAMPLE_CHAT.length]||'chat, that is a new personal best',ends_at_ms:now+86400000}:null;
    function beat(){
      demoT=setTimeout(beat,1000);
      if(document.hidden||!document.documentElement.clientWidth) return; // nobody is looking
      if(chatEls.length&&round%2===0) chatDemoLine(Date.now(),Date.now());
      var k=round%16, at=Date.now();
      if(voteEls.length){
        if(!k) VOTE={question:DEMO_WORDS[SAMPLE_CHAT.length+1]||'Who do I play next?',ends_at_ms:at+12000,answers:[{text:'Jett',votes:0},{text:'Reyna',votes:0},{text:'Sova',votes:0}]};
        VOTE.answers[0].votes=k*2; VOTE.answers[1].votes=Math.ceil(k*3.4); VOTE.answers[2].votes=Math.floor(k*0.8);
        if(k>=12){ VOTE.over=true; }
        VOTE.total=VOTE.answers.reduce(function(n,a){ return n+a.votes; },0);
      }
      paintSide(); round++;
    }
    beat();
  }

  // Per-state text overrides (data-txt-<state>) with live {{var}} support
  // so a Text/StatePill/Banner can read {{delay}}, {{bitrate}}, etc.
  function substVars(t,view){ return t.replace(/\{\{([\w.]+)\}\}/g,function(m,k){ return view&&view[k]!=null?view[k]:''; }); }
  function applyText(stateKey,view){
    document.querySelectorAll('[data-has-txt]').forEach(function(el){
      var lbl=el.querySelector('.lbl'); if(lbl==null||el.__fx) return;
      var t=el.getAttribute('data-txt-'+stateKey); if(t==null) t=el.getAttribute('data-txt-base');
      if(t==null) return;
      t=(t.indexOf('{{')>=0) ? substVars(t,view) : t;
      if(lbl.textContent!==t){ lbl.textContent=t; if(el.hasAttribute('data-fit')) fitText(el); }
    });
    // A picture said in words: shown once there is one.
    document.querySelectorAll('img[data-src-tpl]').forEach(function(img){
      var src=substVars(img.getAttribute('data-src-tpl'),view);
      if(img.__src!==src){ img.__src=src; if(src) img.src=src; else img.removeAttribute('src'); img.style.visibility=src?'':'hidden'; }
    });
  }
  // Words kept to their width shrink until they fit it (never below 30%).
  function fitText(el){
    var lbl=el.querySelector('.lbl'), room=el.clientWidth; if(!lbl||!room) return;
    var now=parseFloat(el.style.getPropertyValue('--ic-fit'))||1, need=lbl.offsetWidth/now;
    el.style.setProperty('--ic-fit', String(need>room ? Math.max(0.3, room/need) : 1));
  }
  // (Measured again when their width changes, and once the fonts are in:
  // they change the words' width.)
  var fitWatch=window.ResizeObserver ? new ResizeObserver(function(seen){ seen.forEach(function(e){ fitText(e.target); }); }) : null;
  document.querySelectorAll('[data-fit]').forEach(function(el){ if(fitWatch) fitWatch.observe(el); });
  // A font is only fetched once words use it (an alert's, as it plays), so
  // each font arriving fits them again too.
  function fitAll(){ document.querySelectorAll('[data-fit]').forEach(fitText); }
  if(document.fonts){ document.fonts.ready.then(fitAll); if(document.fonts.addEventListener) document.fonts.addEventListener('loadingdone', fitAll); }
  // Words that decode (scrambled letters settling, left to right) or type
  // themselves in as a state begins. While they move, the words aren't
  // written over; once settled, they are what they say.
  var GLYPHS='ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789#%&*+<>/';
  function textFx(st){
    document.querySelectorAll('[data-txfx-'+st+']').forEach(function(el){
      var spec=el.getAttribute('data-txfx-'+st).split(':'), lbl=el.querySelector('.lbl');
      if(!lbl) return;
      var kind=spec[0], dur=Math.max(100,+spec[1]||600), t0=performance.now()+(+spec[2]||0), to=lbl.textContent, run={};
      el.__fx=run;
      (function frame(now){
        if(el.__fx!==run) return;
        var p=Math.max(0,Math.min(1,(now-t0)/dur)), n=Math.floor(p*to.length), out='';
        if(kind==='typewriter') out=to.slice(0,n);
        else for(var i=0;i<to.length;i++) out+=i<n||to[i]===' '?to[i]:GLYPHS.charAt(Math.floor(Math.random()*GLYPHS.length));
        lbl.textContent=out;
        if(p<1) requestAnimationFrame(frame); else { el.__fx=null; lbl.textContent=to; }
      })(performance.now());
    });
  }
  // What an alert says, for words and pictures: {{alert.title}},
  // {{alert.text}}, {{alert.message}} (the viewer's own words),
  // {{alert.image}}. The Studio shows a sample until one is played.
  var SAMPLE_ALERT={title:'New follower',text:'Nat',message:'First time here, love the stream!',image:'data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 100 100%22%3E%3Crect width=%22100%22 height=%22100%22 rx=%2224%22 fill=%22%235ac8fa%22/%3E%3Cpath d=%22M50 21l8.6 18.4 20.2 2.3-15 13.8 4.1 19.9L50 65.3 32.1 75.4l4.1-19.9-15-13.8 20.2-2.3z%22 fill=%22%23fff%22/%3E%3C/svg%3E'};
  function alertView(view){
    var a=ALERT||(PREVIEW&&ALERTS?SAMPLE_ALERT:null);
    // The Studio's own play has no picture: it shows the sample's.
    if(a){ view['alert.title']=a.title||''; view['alert.text']=a.text||''; view['alert.message']=a.message||''; view['alert.image']=a.image!=null?a.image:(PREVIEW?SAMPLE_ALERT.image:''); }
    return view;
  }
  // "Alert card" layers: the alerts page drawing one themed card in each
  // (alerts.html ?embed). Still while the Studio edits, played in with an
  // alert, sent out as it ends; blank otherwise.
  var cardEls=[].slice.call(document.querySelectorAll('iframe.ic-card')), cardMode='', alertOn=false;
  function alertCard(){
    var a=ALERT||SAMPLE_ALERT;
    return {title:a.title||'', text:a.text||'', message:a.message||'', image:a.image!=null?a.image:(PREVIEW?SAMPLE_ALERT.image:''), color:a.color||''};
  }
  function postCards(mode,force){
    if(!cardEls.length||(mode===cardMode&&!force)) return;
    cardMode=mode;
    cardEls.forEach(function(f){
      var look={}; try{ look=JSON.parse(f.getAttribute('data-look')||'{}'); }catch(_){}
      try{ f.contentWindow.postMessage({__ic_card:{mode:mode,look:look,card:alertCard(),ms:ALERT&&ALERT.ms}},'*'); }catch(_){}
    });
  }
  cardEls.forEach(function(f){ f.addEventListener('load',function(){ cardMode=''; if(alertOn) postCards('play',true); else if(PREVIEW) postCards('still'); }); });
  // Where the layers are on the canvas: their laid-out boxes, not where a
  // motion has them this frame. Null with none.
  function layersBox(){
    var x0=Infinity, y0=Infinity, x1=-Infinity, y1=-Infinity;
    document.querySelectorAll('.icw').forEach(function(el){
      if(!el.offsetWidth&&!el.offsetHeight) return;
      x0=Math.min(x0,el.offsetLeft); y0=Math.min(y0,el.offsetTop);
      x1=Math.max(x1,el.offsetLeft+el.offsetWidth); y1=Math.max(y1,el.offsetTop+el.offsetHeight);
    });
    return x1>x0&&y1>y0 ? {x:x0, y:y0, w:x1-x0, h:y1-y0} : null;
  }
  function playAlert(a){
    ALERT=a; clearTimeout(alertT); alertOn=true;
    // Its own accent recolours what the design paints in its accent; with
    // no picture, the layers that make room for one close the gap.
    if(/^#[0-9a-f]{6}$/i.test(a.color||'')) body.style.setProperty('--ic-accent',a.color); else body.style.removeProperty('--ic-accent');
    body.toggleAttribute('data-nopic', !alertCard().image);
    body.toggleAttribute('data-nomsg', !a.message);
    forced='active'; body.removeAttribute('data-state'); void body.offsetWidth; lastHideKey='';
    render(window.__ic_last||{});
    postCards('play',true);
    // The page around plays "The design's sound": the design's own, or its
    // first card's theme's. A preview there shows just where its layers are.
    var first=cardEls[0], theme='';
    if(first){ try{ theme=JSON.parse(first.getAttribute('data-look')||'{}').theme||'island'; }catch(_){} }
    try{ parent.postMessage({__ic_design:{theme:theme, sound:body.getAttribute('data-alert-sound')||'', box:layersBox()}},'*'); }catch(_){}
    alertT=setTimeout(function(){ alertOn=false; postCards('out',true); forced='idle'; render(window.__ic_last||{}); },Math.max(1000,+a.ms||6000));
  }

  // CustomHTML bridge: push live state into each sandboxed iframe.
  function pumpCustom(s,view){
    document.querySelectorAll('iframe[data-ic-custom]').forEach(function(f){
      try{ f.contentWindow.postMessage({__ic:1,state:s,view:view},'*'); }catch(e){}
    });
  }

  // Per-state auto-hide: a widget can be told to disappear N ms after a
  // state begins (e.g. show "ON A DELAY" for 8s when going live, then get
  // out of the way so viewers see the gameplay). data-hide-<state>=ms.
  var curState='idle', hideTimers=[], lastHideKey='';
  function clearHideTimers(){ hideTimers.forEach(clearTimeout); hideTimers=[]; }
  function applyHides(stateKey){
    clearHideTimers();
    var goners=document.querySelectorAll('.icw.ic-gone, .icw[data-ic-gone]');
    for(var i=0;i<goners.length;i++){ var g=goners[i]; g.classList.remove('ic-gone'); g.removeAttribute('data-ic-gone'); g.style.transform=''; g.style.transition=''; g.style.animation=''; g.style.opacity=''; g.style.visibility=''; g.style.pointerEvents=''; }
    // __ic_noHide: editor preview keeps widgets up. !AUTOHIDE: see above.
    if(window.__ic_noHide || !AUTOHIDE) return;
    document.querySelectorAll('[data-ah-'+stateKey+']').forEach(function(el){
      var ms=parseInt(el.getAttribute('data-ah-'+stateKey),10)||0;
      if(ms>0) hideTimers.push(setTimeout(function(){
        var ex=el.getAttribute('data-exit-'+stateKey)||'fade';
        el.style.animation='none';
        if(ex==='instant'){ el.style.transition='none'; el.classList.add('ic-gone'); return; }
        // Run an exit KEYFRAME (see base CSS). The reflow
        // commits the animation:none so the exit animation starts cleanly from
        // the current pose; the forwards fill holds opacity:0 until re-show.
        var name = ex==='slide-down'?'ic-x-down':ex==='slide-up'?'ic-x-up':ex==='pop'?'ic-x-pop':'ic-x-fade';
        void el.offsetWidth;
        el.style.animation=name+' .8s ease forwards';
        el.setAttribute('data-ic-gone','1');
        // Stop painting + block clicks once it's faded out.
        hideTimers.push(setTimeout(function(){ el.style.visibility='hidden'; el.style.pointerEvents='none'; }, 850));
      }, ms));
    });
  }
  function render(s){
    if(SELF&&s.saved){
      var n=s.saved[SELF]||0;
      if(SAVED===null) SAVED=n; else if(n!==SAVED){ SAVED=n; takeSaved(); return; }
    }
    var st=forced||deriveState(s);
    if(s.goals) GOALS=s.goals;
    if(s.timers) TIMERS=s.timers;
    if(s.pins) PINS=s.pins;
    var view=buildView(s,st);
    window.__ic_last=s;
    var entered=body.getAttribute('data-state')!==st;
    if(entered){ body.setAttribute('data-state',st); }
    applyText(st,view); // every tick so {{vars}} stay live
    if(entered) textFx(st);
    var key=st+'|'+(window.__ic_noHide?'1':'0');
    if(key!==lastHideKey){ lastHideKey=key; applyHides(st); }
    curState=st;
    applyData(s);
    if(goalEls.length) paintGoals();
    if(PREVIEW&&!alertOn) postCards('still');
    tick(false);
    pumpCustom(view,view);
  }

  function buildView(s,st){
    return alertView(trackerView(viewOf(s,st)));
  }
  function viewOf(s,st){
    var br=(s.stats&&s.stats.bitrate_kbps)||0;
    var tgt=s.armed_delay_ms||s.buffer_target_ms||1;
    var pct=s.phase==='preparing'?Math.round(Math.max(0,Math.min(1,(s.buffer_fill_ms||0)/tgt))*100):(s.phase==='ready'||s.phase==='active'?100:0);
    return {
      state:st, phase:s.phase,
      delay:+secs(s,'target_delay_ms').toFixed(1),
      armed:+(((s.armed_delay_ms||0)/1000).toFixed(1)),
      bufferPct:pct, bitrate:br,
      destAlive:s.destinations_alive||0, destTotal:s.destinations_total||0,
      cutCount:(s.stats&&s.stats.cuts)||0,
      ingest:!!s.ingest_alive,
      goals:GOALS, timers:TIMERS, pins:PINS
    };
  }

  // What this overlay draws on its screen, for the dashboard's preview to
  // zoom onto: every visible element but the full-screen layers.
  function drawnBounds(){
    var W=innerWidth||1920, H=innerHeight||1080, x0=W, y0=H, x1=0, y1=0, all=document.body.getElementsByTagName('*');
    for(var i=0;i<all.length;i++){
      var r=all[i].getBoundingClientRect();
      if(r.width<2||r.height<2||r.width*r.height>W*H*0.8) continue;
      // Parked off screen, waiting to slide in: not drawn yet.
      if(r.right<=0||r.left>=W||r.bottom<=0||r.top>=H) continue;
      var cs=getComputedStyle(all[i]);
      if(cs.visibility==='hidden'||cs.display==='none'||cs.opacity==='0') continue;
      x0=Math.min(x0,Math.max(0,r.left)); y0=Math.min(y0,Math.max(0,r.top));
      x1=Math.max(x1,Math.min(W,r.right)); y1=Math.max(y1,Math.min(H,r.bottom));
    }
    return x1>x0&&y1>y0 ? {x0:x0,y0:y0,x1:x1,y1:y1} : null;
  }

  // Sim override from the Studio canvas (inert in OBS). noHide keeps
  // auto-hide widgets visible while the user edits a state.
  window.addEventListener('message',function(ev){
    var d=ev.data; if(!d) return;
    // From this app only: a saved overlay is sandboxed (its own origin is
    // opaque, its address is the app's), the Studio's canvas is a srcdoc
    // (no address, the app's origin).
    if(d.__ic_alert&&ALERTS&&(ev.origin===location.origin||ev.origin===window.origin)){ playAlert(d.__ic_alert); return; }
    // A line typed on the Chat page, to see it in the preview.
    if(d.__ic_say&&PREVIEW&&hasChat){ chatTake([{id:++demoN,at_ms:Date.now(),platform:d.__ic_say.platform,user:d.__ic_say.user,role:'broadcaster',color:'',text:String(d.__ic_say.text)}],Date.now()); return; }
    // The dashboard's preview asks what this draws, to zoom onto it.
    if(d.__ic_bounds&&ev.source&&(ev.origin===location.origin||ev.origin===window.origin)){ ev.source.postMessage({__ic_drawn:drawnBounds()},ev.origin); return; }
    if(d.__ic_sim){
      PREVIEW=true;
      if(hasChat){ if(d.sample&&d.sample.chat) DEMO_WORDS=d.sample.chat; chatDemo(); }
      // The preview's sample alert, in the dashboard's language.
      if(d.sample&&typeof d.sample.title==='string'){ SAMPLE_ALERT.title=d.sample.title; SAMPLE_ALERT.text=String(d.sample.text||''); SAMPLE_ALERT.message=String(d.sample.message||''); }
      window.__ic_noHide=!!d.noHide;
      // An alert design keeps what it is doing (an alert playing) unless told.
      forced=d.forceState||(ALERTS?forced||'idle':null);
      // replay: drop the state attribute + reflow so one-shot entrance
      // animations restart even when re-selecting the same state.
      if(d.replay){ body.removeAttribute('data-state'); void body.offsetWidth; lastHideKey=''; }
      // rehide: re-arm every auto-hide timer from the current frame (after a
      // Studio edit) WITHOUT restarting entrance animations, so all hides stay
      // in lockstep instead of drifting until the next replay cycle.
      if(d.rehide){ lastHideKey=''; }
      render(d.state||window.__ic_last||{});
    }
  });

  // /overlay-events and /overlay-state, not /events and /state. A saved
  // overlay runs in an OBS browser source that cannot log in, and the
  // overlay feed is the read-only payload it is allowed to have; the
  // dashboard's needs a session, which is why an overlay pointed at it
  // froze the moment a dashboard password was set.
  function connect(){
    if(window.EventSource){
      try{
        var es=new EventSource('/overlay-events');
        es.onmessage=function(e){ try{ render(JSON.parse(e.data)); }catch(_){} };
        es.onerror=function(){ es.close(); setTimeout(poll,1000); };
        return;
      }catch(_){}
    }
    poll();
  }
  function poll(){ function t(){ fetch('/overlay-state').then(function(r){return r.json();}).then(render).catch(function(){}); } t(); setInterval(t,500); }
  // Seed a believable idle frame so a forced-state preview renders instantly.
  render(window.__ic_seed||{ingest_alive:false,phase:'idle',destinations_total:0,destinations_alive:0,stats:{cuts:0,bitrate_kbps:0}});
  connect();
  // A beat later, so a preview says it is one before the feed opens.
  if(hasChat) setTimeout(chatConnect,150);
})();
`;

  // The tiny script injected INTO each CustomHTML sandboxed iframe so the
  // author's snippet gets window.ic + {{var}} substitution for free.
  const CUSTOM_BRIDGE = String.raw`
<script>
(function(){
  var cbs=[];
  window.ic={state:{},delay:0,phase:'idle',bufferPct:0,bitrate:0,destAlive:0,destTotal:0,cutCount:0,
    onUpdate:function(f){cbs.push(f); if(window.ic.state) try{f(window.ic.state);}catch(e){}},
    bind:function(sel,key){ window.ic.onUpdate(function(s){ document.querySelectorAll(sel).forEach(function(n){ n.textContent=s[key]; }); }); }};
  function subst(s){
    document.querySelectorAll('[data-ic-tpl]').forEach(function(n){
      var tpl=n.getAttribute('data-ic-tpl');
      n.textContent=tpl.replace(/\{\{([\w.]+)\}\}/g,function(_,k){return (s[k]!=null)?s[k]:'';});
    });
  }
  // Wrap any text node containing {{ }} once, on load.
  window.addEventListener('DOMContentLoaded',function(){
    var walk=document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT,null);
    var hits=[],n; while(n=walk.nextNode()){ if(/\{\{[\w.]+\}\}/.test(n.nodeValue)) hits.push(n); }
    hits.forEach(function(t){ var sp=document.createElement('span'); sp.setAttribute('data-ic-tpl',t.nodeValue); t.parentNode.replaceChild(sp,t); });
  });
  window.addEventListener('message',function(ev){
    var d=ev.data; if(!d||!d.__ic) return; var v=d.view||d.state||{};
    window.ic.state=v; window.ic.delay=v.delay; window.ic.phase=v.phase; window.ic.bufferPct=v.bufferPct;
    window.ic.bitrate=v.bitrate; window.ic.destAlive=v.destAlive; window.ic.destTotal=v.destTotal; window.ic.cutCount=v.cutCount;
    subst(v); cbs.forEach(function(f){ try{f(v);}catch(e){} });
  });
})();
</script>`;

  // A script as an overlay carries it: no comment lines, no indentation.
  // Line breaks stay, so the script reads (and runs) as written.
  function compactJs(js) {
    return js.split('\n').map(function (line) { return line.trim(); })
      .filter(function (line) { return line && line.slice(0, 2) !== '//'; }).join('\n');
  }
  const RUNTIME_SHIPPED = compactJs(RUNTIME_JS);
  const BRIDGE_SHIPPED = compactJs(CUSTOM_BRIDGE);
  // This file's fingerprint (FNV-1a over its own source), written into
  // every overlay it bakes: a saved overlay with another one was baked by
  // an older Studio, and the dashboard bakes it again (Studio.upgradeSaved).
  const BUILD = (function () {
    const s = icOverlayModule.toString();
    let h = 0x811c9dc5;
    for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
    return ('0000000' + h.toString(16)).slice(-8);
  })();

  // ---- bake(doc) -> self-contained static HTML string ----

  function bake(doc) {
    doc = normalize(doc);
    const usedAnim = {};
    let widgetCssAll = '';
    let bodyHtml = '';

    doc.widgets.forEach(function (w, idx) {
      if (!w.id) w.id = 'w' + idx;
      widgetCssAll += widgetCss(w, doc.theme);
      // Where it sits (a full-screen kind's own CSS fills the screen). In the
      // stylesheet, like its colours, and before its states: an inline style
      // would win over a state's own place and look.
      if (!kindOf(w).full) widgetCssAll += '#' + cssId(w.id) + '{' + anchorCss(w.anchor, w.offset) + '}';
      const sc = stateCss(w);
      widgetCssAll += sc.css;
      Object.keys(sc.anims).forEach(function (k) { usedAnim[k] = true; });
      if (w.base.anim && w.base.anim.style !== 'instant') usedAnim[w.base.anim.style] = true;

      let style = '';
      // Per-widget effect tuning, emitted as inline CSS vars the widget CSS
      // reads (with fallbacks, so an untuned widget looks exactly as before).
      // --ic-spd-mul: animation speed; --ic-sm: data-driven transition
      // smoothness (seconds); --ic-wav: LiquidFill wave intensity.
      if (w.speed != null && +w.speed !== 1) style += '--ic-spd-mul:' + r(Math.max(0.1, +w.speed)) + ';';
      if (w.smooth != null && (w.kind === 'LiquidFill' || w.kind === 'BufferBar' || w.kind === 'BufferRing')) {
        style += '--ic-sm:' + r(Math.max(0, +w.smooth)) + 's;';
      }
      if (w.kind === 'LiquidFill' && w.wave != null && +w.wave !== 1) style += '--ic-wav:' + r(Math.max(0, +w.wave)) + ';';
      if (w.kind === 'BufferRing' && w.ringWidth != null) style += '--ic-ring-w:' + r(Math.max(1, +w.ringWidth)) + ';';
      if (w.kind === 'EdgeAccent') {
        if (w.edgeWidth != null) style += '--ic-edge-w:' + r(Math.max(0, +w.edgeWidth)) + 'px;';
        if (w.glow != null) style += '--ic-glow:' + r(Math.max(0, +w.glow)) + 'px;';
      }
      if (w.kind === 'CornerFrame') {
        if (w.frameSize != null) style += '--ic-cf-size:' + r(Math.max(8, +w.frameSize)) + 'px;';
        if (w.frameWidth != null) style += '--ic-cf-w:' + r(Math.max(1, +w.frameWidth)) + 'px;';
      }

      // Per-state text overrides surfaced as data attributes for the runtime.
      let dataAttrs = 'data-kind="' + esc(w.kind) + '"';
      // LiquidFill fixed level (vs the default buffer-following fill).
      if (w.kind === 'LiquidFill' && w.level != null && w.level !== 'buffer') {
        dataAttrs += ' data-level="' + r(Math.max(0, Math.min(100, +w.level))) + '"';
      }
      if (w.kind === 'DelayReadout') dataAttrs += ' data-bind="' + esc(w.bind || 'target_delay_ms') + '"';
      if (w.kind === 'Goal') {
        dataAttrs += ' data-goal="' + esc(w.goal || '') + '"';
        if (w.smooth != null) style += '--ic-sm:' + r(Math.max(0, +w.smooth)) + 's;';
      }
      if (CHAT_KINDS.indexOf(w.kind) >= 0) dataAttrs += ' data-chat="' + esc(chatRules(w)) + '"';
      if (w.kind === 'Timer') dataAttrs += ' data-timer="' + esc(w.timer || '') + '" data-end="' + esc(w.end || '') + '"';
      if (w.kind === 'BitrateMeter') {
        dataAttrs += ' data-bind="' + esc(w.bind || 'bitrate_kbps') + '"';
        if (w.smooth != null) dataAttrs += ' data-smooth="' + r(Math.max(0, Math.min(0.95, w.smooth))) + '"';
      }
      // CutCounter is intentionally excluded: its label is the live count
      // (driven by applyData via data-tpl), so per-state text overrides
      // would fight the counter. The rest take per-state text overrides.
      if (w.kind === 'Text' && w.fit) dataAttrs += ' data-fit';
      const hasText = WORD_KINDS.indexOf(w.kind) >= 0;
      if (hasText) {
        dataAttrs += ' data-has-txt data-txt-base="' + esc(shownText(w)) + '"';
        STATES.forEach(function (st) {
          const sp = (w.states && w.states[st.key]) || {};
          if (sp.text != null) dataAttrs += ' data-txt-' + st.key + '="' + esc(sp.text) + '"';
          // Words that decode or type themselves in as this state begins:
          // how, for how long, after how long (the runtime's textFx). Not
          // in a state that hides them: an alert's words would scramble or
          // go blank as it leaves.
          const said = sp.visible !== false && animsForState(w, w.always ? {} : sp, st.key).filter(function (a) { return a && (a.style === 'decode' || a.style === 'typewriter'); })[0];
          if (said) dataAttrs += ' data-txfx-' + st.key + '="' + said.style + ':' + Math.round(+said.duration_ms || 600) + ':' + Math.round(+said.delay_ms || 0) + '"';
        });
      }
      // Per-state auto-hide-after-ms (+ exit style): show, then leave.
      STATES.forEach(function (st) {
        const sp = (w.states && w.states[st.key]) || {};
        if (sp.hide_after_ms && sp.hide_after_ms > 0) {
          dataAttrs += ' data-ah-' + st.key + '="' + Math.round(sp.hide_after_ms) + '"';
          if (sp.exit) dataAttrs += ' data-exit-' + st.key + '="' + esc(sp.exit) + '"';
        }
      });

      if (w.kind === 'CustomHTML') {
        const frag = bakeCustom(w);
        bodyHtml += '<div class="icw" id="' + esc(cssId(w.id)) + '" style="' + esc2(style) + '" ' + dataAttrs + '>' +
          '<iframe data-ic-custom sandbox="allow-scripts" srcdoc="' + esc(frag) + '"></iframe></div>';
      } else {
        let inner = widgetInner(w);
        if (w.kind === 'CutCounter') {
          // Words without the number's place in them come before it.
          const words = w.base.text || '';
          const tplv = words.indexOf('{n}') >= 0 ? words : (words ? words + ' ' : '') + '{n}';
          inner = '<span class="lbl" data-tpl="' + esc(tplv) + '">0</span>';
        }
        bodyHtml += '<div class="icw" id="' + esc(cssId(w.id)) + '" style="' + esc2(style) + '" ' + dataAttrs + '>' + inner + '</div>';
      }
    });

    let animCss = '';
    Object.keys(usedAnim).forEach(function (k) { if (KEYFRAMES[k]) animCss += KEYFRAMES[k] + '\n'; });

    // A doc read back from a file in the overlays folder is anyone's: its
    // colours, fonts and easings all land in this stylesheet, and the
    // Studio previews it on the dashboard's own origin. None may close the
    // <style> element: `\3c ` is CSS's own escape for `<`, so a real `<`
    // inside a CSS string still reads as one.
    // The overlay's own CSS comes last, so it wins over everything above.
    const css = (themeCss(doc.theme) + '\n' + BASE_CSS + '\n' + animCss + widgetCssAll + '\n' + (doc.css || ''))
      .split('<').join('\\3c ');
    const families = doc.widgets.map(function (w) { return w.font_family; })
      .filter(function (name, i, all) { return FONTS[name] != null && all.indexOf(name) === i; });
    // The editable source doc rides along inside an HTML comment, URL-
    // encoded so its payload can never contain "-->". OBS ignores it; the
    // Studio extracts it on load via readDoc() to re-edit. One file does
    // double duty: lean live overlay + its own editable source.
    const docComment = '<!--ic-doc:' + encodeURIComponent(JSON.stringify(doc)) + '-->';
    return '<!doctype html>\n' + docComment +
      '\n<!-- Baked by InstantClone Overlay Studio. Edit in the dashboard, not here. -->\n' +
      '<html><head><meta charset="utf-8"><meta name="ic-kind" content="' + docPurpose(doc) + '"><meta name="ic-build" content="' + BUILD + '"><title>' + esc(doc.name) + '</title>\n' + fontLink(families) +
      '<style>\n' + css + '\n</style></head>\n<body data-state="idle" data-purpose="' + docPurpose(doc) + '"' +
      (docPurpose(doc) === 'alerts' && doc.sound ? ' data-alert-sound="' + esc(doc.sound) + '"' : '') + (doc.stays_up ? ' data-stays-up' : '') + '>\n' + bodyHtml + '\n' +
      '<script>' + RUNTIME_SHIPPED + '</' + 'script>\n</body></html>\n';
  }

  // Pull the editable doc back out of a baked overlay's HTML. Returns null
  // for legacy / hand-written overlays that carry no ic-doc comment.
  function readDoc(html) {
    const m = String(html).match(/<!--ic-doc:([^]*?)-->/);
    if (!m) return null;
    try { return JSON.parse(decodeURIComponent(m[1])); } catch (e) { return null; }
  }

  // attribute-value escaping for inline style attrs
  function esc2(s) { return String(s == null ? '' : s).split('"').join('&quot;'); }

  // CustomHTML iframe document: author CSS + HTML + bridge + author JS.
  function bakeCustom(w) {
    const c = w.custom || defaultCustom();
    return '<!doctype html><html><head><meta charset="utf-8"><style>' +
      'html,body{margin:0;background:transparent;overflow:hidden}\n' + (c.css || '') +
      '</style></head><body>' + (c.html || '') + BRIDGE_SHIPPED +
      '<script>try{\n' + (c.js || '') + '\n}catch(e){console.error(e)}</' + 'script>' +
      '</body></html>';
  }

  function normalize(doc) {
    const d = JSON.parse(JSON.stringify(doc || {}));
    if (!d.name) d.name = 'Untitled overlay';
    if (!d.canvas) d.canvas = { w: 1920, h: 1080, safe_area: true };
    d.theme = Object.assign(defaultTheme(), d.theme || {});
    if (!Array.isArray(d.widgets)) d.widgets = [];
    // Only the kinds the Studio knows: a made-up one has no CSS or markup,
    // and its name would land in the page as is.
    d.widgets = d.widgets.filter(function (w) {
      return w && KINDS.some(function (k) { return k.key === w.kind; });
    });
    d.widgets.forEach(function (w) {
      if (!w.base) w.base = { color: '#5ac8fa', opacity: 1, text: null, anim: { style: 'fade', duration_ms: 400, easing: 'ease-out', delay_ms: 0 } };
      if (!w.states) w.states = {};
      if (!w.offset) w.offset = { x: 32, y: 32 };
      if (!w.size) w.size = { w: 200, h: 80 };
      upgradeWidget(w);
    });
    return d;
  }

  // ---- Built-in presets (client-side; fork-on-edit) ----
  // One per audience archetype. Every preset is subtle by default,
  // animated, single-idea, and fully editable once forked into the Studio.

  function W(kind, o) {
    o = o || {};
    const w = defaultWidget(kind, o.id || kind.toLowerCase());
    if (o.anchor) w.anchor = o.anchor;
    if (o.offset) w.offset = o.offset;
    if (o.size) w.size = o.size;
    if (o.font_px) w.font_px = o.font_px;
    if (o.bind) w.bind = o.bind;
    if (o.unit != null) w.unit = o.unit;
    if (o.icon) w.icon = o.icon;
    if (o.shape) w.shape = o.shape;
    if (o.color) w.base.color = o.color;
    if (o.opacity != null) w.base.opacity = o.opacity;
    if (o.text != null) w.base.text = o.text;
    if (o.anim) w.base.anim = o.anim;
    if (o.states) w.states = o.states;
    if (o.custom) w.custom = o.custom;
    return w;
  }
  const A = function (style, duration_ms, easing) {
    return { style: style, duration_ms: duration_ms, easing: easing || 'ease-out', delay_ms: 0 };
  };
  // One colour + motion per delay-state so every state reads at a glance:
  // grey idle, AMBER filling, CYAN armed, GREEN live, RED error.
  const GREY = '#8a8f9a', AMBER = '#ffb73a', CYAN = '#5ac8fa', GREEN = '#54e38e',
        RED = '#ff5a5a';

  // Build a 6-state map from a compact spec. idle hides by default; pass
  // `idle` to override (e.g. the technical panel stays visible at idle).
  // Each listed state is forced visible unless it says otherwise.
  function S6(o) {
    const m = { idle: o.idle || { visible: false } };
    ['preparing', 'ready', 'active', 'error'].forEach(function (k) {
      if (o[k]) m[k] = Object.assign({ visible: true }, o[k]);
    });
    // Every shipped preset clears itself 4s after going live (fades out), so the
    // overlay gets out of the way once viewers have registered the delay.
    if (m.active) { m.active.hide_after_ms = 4000; m.active.exit = 'fade'; }
    return m;
  }

  function preset(name, tag, hint, widgets) {
    return { name: name, tag: tag, hint: hint, version: 1, canvas: { w: 1920, h: 1080, safe_area: true }, widgets: widgets };
  }

  const PRESETS = [
    preset('Whisper', 'Minimal', 'A tiny top-left delay number: amber filling, cyan armed, green live.', [
      W('DelayReadout', {
        anchor: 'top-left', offset: { x: 96, y: 62 }, font_px: 40, bind: 'target_delay_ms', color: CYAN,
        states: S6({
          preparing: { color: AMBER, anim: A('slide-down', 420) },
          ready: { color: CYAN, anim: A('fade', 300) },
          active: { color: GREEN, anim: A('breathe', 3000) },
          error: { color: RED, anim: A('shake', 420) }
        })
      })
    ]),

    preset('Corner Glass', 'Minimal', 'Bottom-right ring that fills amber, locks cyan, breathes green live.', [
      W('BufferRing', {
        anchor: 'bottom-right', offset: { x: 96, y: 62 }, size: { w: 132, h: 132 }, font_px: 36, color: CYAN,
        states: S6({
          preparing: { color: AMBER },
          ready: { color: CYAN },
          active: { color: GREEN, anim: A('breathe', 3000) },
          error: { color: RED, anim: A('pulse', 700) }
        })
      })
    ]),

    preset('Pulse Dot', 'Casual', 'A live dot + label that pulses faster while arming, then clears once live.', [
      W('PulsingDot', {
        anchor: 'top-right', offset: { x: 252, y: 72 }, size: { w: 18, h: 18 }, color: CYAN,
        states: S6({
          preparing: { color: AMBER, anim: A('pulse', 700) },
          ready: { color: CYAN, anim: A('pulse', 1400) },
          active: { color: GREEN, anim: A('pulse', 2200) },
          error: { color: RED, anim: A('pulse', 500) }
        })
      }),
      W('StatePill', {
        anchor: 'top-right', offset: { x: 96, y: 62 }, font_px: 30, text: 'DELAY', color: CYAN,
        states: S6({
          preparing: { text: 'BUFFERING', color: AMBER, anim: A('slide-left', 360) },
          ready: { text: 'ARMED', color: CYAN },
          active: { text: 'ON DELAY', color: GREEN },
          error: { text: 'DROPPED', color: RED, anim: A('shake', 400) }
        })
      })
    ]),

    preset('Heartbeat', 'Ambient', 'A beating pulse with radar ripples - amber arming, green live.', [
      W('Heartbeat', {
        anchor: 'bottom-left', offset: { x: 110, y: 96 }, size: { w: 120, h: 120 }, color: CYAN,
        states: S6({
          preparing: { color: AMBER },
          ready: { color: CYAN },
          active: { color: GREEN },
          error: { color: RED }
        })
      })
    ]),

    preset('Edge', 'Ambient', 'A glowing screen border that breathes while arming and pulses with light when live.', [
      W('EdgeAccent', {
        color: CYAN, opacity: 0.75,
        states: S6({
          preparing: { color: AMBER, anim: A('glow', 1600) },
          ready: { color: CYAN, anim: A('glow', 3200) },
          active: { color: GREEN, anim: A('glow', 2600) },
          error: { color: RED, anim: A('pulse', 700) }
        })
      }),
      W('StatePill', {
        anchor: 'bottom', offset: { x: -74, y: 64 }, font_px: 26, text: 'DELAY ON', color: CYAN,
        states: S6({
          preparing: { text: 'ARMING DELAY', color: AMBER },
          ready: { text: 'DELAY ARMED', color: CYAN },
          active: { text: 'DELAY ON', color: GREEN },
          error: { text: 'DESTINATION DROPPED', color: RED, anim: A('shake', 400) }
        })
      })
    ]),

    preset('Tide', 'Ambient', 'A liquid that rises from the bottom as the delay arms, full and rippling once live.', [
      W('LiquidFill', {
        color: CYAN,
        states: S6({
          preparing: { color: AMBER },
          ready: { color: CYAN },
          active: { color: GREEN },
          error: { color: RED }
        })
      }),
      W('StatePill', {
        anchor: 'bottom', offset: { x: 0, y: 70 }, font_px: 26, text: 'ON A DELAY', color: CYAN,
        states: S6({
          preparing: { text: 'ARMING DELAY', color: AMBER },
          ready: { text: 'DELAY ARMED', color: CYAN },
          active: { text: 'ON A DELAY', color: GREEN },
          error: { text: 'SIGNAL LOST', color: RED, anim: A('shake', 400) }
        })
      })
    ]),

    preset('Frame', 'Tournament', 'Corner brackets, an ARMING/ARMED/ON AIR chip, and a live readout.', [
      W('CornerFrame', {
        color: CYAN,
        states: S6({
          preparing: { color: AMBER }, ready: { color: CYAN }, active: { color: GREEN },
          error: { color: RED, anim: A('pulse', 700) }
        })
      }),
      W('StatePill', {
        anchor: 'top', offset: { x: 0, y: 64 }, font_px: 34, text: 'ON AIR', color: CYAN,
        states: S6({
          preparing: { text: 'ARMING', color: AMBER, anim: A('slide-down', 400) },
          ready: { text: 'ARMED', color: CYAN },
          active: { text: 'ON AIR', color: GREEN },
          error: { text: 'SIGNAL LOST', color: RED, anim: A('flash', 300, 'linear') }
        })
      }),
      W('DelayReadout', {
        anchor: 'top-right', offset: { x: 96, y: 62 }, font_px: 30, bind: 'target_delay_ms', color: CYAN,
        states: S6({
          preparing: { color: AMBER }, ready: { color: CYAN }, active: { color: GREEN },
          error: { color: RED }
        })
      })
    ]),

    preset('Badge', 'Just Chatting', 'A corner badge with a clear word per state for your chat.', [
      W('StatePill', {
        anchor: 'bottom-left', offset: { x: 96, y: 62 }, font_px: 30, text: 'DELAY', color: CYAN,
        states: S6({
          preparing: { text: 'DELAY LOADING', color: AMBER, anim: A('slide-right', 380) },
          ready: { text: 'DELAY READY', color: CYAN },
          active: { text: 'ON A DELAY', color: GREEN },
          error: { text: 'STREAM ISSUE', color: RED, anim: A('shake', 400) }
        })
      })
    ]),

    preset('Status Panel', 'Technical', 'Delay, buffer, bitrate and destinations - greyed at idle, lit by state.', [
      W('DelayReadout', { anchor: 'top-left', offset: { x: 96, y: 62 }, font_px: 34, bind: 'target_delay_ms', color: CYAN,
        states: S6({ idle: { visible: true, color: GREY }, preparing: { color: AMBER }, ready: { color: CYAN }, active: { color: GREEN }, error: { color: RED } }) }),
      W('BufferBar', { anchor: 'top-left', offset: { x: 96, y: 112 }, size: { w: 180, h: 8 }, color: CYAN,
        states: S6({ idle: { visible: true, color: GREY }, preparing: { color: AMBER }, ready: { color: CYAN }, active: { color: GREEN }, error: { color: RED } }) }),
      W('BitrateMeter', { anchor: 'top-left', offset: { x: 96, y: 134 }, size: { w: 180, h: 32 }, color: CYAN,
        states: S6({ idle: { visible: true, color: GREY }, preparing: { color: CYAN }, ready: { color: CYAN }, active: { color: GREEN }, error: { color: RED } }) }),
      W('DestinationStatus', { anchor: 'top-left', offset: { x: 96, y: 178 }, color: CYAN,
        states: S6({ idle: { visible: true }, preparing: { visible: true }, ready: { visible: true }, active: { visible: true }, error: { visible: true } }) })
    ]),

    preset('Custom Start', 'Power', 'An empty canvas with one CustomHTML widget wired to live data.', [
      W('CustomHTML', {
        anchor: 'center', offset: { x: 0, y: 0 }, size: { w: 360, h: 140 },
        custom: defaultCustom(),
        states: S6({ idle: { visible: true }, preparing: { visible: true }, ready: { visible: true }, active: { visible: true }, error: { visible: true } })
      })
    ])
  ];

  // Transform-based animations look broken on full-screen layers (the
  // whole viewport slides/shakes), so those widgets only offer opacity
  // effects. This is the fix for "some effects don't work".
  const FULLSCREEN_KINDS = ['EdgeAccent', 'BackgroundTint', 'LiquidFill', 'CornerFrame'];
  const FULLSCREEN_ANIMS = ['instant', 'fade', 'breathe', 'glow', 'flash'];
  function animsFor(kind) {
    if (FULLSCREEN_KINDS.indexOf(kind) >= 0) return ANIMS.filter(function (a) { return FULLSCREEN_ANIMS.indexOf(a.key) >= 0; });
    return ANIMS.filter(function (a) { return !a.words || WORD_KINDS.indexOf(kind) >= 0; });
  }

  // ---- public API ----
  root.ICOverlay = {
    PRESETS: PRESETS,
    bake: bake, readDoc: readDoc,
    STATES: STATES, ANCHORS: ANCHORS, ANIMS: ANIMS, EASINGS: EASINGS, animsFor: animsFor,
    KINDS: KINDS, BINDINGS: BINDINGS, ICONS: ICONS, SHAPES: SHAPES, FONTS: Object.keys(FONTS), SYSTEM_FONT: SYSTEM_FONT,
    CHAT_LOOKS: CHAT_LOOKS, CHAT_IN: CHAT_IN, CHAT_OUT: CHAT_OUT, CHAT_KINDS: CHAT_KINDS, CHAT_MARKS: CHAT_MARKS,
    defaultDoc: defaultDoc, defaultWidget: defaultWidget, defaultCustom: defaultCustom, trackerDoc: trackerDoc,
    defaultTheme: defaultTheme, iconSvg: iconSvg, upgradeDoc: upgradeDoc, docPurpose: docPurpose, oneLook: oneLook, ownLooks: ownLooks, copyLook: copyLook,
    sizing: sizing, animsForState: animsForState,
    alertDoc: alertDoc, alertPreset: alertPreset, alertCardDoc: alertCardDoc, alertLookDoc: alertLookDoc, ALERT_THEMES: ALERT_THEMES,
    BUILD: BUILD
  };

})(typeof window !== 'undefined' ? window : this);
