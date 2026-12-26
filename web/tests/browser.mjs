// The real app in a real browser, for what a stand-in page (page.mjs) can't
// show: that a control saves what it says, and still shows it after a
// restart.
//
// `openApp(t)` starts the built InstantClone for one test: a folder, ports
// and a browser of its own, closed when the test ends, with nothing of yours
// in reach. No test finds what another left behind, so each one runs alone
// and in any order. `app.page()` opens a page of it in an installed Chrome,
// Edge or Chromium with no window. No dependencies: the browser is driven
// over a pipe, in its own protocol (CDP).
import assert from 'node:assert/strict';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const REPO = path.dirname(path.dirname(path.dirname(fileURLToPath(import.meta.url))));
const WINDOWS = process.platform === 'win32';
/** How long anything may take to happen before a test calls it broken. */
const PATIENCE_MS = 30_000;
const POLL_MS = 40;

const APP_NAME = WINDOWS ? 'instantclone.exe' : 'instantclone';
const BROWSERS = WINDOWS
  ? [process.env.ProgramFiles, process.env['ProgramFiles(x86)'], process.env.LOCALAPPDATA].filter(Boolean).flatMap(dir => [
    path.join(dir, 'Google/Chrome/Application/chrome.exe'), path.join(dir, 'Microsoft/Edge/Application/msedge.exe')])
  : ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser', '/usr/bin/microsoft-edge'];

const changedAt = file => fs.statSync(file).mtimeMs;

/** When the newest file the app is built from last changed. */
function sourceChangedAt() {
  const files = ['src', 'web'].flatMap(folder => fs.readdirSync(path.join(REPO, folder), { recursive: true, withFileTypes: true })
    .filter(entry => entry.isFile())
    .map(entry => path.join(entry.parentPath ?? entry.path, entry.name))
    .filter(file => !file.startsWith(path.join(REPO, 'web', 'tests'))));
  return Math.max(...files.map(changedAt));
}

const builtApp = ['release', 'debug'].map(profile => path.join(REPO, 'target', profile, APP_NAME))
  .filter(file => fs.existsSync(file)).sort((a, b) => changedAt(b) - changedAt(a))[0];
const browser = [process.env.BROWSER_PATH, ...BROWSERS].find(file => file && fs.existsSync(file));

function whatIsMissing() {
  if (!builtApp) return 'no built app: run cargo build first';
  // An old build would pass or fail for pages that are no longer there.
  if (changedAt(builtApp) < sourceChangedAt()) return 'the built app is older than its source: run cargo build first';
  if (!browser) return 'no Chrome, Edge or Chromium found: name one in BROWSER_PATH';
  return '';
}

const missing = whatIsMissing();
if (missing && process.env.CI) throw new Error(missing);
/** Options for `test()`: skipped, saying why, where the app or a browser is missing. Never in CI. */
export const LIVE = { skip: missing || false, timeout: 240_000 };

/** Ask `check` over and over until it answers with something; `what` names the wait when it never does. */
export async function until(check, what) {
  const deadline = Date.now() + PATIENCE_MS;
  for (;;) {
    const got = await check();
    if (got) return got;
    if (Date.now() > deadline) throw new Error(`waited ${PATIENCE_MS / 1000} s for ${what}`);
    await sleep(POLL_MS);
  }
}

/** A port nothing uses. The app asks in a window of its own about one that is taken. */
export function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer().on('error', reject).listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

/** End a program this file started, and wait until it is gone. */
function stop(child) {
  if (child.exitCode !== null || child.signalCode !== null) return Promise.resolve();
  return new Promise(resolve => { child.once('exit', resolve); child.kill(); });
}

