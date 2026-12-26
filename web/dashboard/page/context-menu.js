// - Right-click menus -----------------------------------------------------
// What can be done with the thing under the mouse, as it stands right now.
// Shortcuts only: every item here also has a visible button or link, and
// runs the same code as it, so questions and Undo stay as they are.
// Each context says where it applies (`at`), what was clicked (`subject`,
// plain data: cards and rows are redrawn while a menu is open) and what it
// offers for that (`items`, null for none).
const CTX_ICONS = {
  play:'M7 5l11 7-11 7z', cut:'M6 6l12 12M18 6L6 18', clock:'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7.5V12l3 2',
  bolt:'M13 2L3 14h9l-1 8 10-12h-9z', off:'M12 3v9M6.6 6.6a8 8 0 1 0 10.8 0', edit:'M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z',
  save:'M12 5v14M5 12h14', list:'M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01', bin:'M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13',
  gear:'M4 8h10M18 8h2M4 16h2M10 16h10M16 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM8 18a2 2 0 1 0 0-4 2 2 0 0 0 0 4z',
  panel:'M4 5h16v14H4zM4 11h16', retry:'M21 12a9 9 0 1 1-2.6-6.4M21 4v5h-5', copy:'M9 9h11v11H9zM5 15H4V4h11v1',
  chat:'M21 11.5a8.4 8.4 0 0 1-12 7.6L3 21l1.9-6A8.4 8.4 0 1 1 21 11.5z', filter:'M4 5h16l-6 8v6l-4-2v-4z', link:'M14 4h6v6M20 4l-9 9M18 14v6H4V6h6',
};
const CTX_SEP = {sep: true};
const ctxProfile = name => (profiles || []).find(p => p.name === name);

const CONTEXTS = [
  {at: '.cp-profile-chip[data-name]', subject: el => el.dataset.name, title: ctxProfileTitle, items: ctxProfileItems},
  {at: '#profile-list .profile-row[data-name]', subject: el => el.dataset.name, title: ctxProfileTitle, items: ctxProfileItems},
  {at: '#hero', subject: () => 'delay', items: ctxDelayItems},
  {at: '#dest-grid .dcard', subject: el => Object.keys(destCardCache).find(id => destCardCache[id].el === el),
    title: id => (destCardCache[id] ? destCardCache[id].last.name : ''), items: ctxDestItems},
  {at: '#ovg-list .ovg-tile[data-gid]', subject: el => el.dataset.gid, items: slug => Studio.menuFor(slug)},
  {at: '.log-row', subject: el => ({line: el._line, source: el.dataset.source}), items: ctxLogItems},
];

function ctxProfileTitle(name){
  const p = ctxProfile(name);
  return p ? `${profileShownName(p.name)} · ${fmtDelay(p.delay_ms)}` : '';
}
function ctxProfileItems(name){
  const p = ctxProfile(name);
  if (!p) return null;
  const ds = lastState ? PHASE_TO_STATE[lastState.phase] : 'off';
  const cap = currentBufferCapMs();
  const tooLong = cap > 0 && p.delay_ms > cap;
  const isCurrent = ds !== 'off' && lastState.armed_delay_ms === p.delay_ms;
  // Arming needs a stream coming in; one still arming can't change.
  const canArm = lastState && lastState.ingest_alive && ds !== 'arming' && !isCurrent && !tooLong;
  return [
    canArm && {label: ds === 'active' ? 'Adjust' : ds === 'armed' ? 'Re-arm' : 'Arm', icon: 'bolt',
      run(){ setDelayInput(Math.round(p.delay_ms / 1000)); arm(p.delay_ms); }},
    tooLong && {label: 'Make the buffer bigger', icon: 'gear', run: () => jumpToBufferSetting(requiredMBForMs(p.delay_ms))},
    {label: 'Change', icon: 'edit', run(){ openDelayProfiles(); startProfileEdit(p); }},
    p.delay_ms !== (lastConfig && lastConfig.auto_arm_delay_ms) && {label: 'Use as the Default delay', icon: 'clock', run: () => setDefaultDelay(p.delay_ms)},
    CTX_SEP,
    {label: 'Delete', icon: 'bin', danger: true, run: () => delProfile(p.name)},
  ];
}

