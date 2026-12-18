// Full screens before the deck: getting in (scan, password, turned away)
// and picking a first deck.

function showScreen(html) {
  const screen = $('screen');
  screen.innerHTML = html;
  screen.hidden = false;
  $('app').hidden = true;
  closeSheet();
  return screen;
}

function hideScreen() {
  $('screen').hidden = true;
  $('app').hidden = false;
}

function gateHead(mark, title, text, warn) {
  return `<div class="gate-h"><span class="gate-mark${warn ? ' warn' : ''}" aria-hidden="true">${mark}</span>`
    + `<h1>${esc(title)}</h1><p>${esc(text)}</p></div>`;
}

/** The code typed from the PC, for phones whose camera shows the deck's
 * local address as text instead of opening it. */
const SHORT_CODE = /^[0-9]{6}$/;

/** No pass yet and no code: scan the code on the PC, or type its 6 digits. */
function gateScan(error) {
  const screen = showScreen(`<div class="gate">${gateHead(svg('scan'), 'Scan the code on your PC', 'In InstantClone, switch on Phone deck, then scan its code with this phone\'s camera.')}`
    + '<form id="gate-form" novalidate>'
    + '<label for="gate-code">Or type the 6-digit code shown beside it</label>'
    + '<input class="ic-input gate-code" id="gate-code" inputmode="numeric" autocomplete="one-time-code" placeholder="000000" translate="no">'
    + `<span class="err" id="gate-err" role="alert">${esc(error || '')}</span>`
    + '<button type="submit" class="ic-btn ic-btn-primary">Open the deck</button></form>'
    + '<p class="fine">This phone and your PC need to be on the same Wi-Fi.</p></div>');
  const form = screen.querySelector('#gate-form');
  const input = screen.querySelector('#gate-code');
  // Digits only, so a pasted "123 456" still works.
  input.addEventListener('input', () => { input.value = input.value.replace(/\D/g, '').slice(0, 6); });
  form.addEventListener('submit', async e => {
    e.preventDefault();
    if (!SHORT_CODE.test(input.value)) {
      screen.querySelector('#gate-err').textContent = 'Type the 6 digits shown on your PC.';
      return;
    }
    form.querySelector('button').disabled = true;
    await joinWith(input.value, '', false);
  });
}

/** Turned away, or the deck ended: say why, with a way back in. */
function gateMessage(title, text) {
  const screen = showScreen(`<div class="gate">${gateHead(svg('lock'), title, text, true)}`
    + '<button type="button" class="ic-btn ic-btn-ghost" id="gate-retry">Try again</button></div>');
  screen.querySelector('#gate-retry').addEventListener('click', () => openDeck());
}

/** The dashboard has a password: ask for it once, on this phone. */
function gatePassword(code, error) {
  const screen = showScreen(`<div class="gate">${gateHead(svg('lock'), 'Your dashboard password', 'The same one you use for InstantClone on your PC.')}`
    + '<form id="gate-form" novalidate>'
    + '<input class="ic-input" id="gate-pw" type="password" autocomplete="current-password" aria-label="Password" placeholder="Password" required>'
    + '<label class="check"><input type="checkbox" id="gate-keep"> Remember this phone, so it gets in without the code</label>'
    + `<span class="err" id="gate-err" role="alert">${esc(error || '')}</span>`
    + '<button type="submit" class="ic-btn ic-btn-primary">Open the deck</button></form>'
    + '<p class="fine">A remembered phone stays in until you forget it on your PC.</p></div>');
  const form = screen.querySelector('#gate-form');
  form.addEventListener('submit', async e => {
    e.preventDefault();
    const password = screen.querySelector('#gate-pw').value;
    if (!password) {
      screen.querySelector('#gate-err').textContent = 'Type your dashboard password.';
      return;
    }
    form.querySelector('button').disabled = true;
    await joinWith(code, password, screen.querySelector('#gate-keep').checked);
  });
  setTimeout(() => screen.querySelector('#gate-pw').focus(), 100);
}

/** Trade the scanned code (and the password) for a pass, then open the deck. */
async function joinWith(code, password, remember) {
  const r = await call('POST', '/join', { code, password, remember });
  if (r.ok) return openDeck();
  // Asked for the password, or it was wrong: the form, with why.
  if (r.data.need === 'password') return gatePassword(code, password ? r.error : '');
  // A typed code that didn't work: type it again, with why.
  if (SHORT_CODE.test(code)) return gateScan(r.error);
  gateMessage("Couldn't get in", r.error);
}

// ---- Picking a first deck ----

