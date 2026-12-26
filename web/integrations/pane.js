// ---------------------------------------------------------------- pane

function stat(i){ return (S.data.stats || {})[i.id] || null; }
function issuesOf(i){ return ((S.data && S.data.issues) || {})[i.id] || []; }
function find(id){ return S.data.integrations.find(i => i.id === id); }

// On, but nothing to talk to: it hears Twitch's events, or posts to chat,
// marks or clips, while no Twitch account is connected.
function needsTwitch(i){
  if (S.data.twitch.main.login) return false;
  return (i.handlers || []).some(h => h.trigger && h.trigger.type === 'event' && isTwitchEvent(h.trigger.event))
    || allSteps(i).some(s => ['chat', 'marker', 'clip', 'channel'].includes(s.type));
}
// Starts from chat with no chat connected, or only from what happens on
// platforms whose chat isn't.
function needsChat(i){
  const starts = (i.handlers || []).map(h => h.trigger).filter(Boolean);
  if (starts.some(t => t.type.startsWith('chat')) && !Chats.setUp().length) return true;
  const events = starts.filter(t => t.type === 'event' && CHATS_EVENT_FROM[t.event]);
  return events.length > 0 && events.every(t => chatsMissing(t.event));
}
// The same two, said in the editors with the way to fix them, or ''.
function connectFirstHtml(d){
  const line = (text, tab) => `<div class="ig-meter"><span class="ig-meter-dot off"></span><span>${text}</span>
    <button class="ic-btn ic-btn-ghost ig-small" data-act="conn" data-tab="${tab}">Connect</button></div>`;
  return needsTwitch(d) ? line('Connect your Twitch account first.', 'twitch')
    : needsChat(d) ? line('Connect a chat first.', 'chats') : '';
}

// Run a program and Write a file. With no dashboard password, only the
// streaming PC itself may set them up: anyone on the network could reach
// the dashboard from another device and run anything from chat.
const LOCAL_KINDS = ['program', 'file'];
const LOCAL_LOCK_TEXT = 'Running programs and writing files needs a dashboard password while the dashboard is open to your network (System › Access). Anyone on your network could use them otherwise.';
function localLocked(){ return !!S.data && S.data.local_steps === false; }
function runsLocally(i){ return allSteps(i).some(s => LOCAL_KINDS.includes(s.type)); }

// On, but it pushes to a phone that isn't connected.
function needsPhone(i){
  return !S.data.connections.phone.topic && allSteps(i).some(s => s.type === 'phone' && s.enabled !== false);
}

/** What keeps it from working, in a word or two. Keeping quiet isn't that. */
function needsOf(i){
  const {flag} = cardInfo(i);
  return flag && !flag.quiet ? flag.label : '';
}

// Whether a step acts on the logged-in Twitch channel. An answer to chat
// goes where it was asked.
const TWITCH_STEPS = ['chat', 'marker', 'clip', 'reward', 'channel'];
function actsOnTwitch(i){
  return (i.handlers || []).some(h => {
    const asked = ((h.trigger || {}).type || '').startsWith('chat_') && h.trigger.type !== 'chat_activity';
    return allSteps({handlers:[h]}).some(s => TWITCH_STEPS.includes(s.type) && !(asked && s.type === 'chat'));
  });
}

