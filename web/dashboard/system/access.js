// - LAN exposure warning -----------------------─
// The two toggles carry different risks, so say the one that applies:
// the web UI is an unauthenticated control surface, while the ingest port
// lets anyone on the network publish into the buffer. Both default off,
// and this stays hidden until one is actually ticked.
// --- Optional dashboard auth (Security section) --------------------------
let _authEnabled = false;
function applyAuthState(enabled, dockToken){
  _authEnabled = !!enabled;
  if ($('sec-off')) $('sec-off').hidden = _authEnabled;
  if ($('sec-on')) $('sec-on').hidden = !_authEnabled;
  const st = $('pw-status');
  if (st){
    st.textContent = _authEnabled ? 'On' : 'Off';
    st.className = 'sys-version-pill ' + (_authEnabled ? 'ok' : 'off');
  }
  const stn = $('pw-status-note');
  if (stn) stn.textContent = _authEnabled ? 'Sign-in required' : 'Local-only use needs none';
  const url = $('sec-dock-url');
  if (url){
    url.textContent = dockToken ? (location.origin + '/dock?token=' + dockToken) : '';
    url.classList.remove('revealed'); // always start hidden
  }
  if ($('sec-dock-toggle')) $('sec-dock-toggle').textContent = 'Show';
  showDockUrl(dockToken);
  renderLanWarning();
}
// The OBS tab hands out the dock link too. With a password on, a link
// without the token lands the dock on the login page, so it carries the
// token and is masked like the Security copy.
function showDockUrl(dockToken){
  const el = $('dock-url');
  if (!el) return;
  el.textContent = location.origin + '/dock' + (dockToken ? '?token=' + dockToken : '');
  el.classList.toggle('blur-secret', !!dockToken);
  el.classList.remove('revealed');
  el.title = dockToken ? 'Hidden to prevent leaks on stream. Use Show to reveal.' : '';
  const toggle = $('dock-url-toggle');
  if (toggle){ toggle.hidden = !dockToken; toggle.textContent = 'Show'; }
  showChatUrls(dockToken);
}

// Reveal/hide a blurred secret without ever changing what Copy grabs.
function toggleSecret(id, btn){
  const el = $(id);
  if (!el) return;
  const showing = el.classList.toggle('revealed');
  if (btn) btn.textContent = showing ? 'Hide' : 'Show';
}

async function enableAuth(btn, inputId){
  const inp = $(inputId);
  const pw = inp ? inp.value : '';
  if (!pw || pw.length < 8){ toast('Use at least 8 characters', 'err'); return; }
  const label = btn && btn.textContent;
  if (btn){ btn.disabled = true; btn.textContent = 'Saving…'; }
  const r = await postAction('/auth/set-password', new URLSearchParams({password: pw}));
  if (r.ok){ if (inp) inp.value=''; toast('Password set', 'ok'); await loadConfig(); }
  else toastFailure('Could not set the password', r);
  if (btn){ btn.disabled = false; btn.textContent = label || 'Enable password'; }
}

async function disableAuth(btn){
  if (!(await askFirst({title: 'Turn off the password?', text: 'The dashboard becomes open to anyone who can reach it.', yes: 'Turn off'}))) return;
  if (btn){ btn.disabled = true; }
  const r = await postAction('/auth/disable');
  if (r.ok){ toast('Password disabled', 'ok'); await loadConfig(); }
  else toastFailure('Could not turn the password off', r);
  if (btn){ btn.disabled = false; }
}

async function regenDock(btn){
  if (!(await askFirst({title: 'Make a new dock address?', text: 'The one you have stops working: paste the new one into OBS.', yes: 'Make a new one'}))) return;
  if (btn){ btn.disabled = true; }
  const r = await postAction('/auth/regen-dock');
  if (r.ok){
    const token = r.data && r.data.dock_token;
    if ($('sec-dock-url') && token){
      $('sec-dock-url').textContent = location.origin + '/dock?token=' + token;
      $('sec-dock-url').classList.remove('revealed');
      if ($('sec-dock-toggle')) $('sec-dock-toggle').textContent = 'Show';
      showDockUrl(token);
    }
    toast('New dock URL generated', 'ok');
  } else toastFailure('Could not make a new dock URL', r);
  if (btn){ btn.disabled = false; }
}

async function logoutNow(){
  try { await fetch('/logout', {method:'POST'}); } catch(_){}
  location.href = '/login';
}

function renderLanWarning(){
  const web = $('s-wbind').checked;
  const ingest = $('s-ibind').checked;
  const hasKey = !!($('s-ingest-key') && $('s-ingest-key').value.trim());
  const parts = [];
  if (web && !_authEnabled) parts.push('The web UI has no password, so anyone on your network can change the delay, cut and edit destinations. Integrations can’t be set up to run programs or write files until you set a Dashboard password.');
  if (ingest && !hasKey) parts.push('InstantClone accepts any stream key, so anyone on your network can stream into it. Set a stream key for InstantClone to lock it.');
  const on = parts.length > 0;
  $('lan-warn').hidden = !on;
  // A text node for each: the translator reads them one by one.
  if (on) $('lan-warn-text').replaceChildren(...parts.flatMap(part => [part, ' ']), 'Only enable on a network you trust.');
}

