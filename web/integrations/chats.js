// ---------------------------------------------------------------- chats

// Connections > Chats: the chats InstantClone reads, one row each. Your
// stream's chats, every Twitch channel you stream to among them, join when
// you go live there; extra chats (a friend, a co-stream) join while you're live or always, and run only the chat
// commands you let them. Every change saves at once.

const CHAT_PLATFORMS = {
  twitch: {name:'Twitch', color:'#a78bfa', d:'M4 3h16v11l-5 5h-4l-3 3v-3H4zM10 8v4M15 8v4', host:'twitch.tv/'},
  kick: {name:'Kick', color:'#53fc18', d:'M7 4v16M17 4l-8 8 8 8', host:'kick.com/'},
  youtube: {name:'YouTube', color:'#ff4e45', d:'M3 8a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3zM10 9v6l5-3z', host:'youtube.com/@'},
  tiktok: {name:'TikTok', color:'#25f4ee', d:'M14 3v11a4 4 0 1 1-4-4M14 3c0 3 2 5 5 5', host:'tiktok.com/@'},
};
// [pill class, words] for each reader state the app reports.
const CHAT_STATES = {
  ready:['', 'Joins when you\'re live'], joining:['', 'Joining…'], reading:['ok', 'Connected'], offline:['', 'Not live yet'],
  retrying:['warn', 'Retrying'], paused:['warn', 'Paused'],
};
const CHAT_WHO = [['off', 'Off'], ['mods', 'Mods'], ['everyone', 'Everyone'], ['people', 'Pick people']];
const CHAT_SAMPLES = ['twitch.tv/luna_plays', 'kick.com/nightowl', 'youtube.com/@cozyvods', 'luna_plays'];
/** A pasted link or name: [platform or '' for a bare name, channel]; null when it can't be one. */
const CHAT_LINKS = [
  ['twitch', /twitch\.tv\/([A-Za-z0-9_]{3,25})/i],
  ['kick', /kick\.com\/([A-Za-z0-9_-]{3,25})/i],
  ['youtube', /youtube\.com\/(?:channel\/)?(@?[A-Za-z0-9_.-]{3,30})/i],
  ['tiktok', /tiktok\.com\/@?([A-Za-z0-9_.]{2,24})/i],
];
function parseChatLink(text){
  const t = text.trim();
  if (!t) return null;
  for (const [platform, re] of CHAT_LINKS){
    const m = t.match(re);
    if (m) return [platform, m[1].replace(/^@/, '')];
  }
  return /^@?[A-Za-z0-9_.-]{2,30}$/.test(t) ? ['', t.replace(/^@/, '')] : null;
}
const chatIcon = p => `<span class="dcard-icon" style="--dc:${CHAT_PLATFORMS[p].color}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${CHAT_PLATFORMS[p].d}"/></svg></span>`;
const chatHost = (p, ch) => CHAT_PLATFORMS[p].host + ch;
const allDests = () => (typeof lastDests !== 'undefined' && Array.isArray(lastDests)) ? lastDests : [];