// What each template is for, beside its preview.
const TEMPLATE_TEXT = {
  chat: 'A big clip key, highlight and mic, your scenes, and the delay at your thumb.',
  fps: 'A big clip key, replay and a deaths counter, then mic and scenes.',
  irl: 'The delay big up top, clip and highlight, mic and camera.',
};
const MINI_SIZE = 88;
const MINI_PAD = 7;
const MINI_GAP = 3;

/** The Live tab this PC would get (cells from the server), shrunk to fit. */
function miniDeck(cells) {
  const rows = Math.max(COLS, ...cells.map(([, y, , h]) => y + h));
  const step = (MINI_SIZE - 2 * MINI_PAD + MINI_GAP) / rows;
  const left = (MINI_SIZE - COLS * step + MINI_GAP) / 2;
  const used = Math.max(1, ...cells.map(([, y, , h]) => y + h));
  const top = (MINI_SIZE - used * step + MINI_GAP) / 2;
  const tiles = cells.map(([x, y, w, h, c]) => `<i style="--mc:${colorOf(c)};left:${(left + x * step).toFixed(1)}px;top:${(top + y * step).toFixed(1)}px;width:${(w * step - MINI_GAP).toFixed(1)}px;height:${(h * step - MINI_GAP).toFixed(1)}px"></i>`);
  return `<span class="mini" aria-hidden="true">${tiles.join('')}</span>`;
}

function templateCard(t, on) {
  const fits = t.fits ? `<span class="fit">${svg('check')}Fits your scenes</span>` : '';
  return `<button type="button" class="tpl${on ? ' on' : ''}" data-id="${esc(t.id)}" aria-pressed="${on}">${miniDeck(t.cells || [])}`
    + `<span class="tpl-t"><b>${esc(t.name)}</b><span>${esc(TEMPLATE_TEXT[t.id] || '')}</span>${fits}</span><span class="radio" aria-hidden="true"></span></button>`;
}

// OBS may still be connecting when the picker opens: look again for its
// scenes this many times, this far apart, then leave it.
const SCENE_LOOKS = 8;
const SCENE_LOOK_MS = 2000;

/** No deck yet: start from a template made for this PC's scenes, or empty. */
function showTemplates(keep) {
  const info = S.info || {};
  const templates = info.templates || [];
  let picked = keep || (templates.find(t => t.fits) || templates[0] || {}).id || '';
  const scenes = (info.scenes || []).slice(0, 8).map(s => `<span class="scene" translate="no">${svg('layers')}${esc(s)}</span>`).join('');
  const found = scenes
    ? `<div class="scenes">${scenes}</div>`
    : '<p>OBS listed no scenes yet. Scene keys can be added later.</p>';
  const screen = showScreen(`<div class="intro"><h1>Pick a start</h1><p>Every key, color and size can change after.</p>${found}</div>`
    + `<div class="tpls">${templates.map(t => templateCard(t, t.id === picked)).join('')}</div>`
    + '<p class="what"><b>Clip it</b> and the other ready keys make their integrations in InstantClone, in a folder called Phone deck keys.</p>'
    + '<div class="cta"><button type="button" class="ic-btn ic-btn-primary" id="tpl-use">Use this deck</button>'
    + '<button type="button" class="ic-btn ic-btn-ghost" id="tpl-empty">Start empty</button></div>');
  screen.querySelector('.tpls').addEventListener('click', e => {
    const b = e.target.closest('.tpl');
    if (!b) return;
    picked = b.dataset.id;
    buzz(5);
    screen.querySelectorAll('.tpl').forEach(x => {
      x.classList.toggle('on', x === b);
      x.setAttribute('aria-pressed', String(x === b));
    });
  });
  const use = async (template, button) => {
    button.disabled = true;
    const r = await call('POST', '/template', { template });
    button.disabled = false;
    if (!r.ok) return toast(r.error, true);
    S.deck = r.data.deck;
    S.rev = r.data.rev;
    S.tab = 0;
    showDeck();
  };
  screen.querySelector('#tpl-use').addEventListener('click', e => use(picked, e.currentTarget));
  screen.querySelector('#tpl-empty').addEventListener('click', e => use('empty', e.currentTarget));
  if (!(info.scenes || []).length) lookForScenes(screen.querySelector('#tpl-use'), () => picked, SCENE_LOOKS);
}

/** Draw the picker again once OBS lists its scenes, keeping the pick. */
function lookForScenes(button, pickedNow, looksLeft) {
  if (looksLeft <= 0) return;
  setTimeout(async () => {
    // Only while this picker is still the one on screen.
    if (!button.isConnected || button.disabled) return;
    await refreshInfo();
    if (!button.isConnected) return;
    if ((S.info.scenes || []).length) showTemplates(pickedNow());
    else lookForScenes(button, pickedNow, looksLeft - 1);
  }, SCENE_LOOK_MS);
}