// "main" is an example; a key of your own is hidden until shown, and a new
// one is hidden again.
function showObsKey(key){
  const el = $('obs-key'), toggle = $('obs-key-toggle');
  if (el.textContent === (key || 'main') && toggle.hidden === !key) return;
  el.textContent = key || 'main';
  el.classList.toggle('blur-secret', !!key);
  el.classList.remove('revealed');
  el.title = key ? 'Hidden to prevent leaks on stream. Use Show to reveal.' : '';
  toggle.hidden = !key;
  toggle.textContent = 'Show';
}
// Reflect the current ingest key across the OBS tab: the copyable Stream key,
// the helper note, the input, and the LAN warning (a set key removes the
// "anyone can publish" line).
function applyIngestKey(key){
  showObsKey(key || '');
  const inp = $('s-ingest-key');
  if (inp && document.activeElement !== inp) inp.value = key || '';
  const note = $('obs-key-note');
  if (note) note.innerHTML = key
    ? 'InstantClone is locked. OBS must use <b>this exact key</b> to stream in.'
    : 'Any string works. The real platform key lives in <b>Destinations</b>.';
  const st = $('ingest-status');
  if (st){
    st.textContent = key ? 'Locked' : 'Unlocked';
    st.className = 'sys-version-pill ' + (key ? 'ok' : 'off');
  }
  const stn = $('ingest-status-note');
  if (stn) stn.textContent = key ? 'Only an OBS with your key can stream in' : 'Any stream key is accepted';
  renderLanWarning();
}

// A new random stream key: 16 bytes as 32 hex characters.
function newIngestKey(){
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
}
function genIngestKey(){
  const inp = $('s-ingest-key');
  if (inp){
    inp.value = newIngestKey();
    // Reveal the freshly generated key so it can be read and copied; it
    // re-blurs on its own once focus leaves the field.
    inp.classList.add('revealed');
    const t = $('ingest-key-toggle'); if (t) t.textContent = 'Hide';
  }
}

async function saveIngestKey(btn){
  const inp = $('s-ingest-key');
  const key = inp ? inp.value.trim() : '';
  const msg = $('ingest-key-msg');
  if (btn){ btn.disabled = true; btn.textContent = 'Saving…'; }
  const r = await postAction('/config', new URLSearchParams({ingest_key: key}));
  if (r.ok){
    // The reload that follows a save brings no news: it must not write over
    // a key typed or generated since.
    dataChanged('ingest-key', key);
    applyIngestKey(key);
    if (msg) msg.textContent = key
      ? 'Locked. Set this as your OBS stream key.'
      : 'Stream key cleared. Any key is accepted again.';
    toast(key ? 'Stream key saved' : 'Stream key cleared', 'ok');
  } else {
    if (msg) msg.textContent = r.error;
    toastFailure('Could not save the stream key', r);
  }
  if (btn){ btn.disabled = false; btn.textContent = 'Save key'; }
}

let _savingSettings = false;
// Overlays folder lives on the Overlay tab now, so it saves itself rather
// than riding the System tab's Save button. POSTs just overlays_dir and
// refreshes the gallery from the new location.
async function saveOverlaysDir(btn){
  const dir = $('s-ovdir').value.trim();
  const label = btn && btn.textContent;
  if (btn){ btn.disabled = true; btn.textContent = 'Saving…'; }
  const r = await postAction('/config', new URLSearchParams({overlays_dir:dir}));
  if (r.ok){ toast('Overlays folder saved', 'ok'); await loadConfig(); if (typeof loadOverlays === 'function') loadOverlays(); }
  else toastFailure("Couldn't save the overlays folder", r);
  if (btn){ btn.disabled = false; btn.textContent = label || 'Save'; }
}

// Saves what changed here, and only that: a page left open since before
// another window changed something must not put the old value back. True when
// it saved.
async function saveSettings(){
  if (_savingSettings) return true; // guard against a double-click double-POST
  const btn = document.querySelector('#sys-foot .ic-btn-primary');
  const body = settingsBody(), was = new URLSearchParams(settingsSnapshot || '');
  const changed = new URLSearchParams([...body].filter(([key, value]) => was.get(key) !== value));
  const oldWebPort = lastConfig ? +lastConfig.web_port : 0;
  _savingSettings = true;
  if (btn){ btn.disabled = true; btn.textContent = 'Saving…'; }
  try {
    const j = await(await fetch('/config',{method:'POST',body:changed})).json();
    if (j.ok){
      flashFieldErrors(null);
      $('s-msg').textContent = '';
      toast('Settings saved','ok');
      // The dashboard moves to a new Web UI port at once and this address
      // stops answering: follow it there. Behind a proxy (another port in
      // the address bar) the proxy is the user's to repoint.
      const newWebPort = +$('s-wport').value;
      if (oldWebPort && newWebPort !== oldWebPort && +location.port === oldWebPort){
        settingsMarkClean();
        waitForRestart({port: newWebPort, text: 'The dashboard moved to port ' + newWebPort + '. Taking you there.'});
        return true;
      }
      if (languageOf(body.get('ui_language')) !== document.documentElement.lang){
        settingsMarkClean();
        reloadForLanguage();
        return true;
      }
      // The restart banner follows the server's restart_pending (applyState).
      loadConfig({resetSystem: true});
      return true;
    } else { flashFieldErrors(j.error); toastFailure("Couldn't save settings", {answered:true, error:j.error}); showSettingsError(j.error); }
  } catch(_){
    toastFailure("Couldn't save settings", {answered:false, error:NOT_REACHED});
    showSettingsError(NOT_REACHED);
  } finally {
    _savingSettings = false;
    if (btn){ btn.disabled = false; btn.textContent = 'Save settings'; }
    updateSaveBar();
  }
  return false;
}