// What hotkeys, MIDI, the tray and the phone arm (System > General).
async function setDefaultDelay(ms){
  const r = await postAction('/config', new URLSearchParams({auto_arm_delay_ms: ms}));
  if (!r.ok) return toastFailure('Could not change the Default delay', r);
  toast(`Default delay: ${fmtDelay(ms)}. Your hotkeys use it now.`, 'ok');
}
// The delay control: what its buttons do in this state, then its settings.
function ctxDelayItems(){
  if (!lastState || pendingPhase) return null;
  const ds = PHASE_TO_STATE[lastState.phase] || 'off';
  const live = !!lastState.ingest_alive;
  const typed = delayInputSeconds() * 1000 || (lastConfig && lastConfig.auto_arm_delay_ms) || 0;
  const armed = lastState.armed_delay_ms || 0;
  const cap = currentBufferCapMs();
  const canSave = ds !== 'off' && armed > 0 && !(profiles || []).some(p => p.delay_ms === armed);
  return [
    ds === 'off' && live && typed > 0 && !(cap > 0 && typed > cap)
      && {label: `Arm ${fmtDelay(typed)}`, icon: 'bolt', run(){ setDelayInput(Math.round(typed / 1000)); arm(typed); }},
    ds === 'arming' && {label: 'Cancel', icon: 'cut', run: disarm},
    ds === 'armed' && live && !lastState.hold && {label: 'Activate', icon: 'play', key: hkBindings.activate || hkBindings.toggle, run: activate},
    ds === 'armed' && {label: 'Disarm', icon: 'off', key: hkBindings.arm, run: disarm},
    ds === 'active' && !lastState.hold && {label: 'Cut to live', icon: 'cut', key: hkBindings.cut || hkBindings.toggle, run: stop},
    ds === 'active' && !lastState.hold && {label: lastState.safe_cut_pending ? 'Cancel cut after' : 'Cut after this airs', icon: 'clock',
      key: hkBindings.cut_after, run: cutAfter},
    canSave && {label: 'Save this delay', icon: 'save', run: () => saveArmedDelay(armed)},
    CTX_SEP,
    {label: 'Delay profiles', icon: 'list', run: openDelayProfiles},
    {label: 'Delay settings', icon: 'gear', run(){ openDelaySettings(); $('s-auto-arm-secs').scrollIntoView({behavior: motionOK() ? 'smooth' : 'auto', block: 'center'}); }},
    {label: heroCompact() ? 'Show the full delay panel' : 'Make this panel smaller', icon: 'panel', run: () => setHeroCompact(!heroCompact(), true)},
  ];
}

// A destination: what is wrong with it first, then its card's own buttons.
function ctxDestItems(id){
  const card = destCardCache[id];
  if (!card) return null;
  const d = card.last, failure = card.el.classList.contains('failing') ? d.failure : null;
  const channel = d.chat && {kick: 'https://kick.com/', youtube: 'https://www.youtube.com/@'}[d.platform];
  return [
    failure && failure.retry_in_ms != null && {label: 'Retry now', icon: 'retry', run: () => retryDest(card)},
    failure && {label: 'Copy what went wrong', icon: 'copy', run: () => ctxCopy(`${d.name}: ${failure.advice} ${failure.detail || ''}`.trim())},
    failure && CTX_SEP,
    !card.player.hidden && {label: 'Watch output', icon: 'play', run: () => card.player.click()},
    channel && {label: 'Open the channel', icon: 'link', run: () => window.open(channel + encodeURIComponent(d.chat), '_blank', 'noopener')},
    {label: 'Edit', icon: 'edit', run: () => card.edit.click()},
    !card.chat.hidden && {label: 'Chat settings', icon: 'chat', run: () => card.chat.click()},
    {label: d.enabled ? 'Disable this destination' : 'Enable this destination', icon: 'off', run: () => card.toggle.click()},
    CTX_SEP,
    {label: 'Remove', icon: 'bin', danger: true, run: () => card.del.click()},
  ];
}

function ctxLogItems(row){
  const onlySource = source => { const s = $('logs-source'); s.value = source; s.dispatchEvent(new Event('change')); };
  return [
    {label: 'Copy this line', icon: 'copy', run: () => ctxCopy(row.line)},
    !$('logs-copy-problems').hidden && {label: 'Copy problems', icon: 'copy', run: () => copyLogProblems($('logs-copy-problems'))},
    {label: 'Copy diagnostics', icon: 'list', run: () => copyDiagnostics(document.querySelector('[data-pane="logs"] .tab-head button'))},
    CTX_SEP,
    logView.source ? {label: 'Show all sources', icon: 'filter', run: () => onlySource('')}
      : {label: `Only show ${row.source}`, icon: 'filter', run: () => onlySource(row.source)},
    CTX_SEP,
    {label: 'Clear', icon: 'bin', danger: true, run: clearLogs},
  ];
}
async function ctxCopy(text){
  if (await writeClipboard(text)) toast('Copied', 'ok');
  else toast("Couldn't copy here. Select the line and press Ctrl+C.", 'err');
}

// - The menu itself --------------------------------------------------------
let ctxOpen = null;   // {el, back} while one is showing

