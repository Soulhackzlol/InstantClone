// - Phone deck card (Integrations > Decks) -------------------------
// Switch the phone deck on, show the code a phone scans (and the same
// link), then the phones that are in. While it is on, a pill in the top bar
// says so and leads here. Fed by GET /phone, fetched again whenever the
// `phone` counter moves (src/phone/mod.rs). The link holds a one-time code,
// so it and the QR stay blurred until Show.

const PD_REBLUR_MS = 30000;
// Relative times ("4 min ago") move on their own: redrawn this often.
const PD_TICK_MS = 30000;
const PD_PHONE_ICON = 'M8 2h8a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM11 18h2';
const pd = { status: null, url: '', pairOpen: false, reblur: 0, tick: 0 };

function phoneDeckUrl(){ return pd.url; }

async function loadPhoneDeck(){
  let s = null;
  try {
    const r = await fetch('/phone');
    if (!r.ok) return;
    s = await r.json();
  } catch(_){ return; }
  if (!dataChanged('phone', s)) return;
  pd.status = s;
  renderPhoneDeck();
}

/** "just now", "4 min ago", "2 h ago". */
function pdAgo(ms){
  const mins = Math.floor((Date.now() - ms) / 60000);
  if (mins < 1) return 'just now';
  if (mins < 60) return `${mins} min ago`;
  return `${Math.floor(mins / 60)} h ago`;
}

/** "21:40" for an ms timestamp, in this PC's time. */
function pdTime(ms){
  return new Date(ms).toLocaleTimeString([], {hour: '2-digit', minute: '2-digit'});
}

function pdLead(s){
  if (!s.on) return 'Your deck and the delay, on your phone. Turn it on when you start streaming.';
  if (s.stays_on) return 'On while a remembered phone keeps it on.';
  if (s.live) return 'Works now. Ends 10 min after your stream.';
  if (s.ends_ms) return `Works now. Turns off at ${pdTime(s.ends_ms)} unless a stream starts.`;
  return 'Works now. Ends after your stream.';
}

function renderPhoneDeck(){
  const s = pd.status;
  const card = $('pd');
  if (!card || !s) return;
  card.classList.toggle('on', s.on);
  renderPhoneDeckPill(s);
  const sw = $('pd-switch');
  sw.classList.toggle('on', s.on);
  sw.setAttribute('aria-checked', String(s.on));
  $('pd-lead').textContent = pdLead(s);
  $('pd-problem').hidden = !s.problem;
  $('pd-problem').textContent = s.problem || '';
  $('pd-body').hidden = !s.on || !s.url;
  $('pd-how').hidden = s.on;
  const phones = s.phones || [];
  const wait = $('pd-wait');
  wait.hidden = !s.on || !s.url;
  wait.classList.toggle('in', phones.length > 0);
  $('pd-wait-text').textContent = phones.length === 0 ? 'Waiting for a phone'
    : phones.length === 1 ? '1 phone in' : `${phones.length} phones in`;
  renderPhoneDeckAccess(s);
  if (!s.on){ pd.pairOpen = false; pdStopTick(); return; }
  renderPhoneDeckCode(s);
  // Once a phone is in, the code folds away until Add a phone.
  $('pd-pair').hidden = phones.length > 0 && !pd.pairOpen;
  $('pd-foot').hidden = !$('pd-pair').hidden;
  $('pd-foot-text').textContent = s.password && phones.some(p => p.remembered)
    ? 'Remembered phones stay in. Others end 10 min after your stream.'
    : 'Ends 10 min after your stream, so a short drop never signs you out.';
  $('pd-pw-line').textContent = s.password
    ? 'The phone asks for your dashboard password first.'
    : 'Anyone on this Wi-Fi with the code gets in. A dashboard password, in System, Access, asks for it too.';
  renderPhoneDeckPhones(s, phones);
  if (phones.length) pdStartTick(); else pdStopTick();
}

/** The top bar's pill: only while the deck is on, and it leads to the card. */
function renderPhoneDeckPill(s){
  const pill = $('hdr-phone');
  if (!pill) return;
  pill.hidden = !s.on;
  const phones = (s.phones || []).length;
  // On but unreachable (no network, port taken): the card says why.
  const stuck = Boolean(s.problem);
  pill.classList.toggle('warn', stuck);
  pill.classList.toggle('ok', !stuck && phones > 0);
  $('hdr-phone-v').textContent = stuck ? 'Needs a look'
    : phones === 0 ? 'Waiting' : phones === 1 ? '1 phone' : `${phones} phones`;
}

/** Integrations > Decks, from the top bar's pill. */
function openPhoneDeck(){
  showTab('integrations');
  showSubTab('integrations', 'decks');
}

/** The QR and link, drawn again only for a new code. */
function renderPhoneDeckCode(s){
  if (s.url === pd.url) return;
  pd.url = s.url;
  $('pd-qr').innerHTML = qrSvg(s.url, 'QR code for the phone deck');
  $('pd-link').textContent = s.url;
  // A new code starts hidden again.
  phoneDeckHide();
  $('pd-link').classList.remove('revealed');
  $('pd-link-toggle').textContent = 'Show';
}

