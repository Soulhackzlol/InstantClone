// Talking to InstantClone: one shared live-state feed (GET /events, the
// same server-sent stream the dashboard uses) and the control calls
// (POST /delay, /stop, /dock/deck/press, ...). The feed only runs while a
// key is on screen, so a deck sitting on another page costs nothing.
//
// Finding it: InstantClone on this PC keeps its address and dock token in
// ADDRESS_FILE (src/streamdeck.rs), read on every connect and before every
// press, so a new port or password needs nothing from the streamer. A
// link pasted in the settings is for InstantClone on another PC.
'use strict';

const fs = require('fs');
const http = require('http');
const { join } = require('path');

const DEFAULT_BASE_URL = 'http://127.0.0.1:7799';
const ADDRESS_FILE = process.env.APPDATA
  ? join(process.env.APPDATA, 'InstantClone', 'stream-deck.json')
  : '';
const RETRY_MIN_MS = 1000;
const RETRY_MAX_MS = 5000;
// A pasted link with a wrong token won't fix itself; retry slowly until
// it changes. Found through the file, a new token can land any moment.
const RETRY_AUTH_MS = 30000;
const CALL_TIMEOUT_MS = 4000;
// InstantClone sends the state at least every 10 s. Silence for longer
// means a frozen app or a half-open link (a PC back from sleep): keys must
// not keep showing a delay that may be gone.
const FEED_SILENCE_MS = 25000;
// One state frame is a few KB; a stream with no frame end is not ours.
const MAX_FRAME_BYTES = 1024 * 1024;

/**
 * Turn the dock link a user pastes (http://127.0.0.1:7799/dock?token=...)
 * into the address and token. Empty, unreadable or not plain http (all
 * InstantClone serves) means the defaults.
 */
function parseDockLink(link) {
  const text = String(link || '').trim();
  const defaults = { baseUrl: DEFAULT_BASE_URL, token: '' };
  if (!text) return defaults;
  try {
    const url = new URL(text.includes('://') ? text : `http://${text}`);
    if (url.protocol !== 'http:') return defaults;
    return { baseUrl: url.origin, token: url.searchParams.get('token') || '' };
  } catch {
    return defaults;
  }
}

/** InstantClone on this PC, from its address file; null when there is none. */
function readAddressFile() {
  if (!ADDRESS_FILE) return null;
  try {
    const found = JSON.parse(fs.readFileSync(ADDRESS_FILE, 'utf8'));
    const url = new URL(found.url);
    if (url.protocol !== 'http:') return null;
    const token = typeof found.token === 'string' ? found.token : '';
    return { baseUrl: url.origin, token, fromFile: true };
  } catch {
    return null;
  }
}

/** Whether an address is this PC, which the address file describes better. */
function isThisPc(baseUrl) {
  const host = new URL(baseUrl).hostname;
  return host === '127.0.0.1' || host === 'localhost' || host === '[::1]';
}

/**
 * Where to reach InstantClone: a pasted link to another PC, else the
 * address file, else the pasted link or the defaults. A link to this PC
 * gives way to the file, which stays right when the port changes.
 */
function resolveAddress(link) {
  const pasted = parseDockLink(link);
  if (String(link || '').trim() && !isThisPc(pasted.baseUrl)) return pasted;
  return readAddressFile() || pasted;
}

function isSameAddress(a, b) {
  return a.baseUrl === b.baseUrl && a.token === b.token;
}

function withToken(path, token) {
  return token ? `${path}?token=${encodeURIComponent(token)}` : path;
}

/**
 * `onState(state)` gets every state snapshot; `onStatus(status)` gets
 * 'connecting', 'online', 'closed' (app not running) or 'auth' (refused:
 * the pasted link to another PC is missing or old).
 */