function cardInfo(i){
  const h = (i.handlers || []).find(x => x.enabled) || (i.handlers || [])[0];
  const step = primaryStep(h);
  const k = step ? KINDS[step.type] : null;
  const st = stat(i);
  let where = 'Your own · ' + plural(allSteps(i).length, 'step');
  if (step && step.type === 'discord') where = channelName(step.params.connection);
  else if (step && step.type === 'chat') where = 'Twitch chat';
  else if (step && k) where = k.label;
  const failing = !!(i.enabled && st && st.failing > 0);
  const issues = issuesOf(i);
  // `waits`: it can't do its job yet, so it doesn't count as running.
  let flag = null;
  if (failing) flag = {cls:'bad', label:'Failing', tip:'The last run failed. Open it to see why.'};
  else if (issues.length) flag = {cls:'warn', label:i.enabled ? 'Needs a fix' : 'Finish setup', tip:issues.join('; '), waits:true};
  else if (i.enabled && needsTwitch(i)) flag = {cls:'warn', label:'Needs Twitch', tip:S.data.twitch.available
    ? 'Connect Twitch in Connections' : 'This copy has no Twitch login app yet: System › Twitch & OBS', waits:true};
  else if (i.enabled && needsChat(i)) flag = {cls:'warn', label:'Needs a chat', tip:'Connect a chat in Connections', waits:true};
  else if (i.enabled && S.data.twitch_quiet_now && actsOnTwitch(i))
    flag = {cls:'', quiet:true, label:'Quiet on Twitch', tip:`You stream to another channel, so it leaves ${S.data.twitch.main.login}'s alone. See Connections › Twitch.`};
  else if (i.enabled && S.data.twitch_other_channel && allSteps(i).some(s => s.type === 'marker' || s.type === 'clip'))
    flag = {cls:'warn', label:'Other channel', tip:`Markers and clips go to ${S.data.twitch.main.login}'s channel, not the one you stream to. See Connections › Twitch.`};
  else if (i.enabled && needsPhone(i)) flag = {cls:'warn', label:'Needs push alerts', tip:'Connect Push alerts in Connections', waits:true};
  else if (i.enabled && refusedKey(i)) flag = {cls:'warn', label:'Key taken', tip:`Another app holds ${refusedKey(i)}. Open it to pick another key.`};
  else if (localLocked() && runsLocally(i)) flag = {cls:'warn', label:'Needs a password', tip:LOCAL_LOCK_TEXT, waits:true};
  const text = step && step.type === 'discord' && step.params.style === 'card'
    ? step.params.title || step.params.text : step && k && k.text ? step.params[k.text] : '';
  const quiet = i.enabled && quietNow(i.quiet);
  return {
    h, step, flag, failing, where,
    // What still blocks it, said under its name instead of in a tooltip.
    issue: !failing && issues.length ? capFirst(issues[0]) : '',
    dc: k ? k.c : 'var(--accent)',
    icon: PRESET_ICON[i.preset] || (k ? k.icon : 'steps'),
    last: quiet ? 'quiet until ' + i.quiet.to : st && st.last_ms ? fmtAgo(st.last_ms) : 'never ran',
    hist: histHtml(st),
    summary: text ? renderSample(text, sampleMap(h)) : (h ? triggerSentence(h.trigger) : ''),
  };
}

// Whether quiet hours (`{from:'23:00', to:'08:00'}`) cover this minute.
// Mirrors model::QuietHours::contains.
function capFirst(text){ return text ? text[0].toUpperCase() + text.slice(1) : text; }

function quietNow(q){
  if (!q || !q.from || !q.to) return false;
  const min = t => { const [h, m] = t.split(':').map(Number); return h * 60 + m; };
  const d = new Date(), now = d.getHours() * 60 + d.getMinutes(), from = min(q.from), to = min(q.to);
  return from <= to ? now >= from && now < to : now >= from || now < to;
}

// The last runs as a row of dots, oldest first: a card that fails now and
// then shows it before it is "Failing".
function histHtml(st){
  const recent = (st && st.recent) || [];
  if (!recent.length) return '';
  const bad = recent.filter(r => r === 'failed').length;
  const label = `Last ${plural(recent.length, 'run')}${bad ? `, ${bad} failed` : ', all fine'}`;
  return `<span class="ig-hist" title="${label}" aria-label="${label}">${recent.map(r => `<i class="${esc(r)}"></i>`).join('')}</span>`;
}

function visibleIntegrations(){
  const q = S.search.trim().toLowerCase();
  return S.data.integrations.filter(i =>
    (S.filter === 'all' || categoryOf(i) === S.filter)
    && (!q || i.name.toLowerCase().includes(q) || (i.folder || '').toLowerCase().includes(q)
      || JSON.stringify(i.handlers).toLowerCase().includes(q)));
}

function skeletonHtml(){
  return `<div class="ig-pane"><div class="tab-head"><div><div class="tab-title">Integrations</div>
    <div class="tab-sub">Loading…</div></div></div>
    <div class="ig-grid" aria-hidden="true">${'<div class="ig-skel"><i></i><b></b><u></u></div>'.repeat(6)}</div></div>`;
}

