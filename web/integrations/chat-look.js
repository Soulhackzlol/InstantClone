// ---------------------------------------------------------------- Chat overlay step

// The "Chat overlay" step: another look for a while, emoji over the stream,
// or viewers styling their own messages. How a look is drawn is made in
// Overlay › Chat; this only picks which one, and when.

// The styles that come with it, by the names in chat-overlay/looks.js
// (strings.test.mjs keeps the two lists the same).
const CHAT_STYLES = ['Bubbles', 'Clean', 'Panel', 'Liquid', 'Seats', 'Thread', 'Neon', 'Aura', 'VIP', 'Platforms', 'Sticker', 'Loud',
  'Cozy', 'Hacker', 'Broadcast', 'Stripe', 'Toasts', 'Subtitles', 'Ticker', 'LED', 'Strip'];
const CHAT_LOOK_DOES = {look:'Take another look for a while', emoji:'Throw an emoji', viewer:'Let the viewer style their own messages', back:'Go back to its own look'};
const CHAT_LOOK_NEW = {look:{look:'Surprise me', seconds:'60'}, emoji:{emoji:'🎉', how:'rain'}, viewer:{can:'colour,font,size,edge,motion'}, back:{}};
const EMOJI_WAYS = [['float', 'Float up'], ['burst', 'Burst'], ['rain', 'Rain'], ['bounce', 'Bounce'], ['big', 'One big one'], ['combo', 'Combo']];
const EMOJI_QUICK = ['🎉', '🔥', '❤️', '😂', '👏', '💜', '🚀', '💀'];
const VIEWER_PARTS = [['colour', 'Colors'], ['font', 'Font'], ['size', 'Size'], ['edge', 'Shape and edge'], ['motion', 'Motion']];

// The chat overlays and the styles saved in each, read when a step needs
// them and again once they are old: they are made on another tab.
const ChatOverlays = {
  FRESH_MS:10000,
  list:null, readAt:0, loading:false,
  want(){
    if (this.loading || Date.now() - this.readAt < this.FRESH_MS) return;
    this.loading = true;
    queueMicrotask(() => this.load());
  },
  async load(){
    try {
      const all = await (await fetch('/overlays', {cache:'no-store'})).json();
      const chats = all.filter(o => o.kind === 'chat');
      this.list = await Promise.all(chats.map(async o => ({slug:o.slug, name:o.name || o.slug, mine:await this.stylesOf(o.slug)})));
    } catch(_){ this.list = this.list || []; }
    this.loading = false;
    this.readAt = Date.now();
    const o = OWNERS[Modal.kind];
    if (o && o.render) o.render();
  },
  async stylesOf(slug){
    try {
      const page = await (await fetch(`/overlay/${encodeURIComponent(slug)}.html?look=1`, {cache:'no-store'})).text();
      const saved = new DOMParser().parseFromString(page, 'text/html').getElementById('ic-look');
      return (JSON.parse(saved.textContent).mine || []).map(m => ['mine' + m.id, m.name]);
    } catch(_){ return []; }
  },
  // Your own styles: the same in every chat overlay (chat-editor/files.js).
  mine(){ return ((this.list || [])[0] || {}).mine || []; },
  lookName(p){
    const own = this.mine().find(([id]) => id === p.look);
    return own ? own[1] : p.look || '…';
  },
};

