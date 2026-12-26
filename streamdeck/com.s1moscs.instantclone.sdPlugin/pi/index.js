// Settings panel for every InstantClone key. The Stream Deck / Stream Dock
// app calls connectElgatoStreamDeckSocket() once the page loads.
'use strict';

const ACTION = {
  delay: 'com.s1moscs.instantclone.delay',
  cut: 'com.s1moscs.instantclone.cut',
  integration: 'com.s1moscs.instantclone.integration',
};
const PRESETS = [0, 15, 30, 45, 60, 120];
const DEFAULT_SECONDS = 30;

const TEXT = {
  en: {
    delay: 'Delay', seconds: 'seconds', live: 'Live',
    delayHint: 'Give each key its own delay to use them as presets. Live makes a back-to-live key. When a delay is ready, a tap switches it on. Holding disarms it on decks that report a hold (not the Ajazz AKP153); Cut now disarms on any deck.',
    confirmLabel: 'Press twice to go back to live',
    confirmHint: 'Off, one press cuts or disarms. On, it needs a second press within 2 seconds, so a stray press mid-match never shows you live.',
    open: 'Open dashboard', advanced: 'Other PC and animations',
    dockHint: 'Only for InstantClone on another PC: paste the link from its Integrations tab, Decks, Stream Deck card. On this PC the keys find it by themselves, whatever its port or password.',
    show: 'Show', hide: 'Hide',
    motion: 'Animations', motionAuto: 'Auto', motionSmooth: 'Smooth', motionLight: 'Light',
    motionHint: 'Auto is smooth on Elgato decks and light on Ajazz and other Stream Dock decks, which miss presses when keys redraw fast.',
    look: 'Theme', resetColors: 'Reset colours',
    studio: 'Studio', broadcast: 'Broadcast', arcade: 'Arcade', glass: 'Glass', paper: 'Paper',
    colorLive: 'Live', colorFilling: 'Building', colorCut: 'Cut', colorAccent: 'Ready',
    lookHint: 'Every key uses this theme. Each theme keeps its own colours. Animations, under Other PC and animations, set how often keys redraw, so every theme also works on Ajazz.',
    version: 'Plugin version',
    online: 'Connected', connecting: 'Connecting…', closed: "InstantClone isn't running",
    auth: 'Needs the link from InstantClone, Integrations tab, Decks',
    integration: 'Integration', reload: 'Reload', pick: 'Pick an integration',
    toggleLabel: 'Works as a switch', isOff: 'off', gone: 'not in InstantClone anymore',
    integrationHint: "Runs the integration, like its button trigger. Only integrations that start with A button show here. Its Deck key steps light this key, flash it or put a word on it. As a switch, the key stays lit until the next press, and the integration gets {deck_on}: yes or no.",
    noneYet: 'None yet. In InstantClone, make an integration that starts with A button, then press Reload.',
    cantList: "Couldn't get your integrations: ",
  },
  es: {
    delay: 'Delay', seconds: 'segundos', live: 'Directo',
    delayHint: 'Pon un delay distinto en cada tecla para usarlas como atajos. Directo crea una tecla para volver a directo. Con el delay listo, un toque lo activa. Mantener lo desarma en los decks que detectan mantener (no el Ajazz AKP153); Cortar ya desarma en cualquiera.',
    confirmLabel: 'Pulsar dos veces para volver a directo',
    confirmHint: 'Apagado, una pulsación corta o desarma. Encendido, pide una segunda en 2 segundos, así una sin querer nunca te muestra en directo.',
    open: 'Abrir panel', advanced: 'Otro PC y animaciones',
    dockHint: 'Solo si InstantClone está en otro PC: pega el enlace de su pestaña Integraciones, Decks, tarjeta Stream Deck. En este PC las teclas lo encuentran solas, con cualquier puerto o contraseña.',
    show: 'Mostrar', hide: 'Ocultar',
    motion: 'Animaciones', motionAuto: 'Auto', motionSmooth: 'Fluidas', motionLight: 'Ligeras',
    motionHint: 'Auto las pone fluidas en Elgato y ligeras en Ajazz y otros Stream Dock, que pierden pulsaciones si las teclas se redibujan rápido.',
    look: 'Tema', resetColors: 'Restablecer colores',
    studio: 'Estudio', broadcast: 'Emisión', arcade: 'Arcade', glass: 'Cristal', paper: 'Papel',
    colorLive: 'Directo', colorFilling: 'Cargando', colorCut: 'Corte', colorAccent: 'Listo',
    lookHint: 'Todas las teclas usan este tema. Cada tema guarda sus colores. Las animaciones, en Otro PC y animaciones, deciden cada cuánto se redibujan, así cada tema va bien en Ajazz.',
    version: 'Versión del plugin',
    online: 'Conectado', connecting: 'Conectando…', closed: 'InstantClone no está abierto',
    auth: 'Falta el enlace de InstantClone, pestaña Integraciones, Decks',
    integration: 'Integración', reload: 'Recargar', pick: 'Elige una integración',
    toggleLabel: 'Funciona como interruptor', isOff: 'apagada', gone: 'ya no está en InstantClone',
    integrationHint: 'Ejecuta la integración, como su disparador de botón. Solo salen las que empiezan con Un botón. Sus pasos Tecla del deck encienden esta tecla, la hacen parpadear o le ponen una palabra. Como interruptor, la tecla sigue encendida hasta la siguiente pulsación, y la integración recibe {deck_on}: yes o no.',
    noneYet: 'Ninguna aún. En InstantClone, crea una integración que empiece con Un botón y pulsa Recargar.',
    cantList: 'No se pudieron cargar tus integraciones: ',
  },
};