function render(){
  // The Overlay tab's page follows the same data. While it shows, this tab
  // is hidden and is drawn when it is opened instead.
  if (S.stage){
    Stage.render();
    if (!S.visible) return;
  }
  const root = $('ig-root');
  if (!root || !S.data) return;
  if (S.dragging){ S.redraw = true; return; }
  const d = S.data;
  const on = d.integrations.filter(i => i.enabled && !(cardInfo(i).flag || {}).waits).length;
  const failing = d.integrations.filter(i => cardInfo(i).failing);
  const empty = d.integrations.length === 0;
  const sub = empty ? 'Alerts, chat commands and automations.'
    : `<span class="ig-num" data-tick>${on}</span> of ${d.integrations.length} running`
      + (failing.length ? ` · <span class="ig-num" data-tick>${failing.length}</span> ${failing.length === 1 ? 'needs attention.' : 'need attention.'}` : '.');
  const rows = railConnections();
  morph(root, `<div class="ig-pane${S.rail ? '' : ' rail-off'}" data-flip>
      ${S.rail ? railHtml(rows, empty) : ''}
      <div class="ig-main" data-key="main" data-flip>
        ${headHtml(sub, empty, rows)}
        <div class="ig-notices" data-key="notices" data-flip>${noticesHtml(failing)}</div>
        ${empty ? emptyHtml() : `<div class="ig-items" data-key="items-${S.view}" data-flip>${itemsHtml()}</div>`}
        ${activityHtml()}
      </div>
    </div>`);
  placeRailInd(root);
  if (typeof fitPaneCard === 'function') fitPaneCard();
}

function noticesHtml(failing){
  const d = S.data;
  const out = [];
  if (d.twitch.notice){
    out.push(`<div class="lan-warn ig-notice" data-key="n-twitch"><span class="lw-ic">⚠</span>
      <span class="ig-notice-text">${esc(d.twitch.notice)}</span>
      <button class="ic-btn ic-btn-ghost ig-small" data-act="conn" data-tab="twitch">Reconnect</button></div>`);
  }
  const consent = twitchEventsIn('needs_consent');
  if (twitchMissing()){
    out.push(`<div class="lan-warn ig-notice" data-key="n-twitch-missing"><span class="lw-ic">⚠</span>
      <span class="ig-notice-text">Log in to Twitch again once to allow <b>${esc(twitchMissing())}</b>: your login is from before InstantClone asked for that.</span>
      <button class="ic-btn ic-btn-ghost ig-small" data-act="conn" data-tab="twitch">Log in again</button></div>`);
  } else if (consent.length && d.twitch.main.login){
    out.push(`<div class="lan-warn ig-notice" data-key="n-twitch-consent"><span class="lw-ic">⚠</span>
      <span class="ig-notice-text">Twitch needs your OK before InstantClone hears <b>${esc(twitchNouns(consent))}</b>: your login is from before these events.</span>
      <button class="ic-btn ic-btn-ghost ig-small" data-act="conn" data-tab="twitch">Allow</button></div>`);
  }
  failing.map(i => ({i, rec:lastFailure(i.id)}))
    .filter(n => !S.noticesClosed.has(noticeKey(n.i, n.rec)))
    .slice(0, 2)
    .forEach(({i, rec}) => {
      const step = rec && rec.steps.find(s => s.status === 'failed');
      out.push(`<div class="lan-warn ig-notice" data-key="n-${esc(i.id)}"><span class="lw-ic">⚠</span>
        <span class="ig-notice-text"><b translate="no">${esc(i.name)}</b> ${step ? 'failed: ' + esc(step.detail) : 'is failing'}. Nothing else is affected.</span>
        <button class="ic-btn ic-btn-ghost ig-small" data-act="edit" data-id="${esc(i.id)}">Fix</button>
        <button class="ig-notice-x" type="button" data-act="notice-x" data-k="${esc(noticeKey(i, rec))}"
          title="Dismiss until it fails again" aria-label="Dismiss until it fails again">✕</button></div>`);
    });
  return out.join('');
}

const lastFailure = id => (S.data.activity || []).find(r => r.integration_id === id && r.status === 'failed');