// Only what applies: no empty lines at the ends or two in a row.
function ctxTidy(items){
  const offered = (items || []).filter(Boolean);
  return offered.filter((item, i) => !item.sep || (i > 0 && i < offered.length - 1 && !offered[i - 1].sep));
}
function openContextMenu(x, y, context, subject){
  closeContextMenu();
  const items = ctxTidy(context.items(subject));
  if (!items.length) return false;
  const el = document.createElement('div');
  el.className = 'ig-menu ctx-menu';
  el.setAttribute('role', 'menu');
  const title = context.title && context.title(subject);
  if (title){
    const head = document.createElement('div');
    head.className = 'ctx-title';
    head.translate = false;
    head.textContent = title;
    el.append(head);
    el.setAttribute('aria-label', title);
  }
  items.forEach((item, i) => el.append(item.sep ? ctxSeparator() : ctxButton(item, i, () => ctxRun(context, subject, item.label))));
  document.body.append(el);
  placeContextMenu(el, x, y);
  ctxOpen = {el, back: document.activeElement};
  el.querySelector('[role="menuitem"]').focus({preventScroll: true});
  el.addEventListener('keydown', onContextMenuKey);
  el.addEventListener('contextmenu', e => e.preventDefault());
  ctxListen(true);
  return true;
}
function ctxSeparator(){
  const line = document.createElement('div');
  line.className = 'ig-menu-sep';
  line.setAttribute('role', 'separator');
  return line;
}
function ctxButton(item, i, run){
  const b = document.createElement('button');
  b.type = 'button';
  b.setAttribute('role', 'menuitem');
  b.tabIndex = -1;
  b.style.setProperty('--i', i);
  if (item.danger) b.className = 'danger';
  b.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${CTX_ICONS[item.icon]}"/></svg><span></span>`;
  b.lastElementChild.textContent = item.label;
  if (item.key){
    const key = document.createElement('kbd');
    key.translate = false;
    key.textContent = item.key;
    b.append(key);
  }
  b.onclick = run;
  return b;
}
// The stream may have moved on since the menu opened: only what is still
// offered runs.
function ctxRun(context, subject, label){
  closeContextMenu();
  const item = ctxTidy(context.items(subject)).find(i => i.label === label);
  if (item) item.run();
  else toast('That just changed. Right-click again to see what you can do now.', 'info', 4000);
}
// Opens from the pointer, on the side of it with room.
function placeContextMenu(el, x, y){
  const w = el.offsetWidth, h = el.offsetHeight, left = x + w > innerWidth - 8, up = y + h > innerHeight - 8;
  el.style.left = Math.max(8, left ? x - w : x) + 'px';
  el.style.top = Math.max(8, up ? Math.min(y, innerHeight - 8) - h : y) + 'px';
  el.style.transformOrigin = `${left ? 'right' : 'left'} ${up ? 'bottom' : 'top'}`;
}
function closeContextMenu(){
  if (!ctxOpen) return;
  const {el, back} = ctxOpen;
  const hadFocus = el.contains(document.activeElement);
  ctxOpen = null;
  ctxListen(false);
  el.classList.add('closing');
  setTimeout(() => el.remove(), motionOK() ? 120 : 0);
  if (hadFocus && back && back.isConnected) back.focus({preventScroll: true});
}
// Not on scroll: a busy log scrolls by itself.
function ctxListen(on){
  const listen = on ? 'addEventListener' : 'removeEventListener';
  document[listen]('pointerdown', onContextMenuOutside, true);
  document[listen]('focusin', onContextMenuOutside);
  document[listen]('wheel', onContextMenuOutside, {capture: true, passive: true});
  window[listen]('resize', closeContextMenu);
  window[listen]('blur', closeContextMenu);
}
function onContextMenuOutside(e){
  if (ctxOpen && !ctxOpen.el.contains(e.target)) closeContextMenu();
}
function onContextMenuKey(e){
  const items = [...e.currentTarget.querySelectorAll('[role="menuitem"]')], at = items.indexOf(document.activeElement);
  const to = {ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1}[e.key];
  if (to !== undefined) items[(to + items.length) % items.length].focus();
  else if (e.key === 'Escape' || e.key === 'Tab') closeContextMenu();
  else return;
  e.preventDefault();
  e.stopPropagation();
}

// The browser's own menu stays where it is the useful one: typing, links,
// selected text, open dialogs, and anywhere with Shift held.
const CTX_BROWSER = ['input', 'textarea', 'select', 'a[href]', '[contenteditable="true"]', '.ic-modal', '.ig-modal'].join();
document.addEventListener('contextmenu', e => {
  if (e.defaultPrevented || e.shiftKey && e.button === 2 || e.target.closest(CTX_BROWSER)) return;
  const picked = getSelection();
  if (!picked.isCollapsed && picked.containsNode(e.target, true)) return;
  const more = e.target.closest('.ig-card, .ig-row')?.querySelector('[data-act="menu"]');
  if (more){
    e.preventDefault();
    window.Integrations.menuAt(more, e.clientX, e.clientY);
    return;
  }
  const context = CONTEXTS.find(c => e.target.closest(c.at));
  if (context && openContextMenu(e.clientX, e.clientY, context, context.subject(e.target.closest(context.at)))) e.preventDefault();
});