let socket = null;
let contextId = '';
let actionId = '';
let settings = {};
// Shared by every key (dock link, animations). Saved whole, so each
// change keeps the others.
let globals = {};
let text = TEXT.en;
const MOTION_CHOICES = ['auto', 'smooth', 'light'];
const THEMES = ['studio', 'broadcast', 'arcade', 'glass', 'paper'];
const COLOR_ROLES = ['live', 'filling', 'cut', 'accent'];
// Each theme's default colours, sent by the plugin (themes.js) with its status.
let themeDefaults = null;
const COLOR_NAMES = { live: 'colorLive', filling: 'colorFilling', cut: 'colorCut', accent: 'colorAccent' };
const $ = (id) => document.getElementById(id);

function send(event, payload) {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify({ event, context: contextId, action: actionId, payload }));
  }
}

function saveSettings(changes) {
  settings = { ...settings, ...changes };
  send('setSettings', settings);
  showSettings();
}

function saveGlobals(changes) {
  globals = { ...globals, ...changes };
  send('setGlobalSettings', globals);
  showGlobals();
}

function showGlobals() {
  $('dock-link').value = globals.dockLink || '';
  const motion = globals.motion || 'auto';
  for (const chip of document.querySelectorAll('#motion-chips .chip')) {
    chip.classList.toggle('on', chip.dataset.motion === motion);
  }
  const theme = currentTheme();
  for (const chip of document.querySelectorAll('#theme-chips .chip')) {
    chip.classList.toggle('on', chip.dataset.theme === theme);
  }
  // Until the plugin has sent the defaults there is nothing true to show.
  $('colors').hidden = !themeDefaults;
  if (!themeDefaults) return;
  const picks = themePicks(theme);
  for (const input of document.querySelectorAll('#colors input')) {
    input.value = picks[input.dataset.role] || themeDefaults[theme][input.dataset.role];
  }
}

function currentTheme() {
  return THEMES.includes(globals.theme) ? globals.theme : THEMES[0];
}

/** The streamer's colour picks for one theme (hex by role). */
function themePicks(theme) {
  return (globals.colors && globals.colors[theme]) || {};
}