// One failure: the integration and when its last failed run was, so a
// closed notice comes back on the next failure. Without that run in the
// activity, its count of failures in a row stands in.
function noticeKey(i, rec){
  const st = stat(i);
  return `${i.id}@${rec ? rec.at_ms : 'n' + (st ? st.failing : 0)}`;
}

// Closes a failure notice. Only the failures still showing are kept, so the
// stored list never grows.
function closeNotice(key){
  S.noticesClosed.add(key);
  const live = new Set(S.data.integrations.filter(i => cardInfo(i).failing).map(i => noticeKey(i, lastFailure(i.id))));
  S.noticesClosed = new Set([...S.noticesClosed].filter(k => live.has(k)));
  store.set('ig-notices-closed', [...S.noticesClosed].join(','));
  render();
}

// ---------------------------------------------------------------- the rail

// The panel button, and "[" anywhere on the tab while nothing is typed in.
function toggleRail(){
  S.rail = !S.rail;
  store.set('ig-rail', S.rail ? 'on' : 'off');
  render();
}
document.addEventListener('keydown', e => {
  if (e.key !== '[' || e.ctrlKey || e.metaKey || e.altKey || !S.visible || !S.data) return;
  if (e.target.closest('input, textarea, select, [contenteditable="true"]')) return;
  if (document.querySelector('.ic-modal:not([hidden])')) return;
  e.preventDefault();
  toggleRail();
});

// The filters, in the rail's Show group: [id, label].
const FILTERS = [['all', 'All'], ['alerts', 'Alerts'], ['chat', 'Chat'], ['auto', 'Automation'], ['own', 'Your own']];

// Every connection, the two decks among them, as the rail lists them: in
// use first, then what isn't set up yet, one line each. The decks' cards
// live on the dashboard (phone-deck.js, stream-deck.js), which says how
// they stand through deckRows().
// A deck's row opens its card (act 'deck'); the others, their connection.
function railConnections(){
  const rows = CONNECTIONS.map(([id, icon, name]) => {
    const [cls, words] = connState(id);
    return {act:'conn', id, icon, name, cls, words};
  });
  const decks = typeof deckRows === 'function' ? deckRows() : [];
  const deckIcon = {pd:'phone', sd:'deck'};
  decks.forEach(d => rows.push({act:'deck', id:d.id, icon:deckIcon[d.id], name:d.name, cls:d.cls, words:d.words}));
  const later = c => c.cls === 'todo' ? 1 : 0;
  return rows.sort((a, b) => later(a) - later(b));
}

const railClass = cls => `ig-rail-row${cls ? ' ' + cls : ''}`;

// A group's title, which folds it. Folded, it says in a word what it holds.
function railHead(id, label, summary){
  const open = !S.railFolded.has(id);
  return `<button class="ig-rail-h" type="button" data-key="h" data-act="rail-fold" data-g="${id}" aria-expanded="${open}">
    <span class="ic-label">${label}</span>${open || !summary ? '' : `<span class="ig-rail-sum">${summary}</span>`}${svg('chev', ' class="ig-rail-chev"')}</button>`;
}

// Connections folded: one icon each, its dot saying how it stands.
function railIconsHtml(rows){
  return `<div class="ig-rail-icons" data-key="icons">${rows.map(c => `<button class="ig-rail-icon ${c.cls}" type="button" data-act="${c.act}" data-tab="${c.id}" title="${c.name}" aria-label="${c.name}">
    ${svg(c.icon)}<i class="ig-rail-dot"></i></button>`).join('')}</div>`;
}

