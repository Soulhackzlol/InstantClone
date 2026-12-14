// ── Stream Deck card (Integrations > Decks, any OS) ────────────────────
// The app carries the plugin's install files (src/streamdeck.rs). On this
// PC, Install opens one and the deck's app installs it; from another PC,
// or off Windows, the same button downloads the file instead.
let deckCanOpen = false;
let deckFindsItself = false;

// Fill the card from /streamdeck/status and the loaded config `c`.
async function loadDeckStatus(c){
  let s = null;
  try { s = await (await fetch('/streamdeck/status')).json(); } catch(_){ return; }
  deckCanOpen = !!s.can_open;
  deckFindsItself = deckCanOpen && !!s.finds_itself;
  const have = s.elgato_installed;
  const current = have === s.version;
  $('deck-elgato-sub').textContent = !have ? 'Needs the Stream Deck app, version 6.5 or newer.'
    : current ? `Installed, version ${have}.`
    : `Version ${have} installed. Update to ${s.version}.`;
  const verb = deckCanOpen ? 'Install' : 'Download';
  $('deck-elgato-btn').textContent = have && !current ? 'Update' : verb;
  $('deck-streamdock-btn').textContent = verb;
  renderDeckLink(c);
}

// A deck on this PC finds InstantClone by itself, whatever its port or
// password (the address file, src/streamdeck.rs). A deck on another PC
// needs the dock link once, which carries the address and, with a
// password, the dock token. Hidden on stream.
function renderDeckLink(c){
  $('deck-link-note').hidden = deckFindsItself;
  if (deckFindsItself) return;
  const token = c.auth_enabled ? c.dock_token : '';
  const link = $('deck-link');
  link.textContent = location.origin + '/dock' + (token ? '?token=' + token : '');
  link.classList.add('blur-secret');
  link.classList.remove('revealed');
  $('deck-link-toggle').textContent = 'Show';
}

async function deckInstall(app, btn){
  if (!deckCanOpen){ location.href = '/streamdeck/' + app; return; }
  btn.disabled = true;
  const r = await postAction('/streamdeck/install/' + app);
  btn.disabled = false;
  if (r.ok) toast(app === 'elgato' ? 'Stream Deck is installing the plugin' : 'Stream Dock is installing the plugin', 'ok');
  else toastFailure("Couldn't install the plugin", r);
}

// Back from the deck's app: the installed version may have changed.
window.addEventListener('focus', () => {
  if (lastConfig && $('s-deck-section').offsetParent) loadDeckStatus(lastConfig);
});