function createInstantClone({ onState, onStatus }) {
  let link = '';
  let address = resolveAddress(link);
  let wanted = false;
  let request = null;
  let retryTimer = null;
  let retryDelay = RETRY_MIN_MS;
  let status = '';
  let silenceTimer = null;

  const setStatus = (next) => {
    if (next === status) return;
    status = next;
    onStatus(next);
  };

  const stopFeed = () => {
    clearTimeout(retryTimer);
    clearTimeout(silenceTimer);
    retryTimer = null;
    if (request) request.destroy();
    request = null;
  };

  /** (Re)start the silence watch: a feed that goes quiet is closed and redialled. */
  const watchSilence = (feed) => {
    clearTimeout(silenceTimer);
    silenceTimer = setTimeout(() => {
      if (request !== feed) return;
      feed.destroy();
      feedEnded(feed, 'closed', RETRY_MIN_MS);
    }, FEED_SILENCE_MS);
  };

  const scheduleRetry = (delay) => {
    if (!wanted || retryTimer) return;
    retryTimer = setTimeout(() => {
      retryTimer = null;
      openFeed();
    }, delay);
  };

  const openFeed = () => {
    if (!wanted || request) return;
    address = resolveAddress(link);
    if (status !== 'online') setStatus('connecting');
    const url = new URL(withToken('/events', address.token), address.baseUrl);
    const current = http.get(url, { headers: { Accept: 'text/event-stream' } }, (response) => {
      if (response.statusCode === 401 || response.statusCode === 302) {
        response.resume();
        feedEnded(current, 'auth', address.fromFile ? RETRY_MAX_MS : RETRY_AUTH_MS);
        return;
      }
      if (response.statusCode !== 200) {
        // Something else answers on that port: not InstantClone's feed.
        response.resume();
        feedEnded(current, 'closed', RETRY_MAX_MS);
        return;
      }
      watchSilence(current);
      readEvents(response, (state) => {
        retryDelay = RETRY_MIN_MS;
        watchSilence(current);
        setStatus('online');
        onState(state);
      }, () => current.destroy());
      // 'close' fires however the stream ends: a clean end, the app
      // quitting mid-stream (ECONNRESET) or us closing it.
      response.on('error', () => {});
      response.on('close', () => feedEnded(current, 'closed', RETRY_MIN_MS));
    });
    current.on('error', () => {
      feedEnded(current, 'closed', retryDelay);
      retryDelay = Math.min(retryDelay * 2, RETRY_MAX_MS);
    });
    request = current;
  };

  /** One feed request is over. Ignored if it was already replaced or stopped. */
  const feedEnded = (ended, nextStatus, delay) => {
    if (request !== ended) return;
    request = null;
    clearTimeout(silenceTimer);
    setStatus(nextStatus);
    scheduleRetry(delay);
  };

  /** Follow a new address at once: the open feed is for the old one. */
  const refreshAddress = () => {
    const next = resolveAddress(link);
    if (isSameAddress(next, address)) return;
    address = next;
    stopFeed();
    retryDelay = RETRY_MIN_MS;
    openFeed();
  };

  return {
    /** Use the link from the plugin settings (empty = find it on this PC). */
    setDockLink(next) {
      link = String(next || '').trim();
      refreshAddress();
    },
    /** Run the feed only while some key is visible. */
    setWanted(isWanted) {
      if (isWanted === wanted) return;
      wanted = isWanted;
      if (wanted) openFeed();
      else stopFeed();
    },
    /** The dashboard's address, for the settings panel's Open button. */
    dashboardUrl() {
      return `${resolveAddress(link).baseUrl}/`;
    },
    /**
     * POST a control call. Resolves `{ ok, status, error }`, never rejects.
     * A press re-reads the address first: a feed that is still open says
     * nothing about a password set or a token renewed since.
     */
    post(path, form) {
      refreshAddress();
      return callApi(address, 'POST', path, form);
    },
    /** GET a list (the Integration key's choices). Resolves `{ ok, status, error, data }`. */
    get(path) {
      refreshAddress();
      return callApi(address, 'GET', path);
    },
  };
}

/** Parse `data: ...` frames off a server-sent event stream; `onJunk` when it isn't one. */
function readEvents(response, onState, onJunk) {
  response.setEncoding('utf8');
  let buffer = '';
  response.on('data', (chunk) => {
    buffer += chunk;
    if (buffer.length > MAX_FRAME_BYTES) {
      buffer = '';
      onJunk();
      return;
    }
    let end = buffer.indexOf('\n\n');
    while (end !== -1) {
      const block = buffer.slice(0, end);
      buffer = buffer.slice(end + 2);
      const data = block
        .split('\n')
        .filter((line) => line.startsWith('data:'))
        .map((line) => line.slice(5).trimStart())
        .join('\n');
      if (data) {
        try {
          onState(JSON.parse(data));
        } catch {
          // A frame that isn't state JSON (a comment or keep-alive): skip it.
        }
      }
      end = buffer.indexOf('\n\n');
    }
  });
}

/** One call to InstantClone: a form POST or a GET. Resolves `{ ok, status, error, data }`. */
function callApi(address, method, path, form) {
  const body = method === 'POST' ? new URLSearchParams(form || {}).toString() : '';
  const url = new URL(withToken(path, address.token), address.baseUrl);
  return new Promise((resolve) => {
    const request = http.request(
      url,
      {
        method,
        timeout: CALL_TIMEOUT_MS,
        headers: {
          'Content-Type': 'application/x-www-form-urlencoded',
          'Content-Length': Buffer.byteLength(body),
        },
      },
      (response) => {
        let text = '';
        response.setEncoding('utf8');
        response.on('error', () => resolve({ ok: false, status: 0, error: 'connection lost' }));
        response.on('data', (chunk) => (text += chunk));
        response.on('end', () => {
          const ok = response.statusCode >= 200 && response.statusCode < 300;
          let error = '';
          let data = null;
          try {
            data = JSON.parse(text);
            error = data.error || '';
          } catch {
            error = ok ? '' : text.slice(0, 120);
          }
          resolve({ ok, status: response.statusCode, error, data });
        });
      },
    );
    request.on('timeout', () => {
      resolve({ ok: false, status: 0, error: 'timeout' });
      request.destroy();
    });
    request.on('error', () => resolve({ ok: false, status: 0, error: 'InstantClone is not running' }));
    request.end(body);
  });
}

module.exports = { createInstantClone, parseDockLink };