const Chats = {
  // The add or edit form: {target:'extra'|'via', index, link, platform,
  // channel, when, who, people, commands}; null when closed.
  form:null,
  // The own channel being typed ('kick', 'youtube', 'tiktok'), or null.
  editing:null,
  found:null,
  lookupTimer:0,

  config(){ return JSON.parse(JSON.stringify((S.data.chats || {}).config || {kick:'', youtube:'', tiktok:'', tiktok_on:false, via:[], extra:[]})); },
  // The platforms with a chat to read: your own, and the added ones.
  setUp(){
    const cfg = this.config(), main = (S.data.twitch || {}).main;
    return Object.keys(CHAT_PLATFORMS).filter(p => (p === 'twitch' ? main && main.login : cfg[p] && (p !== 'tiktok' || cfg.tiktok_on))
      || [...cfg.via, ...cfg.extra].some(c => c.platform === p));
  },
  // Your own channels, as {key, platform, channel}: what a chat trigger or an
  // overlay can be limited to. The logged-in Twitch has the key `twitch:`,
  // so it stays the same after logging in with another account.
  ownChannels(){
    const main = (S.data.twitch || {}).main;
    const own = ((S.data.chats || {}).status || []).filter(s => s.kind !== 'extra');
    return [...(main && main.login ? [{key:'twitch:', platform:'twitch', channel:main.login}] : []),
      ...own.map(({key, platform, channel}) => ({key, platform, channel}))];
  },
  status(key){ return ((S.data.chats || {}).status || []).find(s => s.key === key); },
  // A chat's color and word. One read all the time doesn't wait for you to go live.
  stateOf(st){
    const always = this.config().extra.some(c => c.when === 'always' && `${c.platform}:${c.channel}` === st.key);
    return CHAT_STATES[always && st.state === 'ready' ? 'joining' : st.state] || ['', st.state];
  },
  pill(key){
    const st = this.status(key) || {key, state:'ready', note:''};
    const [cls, words] = this.stateOf(st);
    return `<span class="ic-pill ${cls}" data-chat-pill="${esc(key)}" title="${esc(st.note || '')}"><span class="dot"></span><span class="ic-pill-v">${esc(words)}</span></span>`;
  },
  noteOf(key){
    const st = this.status(key);
    return st && st.note ? `<div class="dcard-host ch-why" data-chat-note="${esc(key)}">${esc(st.note)}</div>` : '';
  },
  // How the strip and the card head sum it up.
  summary(){
    const main = (S.data.twitch || {}).main;
    const twitch = main && main.login && !this.liveElsewhere() ? [{state: main.chat === 'connected' ? 'reading' : 'joining'}] : [];
    const status = [...twitch, ...((S.data.chats || {}).status || [])];
    if (!status.length) return ['todo', 'Set up'];
    if (status.some(s => s.state === 'retrying' || s.state === 'paused')) return ['warn', 'retrying'];
    const reading = status.filter(s => s.state === 'reading').length;
    return reading ? ['ok', `${reading} reading`] : ['', plural(status.length, 'chat')];
  },

  // Your Twitch destinations' other channels.
  streamed(){ return ((S.data.chats || {}).status || []).filter(s => s.kind === 'streamed'); },
  // Live on Twitch, and none of it on the logged-in channel.
  liveElsewhere(){ return !!S.data.twitch_other_channel && this.streamed().some(s => s.state !== 'ready'); },
  // What the Twitch rows are drawn from.
  drawnFrom(){ return JSON.stringify([this.streamed().map(s => [s.key, s.destination]), this.liveElsewhere()]); },

  html(){
    const cfg = this.config();
    this.drawn = this.drawnFrom();
    return `<div class="sys-section ig-form ch-pane">
      <div class="ch-sec"><span class="ic-label">Your stream's chats</span><span>Each joins when you go live there</span></div>
      <div class="ig-accts" data-flip>${this.twitchRow()}${this.streamedRows()}${this.ownRow(cfg, 'kick')}${this.ownRow(cfg, 'youtube')}${this.viaRows(cfg)}${this.tiktokRow(cfg)}</div>
      <div class="ch-sec"><span class="ic-label">Extra chats</span><span>A friend or a co-stream</span></div>
      <div class="ig-accts" data-flip>${cfg.extra.map((x, i) => this.extraRow(x, i)).join('')}
        ${this.form && this.form.target === 'extra' ? this.formHtml() : `<button class="dest-add ig-add-row" data-act="ch-add" data-target="extra" data-key="ch-add"><span class="dest-add-icon">${svg('plus')}</span>Add a chat</button>`}</div>
      <div class="ch-foot"><i></i><span>Kick, YouTube and TikTok need no login. Each chat runs on its own: if one stops, the rest keep going.</span></div>
      <div class="ig-form-actions ch-open"><button class="ic-btn ic-btn-ghost ig-small" data-act="ch-obs">Chat in OBS</button><button class="ic-btn ic-btn-primary ig-small" data-act="ch-popout">Open chat</button></div>
    </div>`;
  },
  twitchRow(){
    const t = S.data.twitch, login = t.main && t.main.login;
    const right = login && this.liveElsewhere() && t.main.chat === 'connected'
      ? '<span class="ic-pill"><span class="dot"></span><span class="ic-pill-v">Not streaming here</span></span>'
      : login ? `<span class="ic-pill ${t.main.chat === 'connected' ? 'ok' : 'warn'}"><span class="dot"></span><span class="ic-pill-v">${t.main.chat === 'connected' ? 'Connected' : esc('chat ' + t.main.chat)}</span></span>`
      : '<button class="ic-btn ic-btn-ghost ig-small" data-act="conn-tab" data-tab="twitch">Connect</button>';
    return `<div class="ig-acct" data-key="ch-tw">${chatIcon('twitch')}<div class="dcard-id"><div class="dcard-name">Twitch</div>
      <div class="dcard-host">${login ? `<span translate="no">${esc(login)}</span> · from your Twitch login` : 'Connect Twitch to read its chat'}</div></div>${right}</div>`;
  },
  // A Twitch destination with another account's key brings that channel's
  // chat by itself: a row like any other.
  streamedRows(){
    return this.streamed().map(s => `<div class="ig-acct" data-key="ch-to-${esc(s.key)}">${chatIcon('twitch')}<div class="dcard-id"><div class="dcard-name">Twitch</div>
      <div class="dcard-host"><span translate="no">${esc(s.channel)}</span> · from your destination <span translate="no">${esc(s.destination)}</span></div>${this.noteOf(s.key)}</div>
      <div class="ch-r">${this.pill(s.key)}</div></div>`).join('');
  },
  ownRow(cfg, p){
    const channel = cfg[p], name = CHAT_PLATFORMS[p].name, key = `${p}:${channel}`;
    const hasDest = allDests().some(d => d.platform === p);
    if (!channel || this.editing === p){
      return `<div class="ig-acct ch-ask" data-key="ch-${p}">${chatIcon(p)}<div class="dcard-id"><div class="dcard-name">${name}</div>
        <div class="dcard-host ch-q">${p === 'kick' ? 'Which Kick channel is yours?' : 'Which YouTube channel is yours?'}</div></div>
        <div class="ch-fix"><input class="ic-input mono" data-bind="ch-own-${p}" value="${esc(channel || '')}" placeholder="${p === 'kick' ? 'kick.com/yourname' : 'youtube.com/@yourname'}" aria-label="Your ${name} channel" spellcheck="false">
        <button class="ic-btn ic-btn-primary ig-small" data-act="ch-own-save" data-p="${p}">Use</button>
        ${channel ? `<button class="ic-btn ic-btn-ghost ig-small" data-act="ch-own-cancel">Cancel</button>` : ''}</div></div>`;
    }
    const right = hasDest ? this.pill(key)
      : `<span class="ic-pill" title="Joins when a ${name} destination goes live"><span class="dot"></span><span class="ic-pill-v">No ${name} destination</span></span>`;
    return `<div class="ig-acct" data-key="ch-${p}">${chatIcon(p)}<div class="dcard-id"><div class="dcard-name">${name}</div>
      <div class="dcard-host mono" translate="no">${esc(chatHost(p, channel))}</div>${this.noteOf(key)}</div>
      <div class="ch-r">${right}<button class="ic-btn ic-btn-ghost ig-small" data-act="ch-own-edit" data-p="${p}">Change</button></div></div>`;
  },
  // Channels a Restream or custom destination reaches: they join while it
  // streams. Shown under each such destination, or once if there is none.
  viaRows(cfg){
    const via = allDests().filter(d => d.platform === 'restream' || d.platform === 'custom');
    if (!via.length && !cfg.via.length) return '';
    const subs = cfg.via.map((c, i) => `<div class="ig-acct ch-sub" data-key="ch-via-${esc(c.platform)}-${esc(c.channel)}">${chatIcon(c.platform)}
      <div class="dcard-id"><div class="dcard-name" translate="no">${esc(c.channel)}</div><div class="dcard-host">${CHAT_PLATFORMS[c.platform].name}</div>${this.noteOf(`${c.platform}:${c.channel}`)}</div>
      <div class="ch-r">${this.pill(`${c.platform}:${c.channel}`)}<button class="ic-btn-tiny" data-act="ch-via-del" data-i="${i}" aria-label="Remove ${esc(c.channel)}">${svg('x')}</button></div></div>`).join('');
    const names = via.map(d => d.name).join(', ') || 'Restream or a custom server';
    const adding = this.form && this.form.target === 'via';
    return `<div class="ig-acct" data-key="ch-via"><span class="dcard-icon ig-ic-via">${svg('refresh')}</span><div class="dcard-id"><div class="dcard-name" translate="no">${esc(names)}</div>
      <div class="dcard-host">Its channels join while it streams</div></div>
      ${adding ? '' : '<button class="ic-btn ic-btn-ghost ig-small" data-act="ch-add" data-target="via">Add its channels</button>'}</div>${subs}${adding ? this.formHtml() : ''}`;
  },
  tiktokRow(cfg){
    const on = cfg.tiktok_on, key = `tiktok:${cfg.tiktok}`;
    const asking = on && (!cfg.tiktok || this.editing === 'tiktok');
    const host = !on ? 'Read your TikTok LIVE chat' : cfg.tiktok ? `<span class="mono" translate="no">${esc(chatHost('tiktok', cfg.tiktok))}</span>` : 'Which TikTok account is yours?';
    return `<div class="ig-acct${on ? '' : ' ch-dim'}" data-key="ch-tiktok">${chatIcon('tiktok')}<div class="dcard-id"><div class="dcard-name">TikTok</div>
        <div class="dcard-host">${host}</div>${on && cfg.tiktok ? this.noteOf(key) : ''}</div>
        ${asking ? `<div class="ch-fix"><input class="ic-input mono" data-bind="ch-own-tiktok" value="${esc(cfg.tiktok)}" placeholder="@yourname" aria-label="Your TikTok name" spellcheck="false">
          <button class="ic-btn ic-btn-primary ig-small" data-act="ch-own-save" data-p="tiktok">Use</button>
          ${cfg.tiktok ? '<button class="ic-btn ic-btn-ghost ig-small" data-act="ch-own-cancel">Cancel</button>' : ''}</div>` : ''}
        <div class="ch-r">${on && cfg.tiktok && !asking ? this.pill(key) : ''}
          <span class="dcard-status ig-flag warn" title="TikTok has no public chat API"><span class="d-dot"></span><span class="dcard-status-l">Unofficial</span></span>
          ${on && cfg.tiktok && !asking ? '<button class="ic-btn ic-btn-ghost ig-small" data-act="ch-own-edit" data-p="tiktok">Change</button>' : ''}
          <button type="button" class="ig-switch${on ? ' on' : ''}" role="switch" aria-checked="${on}" aria-label="Read my TikTok chat (via Euler Stream)" data-act="ch-tiktok"><span></span></button></div></div>
      ${on ? '<div class="ch-note">Read through the free Euler Stream service: it gets your room number, never a login. Up to 100 connections a day; past that, only TikTok pauses.</div>' : ''}`;
  },
  extraRow(x, i){
    const who = (CHAT_WHO.find(w => w[0] === x.who) || CHAT_WHO[0])[1];
    const key = `${x.platform}:${x.channel}`;
    if (this.form && this.form.target === 'extra' && this.form.index === i) return '';
    return `<div class="ig-acct" data-key="ch-x-${esc(key)}">${chatIcon(x.platform)}<div class="dcard-id"><div class="dcard-name" translate="no">${esc(x.channel)}</div>
      <div class="dcard-host">${CHAT_PLATFORMS[x.platform].name} · ${x.when === 'always' ? 'Always' : 'While I\'m live'} · Commands: ${who}</div>${this.noteOf(key)}</div>
      <div class="ch-r">${this.pill(key)}<button class="ic-btn ic-btn-ghost ig-small" data-act="ch-edit" data-i="${i}">Edit</button>
      <button class="ic-btn-tiny" data-act="ch-del" data-i="${i}" aria-label="Remove ${esc(x.channel)}">${svg('x')}</button></div></div>`;
  },
  // The chat commands set up, for "Which commands".
  commands(){
    const all = new Set();
    for (const i of S.data.integrations || []){
      for (const h of i.handlers || []) if (h.trigger && h.trigger.type === 'chat_command' && h.trigger.command) all.add(h.trigger.command);
    }
    return [...all].sort();
  },
  formHtml(){
    const f = this.form, extra = f.target === 'extra';
    const seg = (list, field, act) => `<div class="sub-tabs ig-seg">${list.map(([v, label]) => `<button type="button" class="sub-tab${f[field] === v ? ' on' : ''}" data-act="${act}" data-v="${v}">${label}</button>`).join('')}</div>`;
    const cmds = this.commands();
    const which = f.who !== 'off' && extra ? `${f.who === 'people' ? `<div class="dff"><label>These people</label><input class="ic-input mono" data-bind="ch-people" value="${esc(f.people.join(', '))}" placeholder="luna_plays, nightowl" spellcheck="false"></div>` : ''}
      <div class="dff"><label>Which commands</label>${cmds.length ? `<div class="ch-chips">${cmds.map(c => `<button type="button" class="ch-chip${f.commands.includes(c) ? ' on' : ''}" aria-pressed="${f.commands.includes(c)}" data-act="ch-cmd" data-v="${esc(c)}" translate="no">${esc(c)}</button>`).join('')}</div>` : ''}
        <div class="muted">${!cmds.length ? 'You have no chat commands yet.' : f.commands.length ? 'Only the ones picked.' : 'None picked: all your chat commands.'}</div></div>` : '';
    return `<div class="sys-section ig-form ch-form" data-key="ch-form">
      <div class="ic-label">${f.index != null ? 'Edit chat' : extra ? 'Add a chat' : 'Add a channel it reaches'}</div>
      <div class="dff"><label>Channel link or name</label><input class="ic-input mono" data-bind="ch-link" value="${esc(f.link)}" placeholder="twitch.tv/name, kick.com/name, youtube.com/@name" spellcheck="false" autocomplete="off"></div>
      <div data-ch-live>${this.liveHtml()}</div>
      ${extra ? `<div class="dfg"><div class="dff"><label>Join</label>${seg([['live', 'While I\'m live'], ['always', 'Always']], 'when', 'ch-when')}</div>
        <div class="dff"><label>Chat commands from here</label>${seg(CHAT_WHO, 'who', 'ch-who')}</div></div>${which}` : ''}
      <div class="ig-form-actions"><button class="ic-btn ic-btn-ghost" data-act="ch-cancel">Cancel</button><button class="ic-btn ic-btn-primary" data-act="ch-save">${f.index != null ? 'Save' : 'Add'}</button></div>
    </div>`;
  },
  // The part of the form that follows the link as it is typed.
  liveHtml(){
    const f = this.form;
    if (!f.link.trim()) return `<div class="ch-try"><span class="muted">Try:</span>${CHAT_SAMPLES.map(s => `<button type="button" data-act="ch-try" data-v="${esc(s)}" translate="no">${esc(s)}</button>`).join('')}</div>`;
    const parsed = parseChatLink(f.link);
    if (!parsed) return '<div class="dcard-host ch-q">That doesn\'t look like a channel link or name.</div>';
    let out = '';
    if (!parsed[0]){
      out += `<div class="dff"><label>Which platform is "${esc(parsed[1])}" on?</label><div class="sub-tabs ig-seg">${Object.keys(CHAT_PLATFORMS).map(p => `<button type="button" class="sub-tab${f.platform === p ? ' on' : ''}" data-act="ch-pick" data-v="${p}">${CHAT_PLATFORMS[p].name}</button>`).join('')}</div></div>`;
    }
    const fd = this.found;
    if (fd && fd.platform === f.platform && fd.channel === f.channel){
      const note = fd.error ? fd.error : !fd.known ? 'Twitch channel' : fd.live ? 'Live now' : 'Not live right now: it joins when it goes live';
      out += `<div class="ig-acct ch-found${fd.error ? ' bad' : ''}">${chatIcon(f.platform)}<div class="dcard-id"><div class="dcard-name" translate="no">${esc(fd.name || f.channel)}</div><div class="dcard-host">${esc(note)}</div></div></div>`;
    } else if (f.platform){
      out += `<div class="ig-acct ch-found">${chatIcon(f.platform)}<div class="dcard-id"><div class="dcard-name" translate="no">${esc(f.channel)}</div><div class="dcard-host"><span class="ig-spin"></span> Looking it up…</div></div></div>`;
    }
    return out;
  },
  // Reads the link into the form and looks the channel up, a moment after
  // the typing stops.
  follow(link){
    const f = this.form;
    f.link = link;
    const parsed = parseChatLink(link);
    f.channel = parsed ? parsed[1] : '';
    if (parsed && parsed[0]) f.platform = parsed[0];
    if (parsed && !parsed[0] && !CHAT_PLATFORMS[f.platform]) f.platform = '';
    this.paintLive();
    clearTimeout(this.lookupTimer);
    if (f.platform && f.channel) this.lookupTimer = setTimeout(() => this.lookup(), 500);
  },
  async lookup(){
    const f = this.form;
    if (!f || !f.platform || !f.channel) return;
    const asked = [f.platform, f.channel];
    const r = await api('/connections/chats/lookup', {platform:asked[0], channel:asked[1]});
    if (!this.form || this.form.platform !== asked[0] || this.form.channel !== asked[1]) return;
    this.found = r.ok === false ? {platform:asked[0], channel:asked[1], error:r.error} : Object.assign(r, {channel:asked[1]});
    this.paintLive();
  },
  paintLive(){
    const live = q('[data-ch-live]');
    if (live) live.innerHTML = this.liveHtml();
  },
  // States change while the card is open: only the pills follow. The Twitch
  // rows are drawn again when they change, once nothing is being typed.
  paint(){
    if (this.drawnFrom() !== this.drawn && !this.form && !this.editing && !q('.ch-pane input:focus')) return Conn.render();
    for (const s of (S.data.chats || {}).status || []){
      const pill = q(`[data-chat-pill="${CSS.escape(s.key)}"]`);
      if (!pill) continue;
      const [cls, words] = this.stateOf(s);
      pill.className = `ic-pill ${cls}`;
      pill.title = s.note || '';
      pill.querySelector('.ic-pill-v').textContent = words;
    }
  },
  input(el){
    const bind = el.dataset.bind;
    if (bind === 'ch-link' && this.form) this.follow(el.value);
    else if (bind === 'ch-people' && this.form) this.form.people = el.value.split(/[\s,]+/).map(s => s.replace(/^@/, '').trim()).filter(Boolean);
  },
  // Saves the whole setup; `after` runs once it is saved, before the redraw.
  async save(cfg, done, after){
    const r = await api('/connections/chats', cfg);
    if (!r.ok){ toast(r.error || 'Could not save it', 'err', 6000); return false; }
    await refreshData();
    if (after) after();
    Conn.render();
    if (done) toast(done, 'ok');
    return true;
  },
  openForm(target, index){
    const x = index != null ? this.config().extra[index] : null;
    this.form = x
      ? {target, index, link:chatHost(x.platform, x.channel), platform:x.platform, channel:x.channel, when:x.when, who:x.who, people:x.people || [], commands:x.commands || []}
      : {target, index:null, link:'', platform:'', channel:'', when:'live', who:'off', people:[], commands:[]};
    this.found = null;
    Conn.render();
    focusField('ch-link');
    if (x) this.lookup();
  },
  async act(a, el){
    const cfg = this.config(), f = this.form;
    switch (a){
      case 'ch-add': this.openForm(el.dataset.target, null); return true;
      case 'ch-edit': this.openForm('extra', Number(el.dataset.i)); return true;
      case 'ch-cancel': this.form = null; Conn.render(); return true;
      case 'ch-try': q('[data-bind="ch-link"]').value = el.dataset.v; this.follow(el.dataset.v); return true;
      case 'ch-pick': f.platform = el.dataset.v; this.found = null; this.follow(f.link); return true;
      case 'ch-when': f.when = el.dataset.v; Conn.render(); return true;
      case 'ch-who': f.who = el.dataset.v; Conn.render(); return true;
      case 'ch-cmd': {
        const c = el.dataset.v;
        f.commands = f.commands.includes(c) ? f.commands.filter(x => x !== c) : [...f.commands, c];
        Conn.render();
        return true;
      }
      case 'ch-save': {
        if (!f.platform || !f.channel){ toast(f.channel ? 'Pick the platform it is on' : 'Paste a channel link or name', 'err'); return true; }
        const chat = {platform:f.platform, channel:f.channel};
        const list = f.target === 'via' ? cfg.via : cfg.extra;
        const item = f.target === 'via' ? chat : Object.assign(chat, {when:f.when, who:f.who, people:f.people, commands:f.commands});
        if (f.index != null) list[f.index] = item; else list.push(item);
        await busy(el, () => this.save(cfg, f.index != null ? 'Chat saved' : 'Chat added', () => { this.form = null; }));
        return true;
      }
      case 'ch-del': case 'ch-via-del': {
        if (!armConfirm(el, 'Remove?')) return true;
        const at = Number(el.dataset.i);
        (a === 'ch-del' ? cfg.extra : cfg.via).splice(at, 1);
        // An edit open on a chat below it follows that chat up.
        const moveEdit = () => { if (a === 'ch-del' && this.form && this.form.index > at) this.form.index--; };
        await busy(el, () => this.save(cfg, 'Chat removed', moveEdit));
        return true;
      }
      case 'ch-own-edit': this.editing = el.dataset.p; Conn.render(); focusField('ch-own-' + el.dataset.p); return true;
      case 'ch-own-cancel': this.editing = null; Conn.render(); return true;
      case 'ch-own-save': {
        const p = el.dataset.p, raw = (q(`[data-bind="ch-own-${p}"]`) || {}).value || '';
        const parsed = parseChatLink(raw);
        cfg[p] = parsed ? parsed[1] : raw.trim();
        await busy(el, () => this.save(cfg, raw.trim() ? 'Chat saved' : 'Chat removed', () => { this.editing = null; }));
        return true;
      }
      case 'ch-tiktok':
        cfg.tiktok_on = !cfg.tiktok_on;
        await this.save(cfg, cfg.tiktok_on ? 'TikTok chat on' : 'TikTok chat off');
        if (cfg.tiktok_on && !cfg.tiktok) focusField('ch-own-tiktok');
        return true;
      case 'ch-popout':
        window.open('/chat?view=popout', 'ic-chat', 'width=380,height=640');
        return true;
      case 'ch-obs':
        Modal.close();
        showTab('obs');
        showSubTab('obs', 'obs');
        openFolds($('chat-dock-url'));
        setTimeout(() => $('chat-dock-url').scrollIntoView({block:'center', behavior:reduced() ? 'auto' : 'smooth'}), 80);
        return true;
    }
    return false;
  },
};