/** Chrome's own protocol over its pipe: `send` a command, `on` an event. */
async function openBrowser(dir) {
  const child = spawn(browser, [
    '--headless=new', '--remote-debugging-pipe', `--user-data-dir=${path.join(dir, 'browser')}`, '--no-first-run',
    '--no-default-browser-check', '--disable-background-networking', '--disable-component-update', '--mute-audio',
    '--disable-background-timer-throttling', '--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding',
    // A CI container has no user namespaces for the sandbox; only the app's own pages are opened.
    ...(process.env.CI && !WINDOWS ? ['--no-sandbox'] : []), 'about:blank',
  ], { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'], windowsHide: true });
  const [, , , input, output] = child.stdio;
  const waiting = new Map(), listeners = [];
  let last = 0, rest = '';
  output.setEncoding('utf8').on('data', chunk => {
    const messages = (rest + chunk).split('\0');
    rest = messages.pop();
    for (const text of messages) {
      const message = JSON.parse(text);
      if (!message.id) { listeners.forEach(listen => listen(message)); continue; }
      const { resolve, reject, method } = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.error) reject(new Error(`${method}: ${message.error.message}`)); else resolve(message.result);
    }
  });
  input.on('error', () => {});
  child.on('exit', () => waiting.forEach(({ reject, method }) => reject(new Error(`the browser closed during ${method}`))));
  return {
    send: (method, params = {}, sessionId) => new Promise((resolve, reject) => {
      waiting.set(++last, { resolve, reject, method });
      input.write(`${JSON.stringify({ id: last, method, params, sessionId })}\0`);
    }),
    on: listen => listeners.push(listen),
    close: () => stop(child),
  };
}

/** Runs in the page: where to click `selector`, once it takes clicks, has stopped moving and nothing covers it. */
async function clickPoint(selector) {
  const el = document.querySelector(selector);
  if (!el || el.disabled) return null;
  el.scrollIntoView({ block: 'center', inline: 'center' });
  const before = el.getBoundingClientRect();
  await new Promise(resolve => setTimeout(resolve, 30));
  const box = el.getBoundingClientRect();
  if (!box.width || !box.height || box.x !== before.x || box.y !== before.y) return null;
  const x = box.x + box.width / 2, y = box.y + box.height / 2;
  const top = document.elementFromPoint(x, y);
  return top && (el.contains(top) || top.contains(el)) ? { x, y } : null;
}

/** Runs in the page: put a value in a field and say so, the way a hand would. */
function setField(selector, value) {
  const el = document.querySelector(selector);
  if (!el) throw new Error(`no field ${selector}`);
  if (el.type === 'checkbox') { if (el.checked !== value) el.click(); return; }
  el.value = value;
  for (const type of ['input', 'change']) el.dispatchEvent(new Event(type, { bubbles: true }));
}

async function openPage(browserPipe, origin, { width, height, inside, motion, problems }) {
  // A profile and window each: pages of one site in one profile share a
  // process, and a tab behind another is slowed down.
  const { browserContextId } = await browserPipe.send('Target.createBrowserContext');
  const { targetId } = await browserPipe.send('Target.createTarget', { url: 'about:blank', browserContextId, newWindow: true });
  const { sessionId } = await browserPipe.send('Target.attachToTarget', { targetId, flatten: true });
  const send = (method, params) => browserPipe.send(method, params, sessionId);
  let loaded = 0;
  browserPipe.on(({ method, params, sessionId: from }) => {
    if (from !== sessionId) return;
    if (method === 'Page.loadEventFired') loaded += 1;
    if (method === 'Page.javascriptDialogOpening') send('Page.handleJavaScriptDialog', { accept: true, promptText: page.answer });
    // A page left before it had loaded takes the request with it.
    if (method === 'Fetch.requestPaused') openUp(params).catch(() => {});
    if (method === 'Runtime.exceptionThrown') {
      const { exception, text } = params.exceptionDetails;
      problems.push(exception?.description || text);
    }
  });
  // The one line page.mjs adds too: a way into a script that keeps its functions to itself.
  async function openUp({ requestId }) {
    const { body, base64Encoded } = await send('Fetch.getResponseBody', { requestId });
    const source = base64Encoded ? Buffer.from(body, 'base64').toString('utf8') : body;
    const close = source.lastIndexOf('})();');
    const opened = `${source.slice(0, close)};window.__inside = code => eval(code);\n${source.slice(close)}`;
    await send('Fetch.fulfillRequest', {
      requestId, responseCode: 200, responseHeaders: [{ name: 'Content-Type', value: 'text/javascript' }],
      body: Buffer.from(opened).toString('base64'),
    });
  }
  const page = {
    /** What the next prompt() is answered with. */
    answer: '',
    /** Run a function in the page and hand back what it returns. */
    async run(work, ...args) {
      const expression = `(${work})(...${JSON.stringify(args)})`;
      const { result, exceptionDetails } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description || exceptionDetails.text);
      return result.value;
    },
    until: (work, what, ...args) => until(() => page.run(work, ...args).catch(() => false), what),
    async goto(address) {
      const before = loaded;
      await send('Page.navigate', { url: origin() + address });
      await until(() => loaded > before, `${address} to load`);
    },
    set: (selector, value) => page.run(setField, selector, value),
    /** A real click, held down for `heldMs`: fails when the control is hidden, disabled, covered or still moving. */
    async click(selector, { heldMs = 0 } = {}) {
      const at = await until(() => page.run(clickPoint, selector), `${selector} to be there to click`);
      await send('Input.dispatchMouseEvent', { type: 'mousePressed', ...at, button: 'left', clickCount: 1 });
      if (heldMs) await sleep(heldMs);
      await send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at, button: 'left', clickCount: 1 });
    },
    /** Pick `selector` up by its middle, carry it `x` and `y` px in small steps, and let go. */
    async drag(selector, { x, y }) {
      const from = await until(() => page.run(clickPoint, selector), `${selector} to be there to drag`);
      const at = (type, part) => send('Input.dispatchMouseEvent', { type, x: from.x + x * part, y: from.y + y * part, button: 'left', buttons: 1, clickCount: 1 });
      await at('mousePressed', 0);
      for (let part = 0.1; part < 1; part += 0.1) await at('mouseMoved', part);
      await at('mouseMoved', 1);
      await at('mouseReleased', 1);
    },
    press: ({ key, code, keyCode, modifiers = 0 }) => send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key, code, windowsVirtualKeyCode: keyCode, modifiers }),
  };
  await send('Page.enable');
  await send('Runtime.enable');
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  await send('Emulation.setFocusEmulationEnabled', { enabled: true });
  // Nothing to wait for: things land where they end up. `motion` is for a test about the movement itself.
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: motion ? 'no-preference' : 'reduce' }] });
  // An overlay is served sandboxed: it has no storage, and no tour to skip.
  await send('Page.addScriptToEvaluateOnNewDocument', { source: `if (window === top && origin !== 'null') localStorage.setItem('instantclone_onboarded', '1')` });
  if (inside) await send('Fetch.enable', { patterns: [{ urlPattern: `*/${inside}*`, requestStage: 'Response' }] });
  return page;
}

