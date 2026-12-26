// - OBS service registration --------------------─
// Patches OBS's services.json so InstantClone shows up in the Service
// dropdown like Twitch/YouTube. A PC can hold an installed OBS and portable
// ones, each with its own list, so every OBS is a row the streamer ticks.
// OBS reads its list when it starts and writes it back from memory when it
// quits, so the server refuses a change to an OBS that is open, and that row
// says to close it. The wizard and the OBS tab show the same list, with the
// same ticks. Refreshed when the tab opens and whenever an OBS changes
// (opened, closed, registered elsewhere): see Live.
let obsInstalls = null;
const obsPicked = new Map();   // install id -> ticked, kept across refreshes
const OBS_INSTALL_PILL = {
  missing: ['bad', 'Open it once'],
  current: ['ok', 'Registered'],
  stale: ['warn', 'Out of date'],
  dropped: ['warn', 'Dropped by OBS'],
  other: ['warn', 'Other InstantClone'],
  none: ['', 'Not registered'],
};
async function loadObsInstalls(){
  try { obsInstalls = await (await fetch('/obs/installs')).json(); }
  catch(_){ obsInstalls = null; }
  return obsInstalls;
}
const obsInstallList = () => (obsInstalls && obsInstalls.installs) || [];
// One that is registered already, or gone, has nothing to pick.
const obsCanPick = i => i.state !== 'missing' && i.state !== 'current';
const obsTicked = () => obsInstallList().filter(i => obsPicked.get(i.id) && obsCanPick(i));
function obsInstallPill(i){
  if (i.running && i.state !== 'current' && i.state !== 'dropped') return ['warn', 'Close it first'];
  if (i.state === 'other' && i.other_port) return ['warn', 'Other InstantClone :' + i.other_port];
  return OBS_INSTALL_PILL[i.state] || ['', i.state];
}
// One frame per host, built once; rows are then kept by id so a refresh
// updates them in place and only a new OBS animates in.
function obsInstallsFrame(host){
  host.innerHTML = `<ul class="obs-inst-list"></ul>
    <div class="obs-none" hidden>
      <span class="obs-none-mark" aria-hidden="true">${APP_MARK.obs}<i></i><i></i></span>
      <div class="obs-none-t">We can't find OBS on this PC</div>
      <div class="obs-none-s">Already have it? Open it once and it shows up here by itself.</div>
      <a class="ic-btn ic-btn-primary" href="https://obsproject.com/download" target="_blank" rel="noopener">Download OBS</a>
    </div>
    <div class="obs-inst-foot">
      <button type="button" class="obs-add-toggle" hidden>Using a portable OBS?</button>
      <div class="obs-inst-btns">
        <button type="button" class="ic-btn ic-btn-ghost obs-unreg obs-inst-unreg" hidden>Unregister</button>
        <button type="button" class="ic-btn ic-btn-primary obs-inst-reg">Register with OBS</button>
      </div>
    </div>`;
  host.querySelector('.obs-add-toggle').onclick = e => obsPickPortable(e.currentTarget);
  host.querySelector('.obs-inst-reg').onclick = e => obsChangeTicked(true, e.currentTarget);
  host.querySelector('.obs-inst-unreg').onclick = e => obsChangeTicked(false, e.currentTarget);
}
function obsInstallRow(inst){
  const row = document.createElement('li');
  row.className = 'obs-inst';
  row.dataset.id = inst.id;
  row.innerHTML = `<label class="obs-inst-pick">
      <input type="checkbox" class="obs-inst-cb">
      <span class="obs-inst-box" aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.5l3 3 6-7"/></svg></span>
      <span class="obs-inst-mark">${APP_MARK.obs}</span>
      <span class="obs-inst-text"><span class="obs-inst-name"></span><span class="obs-inst-path mono"></span></span>
    </label>
    <span class="ic-pill obs-reg-pill"><span class="dot"></span><span class="obs-inst-pill-l"></span></span>
    <button type="button" class="obs-inst-off" hidden>Unregister</button>
    <span class="obs-inst-acts">
      <button type="button" class="obs-inst-act" data-act="change" aria-label="Change where this OBS is">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10.5 2.5l3 3L6 13H3v-3z"/></svg>
      </button>
      <button type="button" class="obs-inst-act danger" data-act="remove" aria-label="Remove this OBS">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5"/></svg>
      </button>
    </span>`;
  row.querySelector('.obs-inst-off').onclick = e => obsChange(false, [inst.id], e.currentTarget);
  row.querySelector('.obs-inst-cb').onchange = e => {
    obsPicked.set(inst.id, e.target.checked);
    renderObsInstalls();
  };
  row.querySelector('[data-act="change"]').onclick = e => obsPickPortable(e.currentTarget, inst.id);
  row.querySelector('[data-act="remove"]').onclick = e => obsForgetPortable(e.currentTarget, inst.id);
  return row;
}
// A row that leaves folds shut before it goes, so the list closes the gap.
function obsInstallRowOut(row){
  if (row.classList.contains('leaving')) return;
  row.style.height = row.offsetHeight + 'px';
  void row.offsetHeight;
  row.classList.add('leaving');
  row.style.height = '0px';
  const gone = () => row.remove();
  row.addEventListener('transitionend', e => { if (e.propertyName === 'height') gone(); });
  setTimeout(gone, 450);
}
function renderObsInstallsInto(host){
  if (!host) return;
  if (!host.querySelector('.obs-inst-list')) obsInstallsFrame(host);
  const list = host.querySelector('.obs-inst-list');
  const installs = obsInstallList();
  const ids = new Set(installs.map(i => i.id));
  [...list.children].forEach(row => { if (!ids.has(row.dataset.id)) obsInstallRowOut(row); });
  installs.forEach((inst, idx) => {
    let row = [...list.children].find(r => r.dataset.id === inst.id && !r.classList.contains('leaving'));
    if (!row){
      row = obsInstallRow(inst);
      row.style.animationDelay = (idx * 45) + 'ms';
      list.appendChild(row);
    }
    // One that is registered needs nothing picked: it says so, and can be undone.
    const done = inst.state === 'current';
    const ticked = !!obsPicked.get(inst.id) && obsCanPick(inst);
    const cb = row.querySelector('.obs-inst-cb');
    cb.checked = ticked;
    cb.disabled = !obsCanPick(inst);
    row.classList.toggle('picked', ticked);
    row.classList.toggle('done', done);
    row.querySelector('.obs-inst-off').hidden = !done;
    const name = inst.portable ? 'OBS Studio (portable)' : 'OBS Studio';
    const [tone, label] = obsInstallPill(inst);
    const nameEl = row.querySelector('.obs-inst-name'), pathEl = row.querySelector('.obs-inst-path');
    if (nameEl.textContent !== tr(name, nameEl)) nameEl.textContent = name;
    setText(pathEl, shortPath(inst.path, 2));
    setClassName(row.querySelector('.obs-reg-pill'), 'ic-pill obs-reg-pill' + (tone ? ' ' + tone : ''));
    setText(row.querySelector('.obs-inst-pill-l'), label);
    // Only a portable OBS was added by hand; the installed one is found on its own.
    const acts = row.querySelector('.obs-inst-acts');
    acts.hidden = !inst.portable;
    acts.querySelectorAll('button').forEach(b => {
      b.disabled = inst.running;
      b.title = inst.running ? 'Close this OBS first'
        : b.dataset.act === 'change' ? 'Moved it? Pick its obs64.exe again' : 'Remove from the list';
    });
  });
  // Nothing to register: say what to do about it instead of offering a button.
  const noObs = !!obsInstalls && !installs.length;
  host.querySelector('.obs-none').hidden = !noObs || streamArrives();
  host.querySelector('.obs-inst-foot').classList.toggle('none', noObs);
  host.querySelector('.obs-add-toggle').hidden = !(obsInstalls && obsInstalls.portable_pick);
  const ticked = obsTicked();
  const reg = host.querySelector('.obs-inst-reg'), unreg = host.querySelector('.obs-inst-unreg');
  reg.disabled = !ticked.length;
  reg.hidden = !installs.some(obsCanPick);
  setText(reg, ticked.length > 1 ? `Register in ${ticked.length} OBS` : 'Register with OBS');
  unreg.hidden = !ticked.some(i => i.state !== 'none');
  if (host.closest('#wizard')){
    $('wiz-obs-service').classList.toggle('no-obs', noObs);
    syncWizObs();
  }
}
// A stream is arriving, so whatever sends it is set up: OBS on another PC,
// or an app this page doesn't look for.
const streamArrives = () => !!(lastState && lastState.ingest_alive);
// Set up already: the card is one line saying so, and Manage opens the rest.
let obsManageOpen = false;
function obsRegManage(){
  obsManageOpen = !obsManageOpen;
  renderObsRegSummary();
  if (obsManageOpen) revealOpened($('obs-reg-more'));
}
function paintObsRegDone(card, done){
  // Folds only for the button: a view that changes by itself just draws.
  const was = card.dataset.view, more = $('obs-reg-more'), hide = done && !obsManageOpen;
  card.dataset.view = done ? 'done' : 'setup';
  if (was === card.dataset.view) animateHidden(more, hide); else if (!more._anim) more.hidden = hide;
  $('obs-facts').hidden = !done || !streamArrives();
  setText($('obs-done-title'), !streamArrives() ? 'OBS is ready' : encoderApp() === 'OBS' ? 'OBS is connected' : 'Your stream is connected');
  $('obs-reg-manage').setAttribute('aria-expanded', String(obsManageOpen));
}
// The details' facts, from what OBS is sending: they follow every state
// update while they show. Nothing arriving yet reads as a dash.
const KEYFRAMES_GOOD_MS = 2500;
function renderObsFacts(s){
  const box = $('obs-facts');
  if (!s || !box || box.hidden || !box.getClientRects().length) return;
  const on = !!s.ingest_alive, stats = s.stats || {}, eb = on && s.multitrack_video;
  const known = v => (on && v && v !== '?' && v !== 'unknown' ? v : '');
  const video = [known(s.video_res).replace('x', ' × '), known(s.video_codec)].filter(Boolean).join(' · ');
  const every = on ? s.keyframe_interval_ms : 0;
  const fact = (id, value, note, tone = '') => {
    setText($(id), value || '-');
    setText($(id + '-n'), note);
    setClassName($(id + '-n'), tone);
  };
  fact('obs-f-video', video, on ? (s.vertical_present ? 'With a vertical 9:16 picture too.' : 'Sent on as it is, never re-encoded.') : 'Shows once you start streaming.');
  fact('obs-f-rate', on && stats.bitrate_kbps ? stats.bitrate_kbps.toLocaleString() + ' kbps' : '', 'Keep it under 80% of your upload.');
  fact('obs-f-key', every ? 'Every ' + (every / 1000).toFixed(1) + ' s' : '', !every ? 'Set 2 s in OBS, so cuts land fast.'
    : every <= KEYFRAMES_GOOD_MS ? 'Good: cuts land fast.' : 'Set 2 s in OBS, so cuts land faster.', !every ? '' : every <= KEYFRAMES_GOOD_MS ? 'good' : 'warn');
  fact('obs-f-audio', known(s.audio_codec), on && s.multitrack_audio ? 'Two tracks: one for the VOD.' : 'One track.');
  fact('obs-f-eb', !on ? '' : eb ? 'On' : 'Off', eb ? 'Twitch gets several qualities.' : 'Optional, only for Twitch.');
  setText($('obs-f-srv'), s.obs_url || '-');
}
// The OBS tab card's own pill and line sum the rows up.
function renderObsRegSummary(){
  const card = $('obs-reg-card');
  if (!card) return;
  const installs = obsInstallList();
  const any = s => installs.some(i => i.state === s);
  // Registering also points OBS at InstantClone, key included (when OBS
  // was closed): then the steps to pick it in OBS are done already.
  const ready = installs.some(i => i.state === 'current' && i.selected);
  const arrives = streamArrives();
  const view = !obsInstalls ? ['bad', 'Unknown', 'Could not ask InstantClone about OBS. Is it still running?']
    : !installs.length && arrives ? ['ok', 'Connected', 'Your stream reaches InstantClone. Nothing to set up here.']
    : !installs.length ? ['bad', 'OBS not found', '']
    : any('stale') ? ['warn', 'Out of date', obsInstalls.update_pending
        ? 'An entry points at old ports. It updates by itself when that OBS closes.'
        : "An entry points at old ports, so that OBS can't reach InstantClone. Tick it and register again."]
    : any('dropped') ? [arrives ? 'ok' : 'warn', arrives ? 'Connected' : 'Dropped by OBS', obsInstalls.update_pending
        ? 'You can stream as usual. OBS updated its Service list without InstantClone; it goes back by itself when you close OBS.'
        : 'You can stream as usual. OBS updated its Service list without InstantClone: with OBS closed, register again to put it back.']
    : ready && arrives ? ['ok', 'Ready', 'Your stream reaches InstantClone. Nothing to set up here.']
    : ready ? ['ok', 'Ready', 'OBS streams to InstantClone, key included. Open OBS and press Start Streaming.']
    : arrives && !any('other') ? ['ok', 'Connected', 'Your stream reaches InstantClone, so OBS works as it is.']
    : any('current') ? ['ok', 'Registered', 'OBS lists InstantClone as a service. To stream through it:']
    : ['', 'Not registered', 'Tick the OBS you stream with and register: InstantClone joins its Service list.'];
  card.dataset.state = any('current') && !any('stale') ? 'current' : 'none';
  setClassName($('obs-reg-pill'), 'ic-pill obs-reg-pill' + (view[0] ? ' ' + view[0] : ''));
  setText($('obs-reg-pill-l'), view[1]);
  setText($('obs-reg-status'), view[2]);
  $('obs-reg-steps').hidden = !any('current') || ready;
  paintObsRegDone(card, !any('stale') && (ready || (arrives && !any('other'))));
  renderObsFacts(lastState);
  renderStreamElements(ready || arrives);
  $('wiz-obs-ready').hidden = !ready;
  $('wiz-obs-after').hidden = ready || !any('current');
}
// StreamElements lives inside OBS, so it is ready when OBS is.
function renderStreamElements(ready){
  setText($('se-title'), ready ? 'StreamElements is ready' : 'StreamElements works through OBS');
  setText($('se-status'), ready ? 'SE.Live is a plugin inside OBS, and your OBS already streams through InstantClone.'
    : 'SE.Live is a plugin inside OBS. Set up the OBS you use it in, and what you use from StreamElements comes along.');
  $('se-setup').hidden = ready;
}
function renderObsInstalls(){
  // A new OBS starts ticked when it needs a click; one registered already doesn't.
  obsInstallList().forEach(i => {
    if (!obsPicked.has(i.id)) obsPicked.set(i.id, ['none', 'stale', 'dropped'].includes(i.state));
  });
  renderObsInstallsInto($('obs-installs'));
  renderObsInstallsInto($('wiz-obs-installs'));
  renderObsRegSummary();
}
async function refreshObsRegisterStatus(){
  await loadObsInstalls();
  renderObsInstalls();
}
function obsChangeTicked(register, btn){
  return obsChange(register, obsTicked().filter(i => register || i.state !== 'none').map(i => i.id), btn);
}
async function obsChange(register, ids, btn){
  if (!ids.length) return;
  btn.disabled = true;
  const r = await postAction(register ? '/obs/register' : '/obs/unregister', new URLSearchParams({ids: ids.join('\n')}));
  btn.disabled = false;
  if (r.ok){
    toast((r.data && r.data.message) || 'Done', 'ok');
    // Done with those: a fresh tick is needed to change them again.
    ids.forEach(id => obsPicked.set(id, false));
  } else {
    toastFailure(register ? 'Could not register with OBS' : 'Could not unregister from OBS', r);
  }
  const msg = $('obs-reg-msg');
  if (msg) msg.textContent = r.ok ? '' : r.error;
  await refreshObsRegisterStatus();
}
// Windows' own Open dialog, opened by InstantClone on this PC: the browser
// can't hand over a real path. The link waits while the dialog is open.
// `replace`: the row whose OBS moved, so the pick takes its place.
async function obsPickPortable(btn, replace){
  const label = btn.textContent;
  btn.disabled = true;
  btn.classList.add('waiting');
  if (!replace) btn.textContent = 'Pick its obs64.exe in the window that opened…';
  const r = await postAction('/obs/portable/pick', new URLSearchParams({replace: replace || ''}));
  btn.disabled = false;
  btn.classList.remove('waiting');
  if (!replace) btn.textContent = label;
  if (r.ok && r.data && r.data.cancelled) return;
  if (!r.ok){ toastFailure('Could not add that OBS', r); return; }
  toast(r.data.message, 'ok');
  await refreshObsRegisterStatus();
}
async function obsForgetPortable(btn, id){
  btn.disabled = true;
  const r = await postAction('/obs/portable/forget', new URLSearchParams({id}));
  if (!r.ok){ btn.disabled = false; toastFailure('Could not remove that OBS', r); return; }
  obsPicked.delete(id);
  toast(r.data.message, 'ok');
  await refreshObsRegisterStatus();
}