/** Store one theme's picks, keeping every other theme's. */
function saveThemePicks(theme, picks) {
  saveGlobals({ colors: { ...(globals.colors || {}), [theme]: picks } });
}

function buildLook() {
  for (const theme of THEMES) {
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.className = 'chip';
    chip.dataset.theme = theme;
    chip.textContent = text[theme];
    chip.addEventListener('click', () => saveGlobals({ theme }));
    $('theme-chips').appendChild(chip);
  }
  for (const role of COLOR_ROLES) {
    const label = document.createElement('label');
    label.className = 'color';
    const input = document.createElement('input');
    input.type = 'color';
    input.dataset.role = role;
    // 'change' fires once the colour is picked: dragging would redraw every key per step.
    input.addEventListener('change', () => {
      const theme = currentTheme();
      saveThemePicks(theme, { ...themePicks(theme), [role]: input.value });
    });
    label.append(input, text[COLOR_NAMES[role]]);
    $('colors').appendChild(label);
  }
  $('reset-colors').addEventListener('click', () => saveThemePicks(currentTheme(), {}));
}

function buildMotionChips() {
  const names = { auto: text.motionAuto, smooth: text.motionSmooth, light: text.motionLight };
  for (const motion of MOTION_CHOICES) {
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.className = 'chip';
    chip.dataset.motion = motion;
    chip.textContent = names[motion];
    chip.addEventListener('click', () => saveGlobals({ motion }));
    $('motion-chips').appendChild(chip);
  }
}

function currentSeconds() {
  const seconds = Number(settings.seconds);
  return Number.isFinite(seconds) ? seconds : DEFAULT_SECONDS;
}

// The Integration key's choices by id, as InstantClone names them.
let integrationNames = {};

/**
 * The Integration key's choices, from the plugin: [{ id, name, enabled }],
 * or null before they have loaded.
 */
function showIntegrations(loaded, error) {
  const list = loaded || [];
  integrationNames = Object.fromEntries(list.map((each) => [each.id, each.name]));
  const select = $('integration');
  const note = $('integration-note');
  select.textContent = '';
  const add = (value, label) => {
    const option = document.createElement('option');
    option.value = value;
    option.textContent = label;
    select.appendChild(option);
  };
  add('', text.pick);
  for (const each of list) add(each.id, each.enabled ? each.name : `${each.name} (${text.isOff})`);
  // A picked one that is gone stays shown, so the key's setting is never lost silently.
  // Only a list that loaded can say it is gone.
  if (settings.id && !list.some((each) => each.id === settings.id)) {
    const name = settings.name || settings.id;
    add(settings.id, loaded && !error ? `${name} (${text.gone})` : name);
  }
  select.value = settings.id || '';
  note.hidden = !error && (!loaded || list.length > 0);
  note.textContent = error ? text.cantList + error : text.noneYet;
  // A renamed integration: the key shows its new name.
  const picked = list.find((each) => each.id === settings.id);
  if (picked && picked.name !== settings.name) saveSettings({ name: picked.name });
}

function askIntegrations() {
  send('sendToPlugin', { listIntegrations: true });
}

function showSettings() {
  const seconds = currentSeconds();
  $('seconds').value = String(seconds);
  for (const chip of document.querySelectorAll('#chips .chip')) {
    chip.classList.toggle('on', Number(chip.dataset.seconds) === seconds);
  }
  $('confirm').checked = settings.confirmLive === true;
  $('toggle').checked = settings.toggle === true;
}

function buildChips() {
  for (const seconds of PRESETS) {
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.className = 'chip';
    chip.dataset.seconds = String(seconds);
    chip.textContent = seconds === 0 ? text.live : `${seconds}s`;
    chip.addEventListener('click', () => saveSettings({ seconds }));
    $('chips').appendChild(chip);
  }
}

function showStatus(status) {
  $('status').dataset.status = status;
  $('status-text').textContent = text[status] || text.connecting;
  // Refused: the link for another PC is missing or old. Open its field.
  if (status === 'auth') $('advanced').open = true;
}