// Connections, then (once there are integrations) the filters and the
// folders. Hidden with the button in the header, remembered in this browser;
// each group folds on its own, and the panel scrolls apart from the page.
function railHtml(rows, empty){
  const conns = S.railFolded.has('conns') ? railIconsHtml(rows) : rows.map(c => `<button class="${railClass(c.cls)}" type="button" data-key="c-${c.id}" data-act="${c.act}" data-tab="${c.id}">
    <i class="ig-rail-dot"></i><span class="ig-rail-k">${c.name}</span><span class="ig-rail-v">${esc(c.words)}</span></button>`).join('');
  const counts = filterCounts();
  const shows = FILTERS.map(([id, label]) => `<button class="${railClass((S.filter === id ? 'on' : '') + (counts[id] ? '' : ' zero'))}" type="button" data-key="f-${id}" data-act="filter" data-f="${id}" aria-pressed="${S.filter === id}">
    <span class="ig-rail-k">${label}</span><span class="ig-rail-v" data-tick>${counts[id] || 0}</span></button>`).join('');
  const folders = folderNames().map(f => `<button class="ig-rail-row" type="button" data-key="d-${esc(f)}" data-act="folder-go" data-folder="${esc(f)}">
    ${svg('folder', ' class="ig-rail-ic"')}<span class="ig-rail-k" translate="no">${esc(f)}</span>
    <span class="ig-rail-v" data-tick>${S.data.integrations.filter(i => i.folder === f).length}</span></button>`).join('');
  const add = `<button class="ig-rail-row add" type="button" data-key="add" data-act="folder-new" title="New folder, then drag integrations into it">
    ${svg('plus', ' class="ig-rail-ic"')}<span class="ig-rail-k">New folder</span></button>`;
  const shown = FILTERS.find(([id]) => id === S.filter) || FILTERS[0];
  const nFolders = folderNames().length;
  // Groups slide when one above folds; a group's own rows fade in and out
  // while its height follows (morph: data-flip, data-autoh).
  const group = (id, cls, inner) => `<div class="ig-rail-g ${cls}" data-key="g-${id}" data-flip data-autoh>${inner}</div>`;
  const ind = '<span class="ig-rail-ind" data-key="ind" data-keep-style aria-hidden="true"></span>';
  return `<aside class="ig-rail" data-key="rail" data-flip aria-label="Connections, filters and folders">
    ${group('conns', 'ig-conns', railHead('conns', 'Connections', '') + conns)}
    ${empty ? '' : group('shows', 'ig-shows', railHead('shows', 'Show', shown[1]) + (S.railFolded.has('shows') ? '' : ind + shows))
      + group('folders', 'ig-rail-folders', railHead('folders', 'Folders', `<span data-tick>${nFolders}</span>`) + (S.railFolded.has('folders') ? '' : folders + add))}
  </aside>`;
}

// The active filter's highlight glides to it instead of jumping. Placed
// once without the glide, so it never flies in from the top; --go turns
// the glide on in its style, which redraws keep (data-keep-style).
function placeRailInd(root){
  const ind = root.querySelector('.ig-rail-ind');
  const on = root.querySelector('.ig-shows .ig-rail-row.on');
  if (!ind) return;
  if (!on){ ind.style.opacity = '0'; return; }
  ind.style.transform = `translateY(${on.offsetTop}px)`;
  ind.style.height = on.offsetHeight + 'px';
  ind.style.opacity = '1';
  if (!ind.style.getPropertyValue('--go')) requestAnimationFrame(() => ind.style.setProperty('--go', '1'));
}

// One line: the rail's button, the title and its count, search, views and
// the actions. With the rail hidden, a filter in use shows here instead, so
// a short list always says why, and a connection that needs a look marks
// the button.
function headHtml(sub, empty, rows){
  const tip = S.rail ? 'Hide the side panel ([)' : 'Show the side panel ([)';
  const warn = !S.rail && rows.some(c => c.cls === 'warn');
  const filter = FILTERS.find(([id]) => id === S.filter);
  const chip = !S.rail && S.filter !== 'all' && filter
    ? `<button class="ic-pill ig-filter-chip" data-act="filter" data-f="all" title="Show all">${filter[1]}${svg('x')}</button>` : '';
  return `<div class="tab-head ig-head" data-key="head">
      <button class="ic-btn-tiny ig-rail-btn${warn ? ' warn' : ''}" data-act="rail" aria-expanded="${S.rail}" aria-label="${tip}" title="${tip}">${svg('sidebar')}</button>
      <div class="ig-head-t"><div class="tab-title">Integrations</div><div class="tab-sub ig-sub">${sub}</div></div>
      ${chip}${empty ? '' : searchHtml() + viewsHtml()}
      <div class="ig-head-actions">
        ${empty ? '' : '<button class="ic-btn ic-btn-ghost" data-act="share">Share</button>'}
        <button class="ic-btn ic-btn-ghost" data-act="values">Your values</button>
        <button class="ic-btn dest-add-btn" data-act="catalog">${svg('plus')}<span>Add</span></button>
      </div>
    </div>`;
}
// Whether an integration talks to OBS: a scene trigger or an OBS step,
// switched on. Mirrors Engine::update_obs_want.
function usesObs(i){
  return (i.handlers || []).some(h => h.enabled && (h.trigger.type === 'scene' || isObsEvent(h.trigger) || hasStepOn(h, 'obs')));
}
// A trigger on something OBS reports itself (recording, a replay, mute).
function isObsEvent(t){
  return t.type === 'event' && (eventOf(t.event) || {}).group === 'OBS';
}
function hasStepOn(h, type){
  let found = false;
  walk(h.steps, s => { found = found || (s.type === type && s.enabled !== false); });
  return found;
}