/** The lines of the settings file for a destination, the `at`th one. Its key is made up. */
const destinationLines = ({ platform, ...more }, at) => Object.entries({ id: `d${at}`, name: platform, platform, enabled: true, stream_key: 'made-up', ...more })
  .map(([field, value]) => `destination.${at}.${field}=${value}`);

/**
 * Start the app for the test `t`, set up and in English, with `config` added
 * to its settings file and these `destinations`: a platform each, and any
 * other field of the file. It ends with the test, and fails it if a page
 * threw an error.
 */
export async function openApp(t, { config = '', destinations = [] } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ic-live-'));
  let running, pipe;
  const problems = [];
  t.after(async () => {
    await Promise.all([pipe?.close(), running && stop(running)]);
    // Windows holds on to the folder for a moment after the browser is gone. (rmSync gives up at once.)
    await fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
    assert.deepEqual(problems, [], 'errors the pages threw');
  });
  const settings = path.join(dir, 'app.config');
  for (const folder of ['overlays', 'home']) fs.mkdirSync(path.join(dir, folder));
  let port = await freePort();
  fs.writeFileSync(settings, [
    `web_port=${port}`, `ingest_port=${await freePort()}`, 'buffer_mb=64', 'buffer_path=app.buf', 'overlays_dir=overlays',
    'configured=true', 'overlays_seeded=true', 'update_check_enabled=false', 'ui_language=en', config, ...destinations.flatMap(destinationLines), ''].join('\n'));
  const home = path.join(dir, 'home');
  const env = {
    ...process.env, CONFIG_PATH: settings, INSTANTCLONE_NO_BROWSER: '1', APPDATA: home, LOCALAPPDATA: home,
    HOME: home, XDG_CONFIG_HOME: home, XDG_DATA_HOME: home, XDG_CACHE_HOME: home,
  };
  const origin = () => `http://127.0.0.1:${port}`;
  const start = async () => {
    const child = spawn(builtApp, { cwd: dir, env, stdio: 'ignore', windowsHide: true });
    running = child;
    await until(() => fetch(`${origin()}/config`).then(answer => answer.ok, () => false), 'the app to answer');
  };
  await start();
  pipe = await openBrowser(dir);
  return {
    dir,
    saved: () => fs.readFileSync(settings, 'utf8'),
    get: async address => (await fetch(origin() + address)).json(),
    /** What `address` answers a request with these headers; of a feed, its first news. */
    ask: async (address, headers = {}) => {
      const answer = await fetch(origin() + address, { headers });
      if (!answer.headers.get('content-type').includes('event-stream')) return answer.text();
      let heard = '';
      for await (const chunk of answer.body.pipeThrough(new TextDecoderStream())) if ((heard += chunk).match(/^data:.*\n\n/m)) break;
      return heard.slice(heard.indexOf('data:'));
    },
    status: async address => (await fetch(new URL(address, origin()), { redirect: 'manual' })).status,
    post: async (address, body, type = 'application/json') => (await fetch(origin() + address, {
      method: 'POST', headers: { 'Content-Type': type, Origin: origin() }, body: typeof body === 'string' ? body : JSON.stringify(body),
    })).json(),
    page: ({ width = 1400, height = 950, inside = '', motion = false } = {}) => openPage(pipe, origin, { width, height, inside, motion, problems }),
    /** Close the app and start it again, on `newPort` when its own was changed. `meanwhile` runs with it closed. */
    async restart(newPort = port, meanwhile = () => {}) {
      await stop(running);
      await meanwhile();
      port = newPort;
      await start();
    },
  };
}
