// The words and numbers on a key. How a key is drawn lives in themes.js.
'use strict';

// The same words the dashboard uses: Disarm, Activate, Back to live.
const WORDS = {
  en: {
    live: 'LIVE', delay: 'DELAY', filling: 'FILLING', ready: 'READY', offAir: 'OFF AIR',
    cutIn: 'CUT IN', password: 'PASSWORD', closed: 'CLOSED', cutNow: 'CUT NOW',
    cutAfter: 'CUT AFTER', onlyFits: 'ONLY FITS', turnOn: 'turn on', disarm: 'disarm',
    activate: 'activate', goLive: 'go live', switchTo: 'switch', cancel: 'cancel',
    itAirs: 'it airs', onLive: "you're live", obsNotLive: 'OBS not live',
    openApp: 'open the app', pasteLink: 'paste dock link', noDelay: 'no delay on',
    alreadyLive: 'already live', failed: 'not now', pressAgain: 'press again',
    appClosed: 'app closed', noAnswer: 'no answer', checkPassword: 'check password', notReady: 'not ready yet',
    integration: 'INTEGRATION', pickOne: 'pick one', done: 'done', isOn: 'on',
    didntWork: "didn't work", busy: 'busy', tooSoon: 'too soon', offOnPc: 'off on PC', pickAgain: 'pick again',
    ending: 'ENDING', endNow: 'end now', holding: 'HOLDING', obsGone: 'OBS dropped', obsFroze: 'OBS froze', obsStopped: 'OBS stopped',
  },
  es: {
    live: 'DIRECTO', delay: 'DELAY', filling: 'CARGANDO', ready: 'LISTO', offAir: 'SIN EMITIR',
    cutIn: 'CORTE EN', password: 'CLAVE', closed: 'CERRADO', cutNow: 'CORTAR YA',
    cutAfter: 'CORTAR TRAS', onlyFits: 'SOLO CABEN', turnOn: 'poner delay', disarm: 'desarmar',
    activate: 'activar', goLive: 'a directo', switchTo: 'cambiar', cancel: 'cancelar',
    itAirs: 'emitirse', onLive: 'en directo', obsNotLive: 'OBS sin emitir',
    openApp: 'abre la app', pasteLink: 'pega el enlace', noDelay: 'sin delay',
    alreadyLive: 'ya en directo', failed: 'ahora no', pressAgain: 'pulsa otra vez',
    appClosed: 'app cerrada', noAnswer: 'sin respuesta', checkPassword: 'revisa la clave', notReady: 'aún no está',
    integration: 'INTEGRACIÓN', pickOne: 'elige una', done: 'hecho', isOn: 'activado',
    didntWork: 'no funcionó', busy: 'ocupado', tooSoon: 'muy pronto', offOnPc: 'apagada en PC', pickAgain: 'elige otra',
    ending: 'TERMINANDO', endNow: 'terminar ya', holding: 'EN ESPERA', obsGone: 'OBS caído', obsFroze: 'OBS colgado', obsStopped: 'OBS parado',
  },
};

/** Words for the app language ('es', 'es-ES', ... get Spanish). */
function wordsFor(language) {
  return String(language || '').toLowerCase().startsWith('es') ? WORDS.es : WORDS.en;
}

// InstantClone's refusals (controller.rs, web.rs), in the words a key has room for.
const REFUSALS = [
  { match: /OBS isn't sending|no stream data/i, word: 'obsNotLive' },
  { match: /not ready yet/i, word: 'notReady' },
  { match: /no delay (armed|is active)/i, word: 'noDelay' },
  { match: /runs nothing/i, word: 'pickOne' },
  { match: /anymore/i, word: 'pickAgain' },
  { match: /integration is off/i, word: 'offOnPc' },
  { match: /busy/i, word: 'busy' },
];

/**
 * Why a press failed, short enough for a key's bottom line. `result` is
 * what instantclone.post resolved: `{ status, error }`.
 */
function failureText(result, words) {
  if (result.status === 401 || result.status === 302) return words.checkPassword;
  if (result.status === 0) return result.error === 'timeout' ? words.noAnswer : words.appClosed;
  const refusal = REFUSALS.find((each) => each.match.test(result.error || ''));
  return refusal ? words[refusal.word] : words.failed;
}

/** 45 -> "45s", 100 -> "1:40", 3600 -> "60:00". Fits a key at 46 px. */
function formatSeconds(seconds) {
  const whole = Math.max(0, Math.round(seconds));
  if (whole < 100) return `${whole}s`;
  const minutes = Math.floor(whole / 60);
  return `${minutes}:${String(whole % 60).padStart(2, '0')}`;
}

/** Two delays count as the same within a quarter second. */
function isSameDelay(a, b) {
  return Math.abs((a || 0) - (b || 0)) <= 250;
}

module.exports = { wordsFor, formatSeconds, isSameDelay, failureText };