// What the step changes, as fields. The builder and the simple editor show
// the same ones; `n` says which of the moment's steps they belong to.
function chatLookFieldsHtml(step, h, n = ''){
  ChatOverlays.want();
  const p = step.params, list = ChatOverlays.list || [];
  const attrs = name => `data-bind="cl" data-name="${name}" data-n="${n}"`;
  const pick = (name, label, items) => `<div class="dff"><label>${label}</label><select class="ic-input" ${attrs(name)}>${items.map(([v, l, own]) =>
    `<option value="${esc(v)}"${v === (p[name] || '') ? ' selected' : ''}${own ? ' translate="no"' : ''}>${esc(l)}</option>`).join('')}</select></div>`;
  const type = (name, label, ph) => `<div class="dff"><label>${label}</label><input class="ic-input" ${attrs(name)} value="${esc(p[name] || '')}" placeholder="${esc(ph)}" spellcheck="false"></div>`;
  const chip = (act, v, label, on) => `<button type="button" class="ovc-chip${on ? ' on' : ''}" data-act="${act}" data-v="${esc(v)}" data-n="${n}" aria-pressed="${on}"><span>${esc(label)}</span></button>`;
  const which = () => {
    if (!list.length) return ChatOverlays.list && !n ? '<div class="muted">No chat overlay yet. <a href="#" data-act="cl-open">Make one</a>, and it shows there.</div>' : '';
    if (list.length === 1 && !p.overlay) return '';
    const known = !p.overlay || list.some(o => o.slug === p.overlay);
    return pick('overlay', 'On', [['', 'Every chat overlay']].concat(list.map(o => [o.slug, o.name, true]), known ? [] : [[p.overlay, p.overlay + ' (deleted)', true]]));
  };
  const fields = {
    look:() => {
      if (/\{/.test(p.look || '')) return type('look', 'Look: a value that holds a style\'s name, or Surprise me', '{args}') + type('seconds', 'For how long (seconds)', '60');
      const own = ChatOverlays.mine();
      const items = [['Surprise me', 'Surprise me']].concat(own.map(([id, name]) => [id, name, true]), CHAT_STYLES.map(s => [s, s]));
      if (p.look && !items.some(([v]) => v === p.look)) items.push([p.look, p.look.startsWith('mine') ? 'A deleted style' : p.look]);
      if (!p.look) items.unshift(['', 'Pick a style']);
      const named = lookFromViewer(h);
      return pick('look', 'Look', items.concat(named ? [[named, 'The one the viewer names']] : []))
        + (own.length || !ChatOverlays.list ? '' : '<div class="muted">Add a style in <a href="#" data-act="cl-open">Overlay › Chat</a> and it shows here too.</div>')
        + type('seconds', 'For how long (seconds)', '60');
    },
    emoji:() => type('emoji', 'Emoji, or a value like {arg1}', '🎉')
      + `<div class="ovc-chips" translate="no">${EMOJI_QUICK.map(e => chip('cl-emoji', e, e, e === p.emoji)).join('')}</div>`
      + pick('how', 'How it flies', EMOJI_WAYS),
    viewer:() => `<div class="dff"><label>They can change</label><div class="ovc-chips">${VIEWER_PARTS.map(([id, label]) => chip('cl-can', id, label, viewerParts(p).includes(id))).join('')}</div></div>`
      + '<div class="muted">They type it in chat: <span class="mono" translate="no">!me pink glow</span>, <span class="mono" translate="no">!me navy text gold</span>. It stays theirs until <span class="mono" translate="no">!me reset</span>, and it can\'t make a message unreadable.</div>',
    back:() => '',
  };
  return which() + (fields[p.action] || fields.look)();
}
// The value a viewer's words are in, where the moment has them.
function lookFromViewer(h){
  const known = varsFor(h).map(v => v.name);
  return h.trigger.type === 'chat_command' ? '{args}' : known.includes('input') ? '{input}' : '';
}
function viewerParts(p){ return (p.can || '').split(',').map(x => x.trim()).filter(Boolean); }
// A step set to do something else starts with what that needs.
function setChatLookAction(step, action, h){
  const {overlay = ''} = step.params;
  step.params = Object.assign({overlay, action}, CHAT_LOOK_NEW[action]);
  if (action === 'viewer') step.params.words = lookFromViewer(h) || '{args}';
}
function chatLookInput(step, el, h){
  if (el.dataset.bind !== 'cl' || !step) return false;
  if (el.dataset.name === 'action') setChatLookAction(step, el.value, h);
  else step.params[el.dataset.name] = el.value;
  return true;
}
function chatLookAct(step, a, el, owner){
  if (!step || (a !== 'cl-emoji' && a !== 'cl-can')) return false;
  const v = el.dataset.v, p = step.params;
  if (a === 'cl-emoji') p.emoji = v;
  else {
    const now = viewerParts(p), next = now.includes(v) ? now.filter(x => x !== v) : now.concat(v);
    p.can = VIEWER_PARTS.map(([id]) => id).filter(id => next.includes(id)).join(',');
  }
  owner.changed();
  return true;
}
// Overlay › Chat, where how it looks is made and any of this can be tried.
function showChatPage(){
  showTab('overlay');
  showSubTab('overlay', 'chat');
}
function openChatOverlay(){
  whenClosed(showChatPage);
}
function chatLookLabel(p){
  if (p.action === 'emoji') return `Throw ${highlightVars(p.emoji || '…')} over the stream`;
  if (p.action === 'viewer') return 'The viewer\'s messages take the look they typed';
  if (p.action === 'back') return 'The chat overlay goes back to its own look';
  const secs = highlightVars(p.seconds || '60');
  return p.look === 'Surprise me' ? `The chat overlay takes a surprise look for ${secs} s`
    : `The chat overlay looks like ${highlightVars(ChatOverlays.lookName(p))} for ${secs} s`;
}
function chatLookMissing(p){
  return {look:!(p.look || '').trim() && 'pick the look the chat takes', emoji:!(p.emoji || '').trim() && 'pick an emoji',
    viewer:!viewerParts(p).length && 'pick what viewers can change', back:''}[p.action || 'look'] || '';
}
// Three lines of chat, wearing what the step gives them.
function chatLookPreview(p, cls){
  const line = (who, says, look = '') => `<div class="ig-cl-line${look}"><b translate="no">${who}</b><span>${says}</span></div>`;
  const lines = {
    emoji:line('Nat', 'that was clean') + `<div class="ig-cl-fly" translate="no">${esc(/\{/.test(p.emoji || '') ? '🎉' : p.emoji || '🎉')}</div>`,
    viewer:line('Nat', '!me pink glow') + line('Nat', 'look at my messages now', ' mine' + viewerParts(p).map(part => ' has-' + part).join('')),
  }[p.action] || line('Nat', 'that was clean', p.action === 'back' ? '' : ' worn') + line('Wren', 'new look, who dis', p.action === 'back' ? '' : ' worn b');
  return `<div class="${cls} ig-pv-chatlook">${lines}</div>`;
}