function renderPhoneDeckPhones(s, phones){
  setHtml($('pd-phones'), phones.map(p => {
    const seen = p.connected ? 'Open now' : `Last seen ${pdAgo(p.seen_ms)}`;
    const pressed = p.pressed ? ` · last key ${pdAgo(p.pressed_ms)}: <span translate="no">${escAttr(p.pressed)}</span>` : '';
    const keep = s.password
      ? `<label class="pd-keep"><input type="checkbox"${p.remembered ? ' checked' : ''} onchange="phoneDeckRemember('${escAttr(p.id)}', this)">Remember this phone</label>`
      : '';
    return `<div class="pd-phone"><span class="pd-phone-ic" aria-hidden="true"><svg viewBox="0 0 24 24"><path d="${PD_PHONE_ICON}"/></svg></span>`
      + `<div class="pd-phone-t"><b><i class="${p.connected ? 'open' : ''}"></i><span translate="no">${escAttr(p.name)}</span></b><small>${seen}${pressed}</small></div>`
      + `${keep}<button class="ic-btn ic-btn-ghost" type="button" onclick="phoneDeckEnd('${escAttr(p.id)}', this)">Log out</button></div>`;
  }).join(''));
}

/** System > Access: the deck's port and the phones that get back in. */
function renderPhoneDeckAccess(s){
  const port = $('pd-port');
  if (!port) return;
  // Never overwrite a port being typed.
  if (document.activeElement !== port) port.value = s.port;
  const known = s.remembered || [];
  $('pd-known-note').textContent = !s.password
    ? 'Set a dashboard password above to remember a phone, so it gets back in without the code.'
    : 'These phones get back in without the code. Changing or turning off the dashboard password forgets them all.';
  setHtml($('pd-known'), known.length === 0
    ? `<div class="muted pd-known-none">${s.password ? 'None yet. Tick Remember this phone under a phone that is in.' : ''}</div>`
    : known.map(d => `<div class="pd-phone"><span class="pd-phone-ic" aria-hidden="true"><svg viewBox="0 0 24 24"><path d="${PD_PHONE_ICON}"/></svg></span>`
      + `<div class="pd-phone-t"><b><span translate="no">${escAttr(d.name)}</span></b><small>Remembered ${new Date(d.added_ms).toLocaleDateString()}</small></div>`
      + `<button class="ic-btn ic-btn-ghost" type="button" onclick="phoneDeckForget('${escAttr(d.id)}', this)">Forget</button></div>`).join(''));
}

async function phoneDeckSavePort(btn){
  const port = parseInt($('pd-port').value, 10) || 0;
  btn.disabled = true;
  if (await phoneDeckPost('/phone/port', {port}, 'Could not change the phone deck port')){
    toast(`Phone deck port saved: ${port}`);
  }
  btn.disabled = false;
}

async function phoneDeckForget(id, btn){
  btn.disabled = true;
  if (!await phoneDeckPost('/phone/forget', {id}, 'Could not forget that phone')) btn.disabled = false;
}

function pdStartTick(){
  if (!pd.tick) pd.tick = setInterval(() => { if (!document.hidden) renderPhoneDeck(); }, PD_TICK_MS);
}

function pdStopTick(){
  clearInterval(pd.tick);
  pd.tick = 0;
}

async function phoneDeckPost(path, body, failed){
  const r = await postAction(path, JSON.stringify(body || {}));
  if (!r.ok){ toastFailure(failed, r); return false; }
  pd.status = r.data;
  dataChanged('phone', r.data);
  renderPhoneDeck();
  return true;
}

async function phoneDeckSwitch(btn){
  const on = !(pd.status && pd.status.on);
  btn.disabled = true;
  if (on) pd.pairOpen = true;
  await phoneDeckPost('/phone/switch', {on}, on ? 'Could not turn the phone deck on' : 'Could not turn the phone deck off');
  btn.disabled = false;
}

/** Show the QR for 30 s, then blur it again: it lets a phone in. */
function phoneDeckReveal(){
  const qr = $('pd-qr');
  if (qr.classList.contains('revealed')){ phoneDeckHide(); return; }
  qr.classList.add('revealed');
  $('pd-qr-tag').hidden = false;
  $('pd-reveal').textContent = 'Hide code';
  clearTimeout(pd.reblur);
  pd.reblur = setTimeout(phoneDeckHide, PD_REBLUR_MS);
}

function phoneDeckHide(){
  clearTimeout(pd.reblur);
  $('pd-qr').classList.remove('revealed');
  $('pd-qr-tag').hidden = true;
  $('pd-reveal').textContent = 'Show code';
}

function phoneDeckAddPhone(){
  pd.pairOpen = true;
  renderPhoneDeck();
}

async function phoneDeckEnd(id, btn){
  btn.disabled = true;
  if (!await phoneDeckPost('/phone/end', {id}, 'Could not log that phone out')) btn.disabled = false;
}

async function phoneDeckRemember(id, box){
  const remember = box.checked;
  if (!await phoneDeckPost('/phone/remember', {id, remember}, 'Could not change that phone')) box.checked = !remember;
}

// - The editor on this PC -
// The phone's own page in a phone-sized frame. Loaded when opened and
// emptied when closed, so its live feed only runs while it shows.
function openDeckEditor(){
  const dialog = $('pd-editor');
  // Out of the tab's panel, whose own layer would clip a dialog over the page.
  if (dialog.parentNode !== document.body) document.body.appendChild(dialog);
  $('pd-editor-frame').src = '/phone/deck';
  dialog.hidden = false;
  document.addEventListener('keydown', deckEditorKey);
}

async function closeDeckEditor(){
  const frame = $('pd-editor-frame');
  // Edits not saved with Done yet are kept, as the phone keeps them.
  try { await frame.contentWindow.saveIfEdited?.(); } catch(_){ /* the page never loaded */ }
  $('pd-editor').hidden = true;
  frame.src = 'about:blank';
  document.removeEventListener('keydown', deckEditorKey);
}

function deckEditorKey(e){
  if (e.key === 'Escape') closeDeckEditor();
}