function wireInputs() {
  $('seconds').addEventListener('change', (event) => {
    const value = Math.round(Number(event.target.value));
    if (Number.isFinite(value)) saveSettings({ seconds: Math.max(0, Math.min(3600, value)) });
  });
  $('confirm').addEventListener('change', (event) => saveSettings({ confirmLive: event.target.checked }));
  $('dock-link').addEventListener('change', (event) => saveGlobals({ dockLink: event.target.value.trim() }));
  // The link holds the dock token: hidden unless asked, so it never shows on stream.
  $('reveal').addEventListener('click', () => {
    const isHidden = $('dock-link').type === 'password';
    $('dock-link').type = isHidden ? 'text' : 'password';
    $('reveal').textContent = isHidden ? text.hide : text.show;
  });
  $('open').addEventListener('click', () => send('sendToPlugin', { openDashboard: true }));
  $('integration').addEventListener('change', (event) => {
    const id = event.target.value;
    saveSettings({ id, name: integrationNames[id] || '' });
  });
  $('toggle').addEventListener('change', (event) => saveSettings({ toggle: event.target.checked }));
  $('reload-list').addEventListener('click', askIntegrations);
}

function handleMessage(message) {
  const settingsIn = message.payload && message.payload.settings;
  if (message.event === 'didReceiveGlobalSettings') {
    globals = settingsIn || {};
    showGlobals();
    if (globals.dockLink) $('advanced').open = true;
  }
  if (message.event === 'didReceiveSettings') {
    settings = settingsIn || {};
    showSettings();
  }
  if (message.event === 'sendToPropertyInspector' && message.payload) {
    const payload = message.payload;
    if (payload.integrations || payload.integrationsError) {
      showIntegrations(payload.integrations || [], payload.integrationsError);
      return;
    }
    const wasOnline = $('status').dataset.status === 'online';
    showStatus(payload.status);
    // Connected now: the list can load (it couldn't while closed).
    if (actionId === ACTION.integration && payload.status === 'online' && !wasOnline) askIntegrations();
    if (message.payload.themeColors && !themeDefaults) {
      themeDefaults = message.payload.themeColors;
      showGlobals();
    }
  }
}

// Called by the app: (port, uuid, registerEvent, info JSON, action info JSON).
// eslint-disable-next-line no-unused-vars
function connectElgatoStreamDeckSocket(port, uuid, registerEvent, infoJson, actionInfoJson) {
  const info = JSON.parse(infoJson || '{}');
  const actionInfo = JSON.parse(actionInfoJson || '{}');
  const language = String((info.application && info.application.language) || '');
  text = language.toLowerCase().startsWith('es') ? TEXT.es : TEXT.en;
  contextId = uuid;
  actionId = actionInfo.action || '';
  settings = (actionInfo.payload && actionInfo.payload.settings) || {};

  for (const node of document.querySelectorAll('[data-text]')) {
    node.textContent = text[node.dataset.text] || '';
  }
  const { version } = info.plugin || {};
  $('version').textContent = version ? `${text.version} ${version}` : '';
  showStatus('connecting');
  $('delay-card').hidden = actionId !== ACTION.delay;
  $('integration-card').hidden = actionId !== ACTION.integration;
  if (actionId === ACTION.integration) showIntegrations(null, '');
  $('confirm-card').hidden = actionId !== ACTION.delay && actionId !== ACTION.cut;
  if (actionId === ACTION.delay) buildChips();
  buildMotionChips();
  buildLook();
  showGlobals();
  showSettings();
  wireInputs();

  socket = new WebSocket(`ws://127.0.0.1:${port}`);
  socket.addEventListener('open', () => {
    socket.send(JSON.stringify({ event: registerEvent, uuid }));
    send('getGlobalSettings');
  });
  socket.addEventListener('message', (event) => {
    try {
      handleMessage(JSON.parse(event.data));
    } catch (error) {
      console.error('settings message not understood', error);
    }
  });
}