function filterCounts(){
  const counts = {all:S.data.integrations.length};
  S.data.integrations.forEach(i => { const c = categoryOf(i); counts[c] = (counts[c] || 0) + 1; });
  return counts;
}

function searchHtml(){
  return `<input class="ic-input ig-search" id="ig-search" type="search" placeholder="Search" aria-label="Search integrations" value="${esc(S.search)}" autocomplete="off">`;
}

function viewsHtml(){
  const view = (id, icon, label) => `<button class="sub-tab${S.view === id ? ' on' : ''}" data-act="view" data-v="${id}" aria-label="${label}" aria-pressed="${S.view === id}">
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${icon}"/></svg></button>`;
  return `<div class="sub-tabs ig-seg ig-views">
      ${view('grid', 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z', 'Grid')}${view('list', 'M4 6h16M4 12h16M4 18h16', 'List')}${SEG_IND}
    </div>`;
}

// What an empty list says: the search that found nothing, or the kind
// shown, with where to get some.
const NONE_YET = {alerts:'No alerts yet.', chat:'No chat integrations yet.', auto:'No automations yet.', own:'Nothing of your own yet.'};
function noneHtml(){
  if (S.search) return `<div class="ig-none" data-key="none">Nothing matches "${esc(S.search)}".</div>`;
  const say = NONE_YET[S.filter];
  if (!say) return '<div class="ig-none" data-key="none">Nothing here yet.</div>';
  const go = S.filter === 'own' ? '<button class="ic-btn ic-btn-ghost ig-small" data-act="build">Build your own</button>'
    : `<button class="ic-btn ic-btn-ghost ig-small" data-act="catalog" data-cat="${S.filter}">Find some in the catalog</button>`;
  return `<div class="ig-none" data-key="none"><span>${say}</span>${go}<button class="ig-none-all" data-act="filter" data-f="all">Show all</button></div>`;
}

function itemsHtml(){
  const items = visibleIntegrations();
  const none = items.length ? '' : noneHtml();
  const draw = S.view === 'grid' ? gridHtml : listHtml;
  const folders = folderNames();
  // Shown while a card is dragged: drop it here for a folder of its own.
  const fresh = `<div class="ig-drop-new" data-drop-folder="" data-drop-new data-key="drop-new">${svg('folder')}Drop here for a new folder</div>`;
  if (!folders.length || !items.length) return fresh + draw(items, none, true, '');
  // In folders, A to Z, then the rest. A search shows every match, and
  // only folders with one.
  const groups = folders.map(f => [f, items.filter(i => i.folder === f)]).concat([['', items.filter(i => !i.folder)]])
    .filter(([f, list]) => list.length || (f && !S.search && S.pending.includes(f)));
  const last = groups[groups.length - 1][0];
  return fresh + groups.map(([f, list], n) => {
    const folded = !S.search && S.folded.has(f);
    const body = !list.length ? `<div class="ig-folder-empty" data-drop-folder="${esc(f)}" data-key="ge:${esc(f)}">Drag integrations here</div>`
      : draw(list, '', n === groups.length - 1, f);
    return folderHeadHtml(f, list, folded) + (folded ? '' : body);
  }).join('') + (!S.search && (S.folded.has(last) || !groups[groups.length - 1][1].length) ? draw([], '', true, last) : '');
}

