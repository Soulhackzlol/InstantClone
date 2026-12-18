// ── Stream Deck card (Integrations, side panel; any OS) ──────────────
// The app carries the plugin's install files (src/streamdeck.rs). On this
// PC, Install opens one and the deck's app installs it; from another PC,
// or off Windows, the same button downloads the file instead.
let deckCanOpen = false;
let deckFindsItself = false;
// The plugin is installed on this PC, in either deck app: the side panel says so.
let deckInstalled = false;

// Fill the card from /streamdeck/status and the loaded config `c`.
async function loadDeckStatus(c){
  let s = null;
  try { s = await (await fetch('/streamdeck/status')).json(); } catch(_){ return; }
  deckCanOpen = !!s.can_open;
  deckFindsItself = deckCanOpen && !!s.finds_itself;
  deckInstalled = Boolean(s.elgato_installed || s.streamdock_installed);
  const verb = deckCanOpen ? 'Install' : 'Download';
  renderDeckApp({sub:$('deck-elgato-sub'), btn:$('deck-elgato-btn'),
    needs:'Needs the Stream Deck app, version 6.5 or newer.'}, s.elgato_installed, s.version, verb);
  renderDeckApp({sub:$('deck-streamdock-sub'), btn:$('deck-streamdock-btn'),
    needs:'Needs the Stream Dock app, version 3.10.188 or newer.'}, s.streamdock_installed, s.version, verb);
  renderDeckLink(c);
  notifyDeckRows();
}

// One deck app's row: what it needs, or the version it has installed.
function renderDeckApp(row, have, version, verb){
  const current = have === version;
  row.sub.textContent = !have ? row.needs
    : current ? `Installed, version ${have}.`
    : `Version ${have} installed. Update to ${version}.`;
  // Installed and current on this PC: the button can only reinstall it.
  row.btn.textContent = have && !current ? 'Update' : have && deckCanOpen ? 'Reinstall' : verb;
}

// A deck on this PC finds InstantClone by itself, whatever its port or
// password (the address file, src/streamdeck.rs). A deck on another PC
// needs the dock link once, which carries the address and, with a
// password, the dock token. Hidden on stream.
async function renderDeckLink(c){
  $('deck-link-note').hidden = deckFindsItself;
  if (deckFindsItself) return;
  // Only reached over the network once the dashboard listens beyond this PC.
  $('deck-link-lan').hidden = c.web_bind_all;
  const token = c.auth_enabled ? c.dock_token : '';
  const link = $('deck-link');
  link.textContent = (await deckLinkOrigin()) + '/dock' + (token ? '?token=' + token : '');
  link.classList.add('blur-secret');
  link.classList.remove('revealed');
  $('deck-link-toggle').textContent = 'Show';
}

// Another PC reaches this one by its network address, never 127.0.0.1:
// with the dashboard open on this PC, the app says which (GET /lan-address).
async function deckLinkOrigin(){
  if (!['127.0.0.1', 'localhost', '[::1]'].includes(location.hostname)) return location.origin;
  let ip = null;
  try { ip = (await (await fetch('/lan-address')).json()).ip; } catch(_){ /* no network: a placeholder says so */ }
  return `${location.protocol}//${ip || 'this-pc-address'}${location.port ? ':' + location.port : ''}`;
}

// System, Access, at the switch that lets other devices reach the dashboard.
function openWebAccess(){
  closeDecks();
  showTab('system');
  showSubTab('system', 'access');
  const box = $('s-wbind');
  box.scrollIntoView({behavior:'smooth', block:'center'});
  box.focus({preventScroll:true});
}

async function deckInstall(app, btn){
  if (!deckCanOpen){ location.href = '/streamdeck/' + app; return; }
  btn.disabled = true;
  const r = await postAction('/streamdeck/install/' + app);
  btn.disabled = false;
  if (r.ok) toast(app === 'elgato' ? 'Stream Deck is installing the plugin' : 'Stream Dock is installing the plugin', 'ok');
  else toastFailure("Couldn't install the plugin", r);
}

// Back from the deck's app, with the card open: the installed version may
// have changed.
window.addEventListener('focus', () => {
  if (lastConfig && $('s-deck-section').offsetParent) loadDeckStatus(lastConfig);
});
