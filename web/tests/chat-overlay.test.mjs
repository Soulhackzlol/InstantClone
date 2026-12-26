// The chat overlay's names, said in more than one place: the styles and what
// viewers may change are drawn by web/chat-overlay/, picked in the
// Integrations tab and checked by the app.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { rustList as listIn } from './page.mjs';
import { readWebFile } from './web-files.mjs';

const read = path => fs.readFileSync(new URL(path, import.meta.url), 'utf8');
/** What `const name = …` (or `name = …` in a list) in `src` holds. */
function constant(src, name) {
  const from = src.search(new RegExp(`\\b${name} = `)) + name.length + 3;
  assert.ok(from > name.length + 2, `${name} is there`);
  const open = src[from], close = open === '{' ? '}' : ']';
  let depth = 0, at = from;
  do { depth += src[at] === open ? 1 : src[at] === close ? -1 : 0; at++; } while (depth);
  // The helpers and curves an entry is made with: the tests only read names.
  const others = new Proxy({}, { has: (_, name) => !(name in globalThis), get: () => () => '' });
  return vm.runInNewContext(`(${src.slice(from, at)})`, others);
}
const engine = readWebFile('chat-overlay.js');
const step = read('../integrations/chat-look.js');
const rustList = name => listIn('src/integrations/chat_look.rs', name);
const sorted = list => [...list].sort();

test('the Integrations tab offers every chat style there is', () => {
  const styles = Object.keys(constant(engine, 'STYLES'));
  assert.deepEqual(sorted(constant(step, 'CHAT_STYLES')), sorted(styles));
  const shelf = read('../chat-editor/gallery.js').match(/'([^']+)'\s*\.split\(' '\)/)[1].split(' ');
  assert.deepEqual(sorted(shelf), sorted(styles), 'and so does the editor');
});

test('what viewers may change is the same everywhere', () => {
  const parts = rustList('PARTS');
  assert.deepEqual(Object.keys(constant(engine, 'CAN')), parts);
  assert.deepEqual([...constant(step, 'VIEWER_PARTS')].map(p => p[0]), parts);
  assert.equal(constant(step, 'CHAT_LOOK_NEW').viewer.can, parts.join(','), 'a new step lets them change it all');
});

test('every word an overlay reads in a look can be asked for with !me, and no other', () => {
  const names = name => [...constant(engine, name)].map(entry => (typeof entry === 'string' ? entry : entry[0]).toLowerCase());
  const keys = name => Object.keys(constant(engine, name)).filter(word => word !== 'none');
  const looks = [...['HUES', 'EDGES', 'SIZES', 'COMES', 'REVEALS'].flatMap(keys), ...['IDLE_WORDS', 'THEMES', 'FONTS'].flatMap(names)];
  assert.deepEqual(sorted(rustList('LOOK_WORDS')), sorted(new Set(looks)));
  const exits = keys('GOES').filter(word => !looks.includes(word));
  assert.deepEqual(sorted(rustList('EXIT_WORDS')), sorted(exits), 'words only for leaving');
});

test('every way an emoji flies can be picked', () => {
  assert.deepEqual([...constant(step, 'EMOJI_WAYS')].map(w => w[0]), rustList('WAYS'));
});

test('an overlay knows its own name from the address OBS opens', () => {
  const code = read('../chat-overlay/live.js').match(/const page = (.+);/)[1];
  for (const pathname of ['/overlay/my-chat.html', '/overlay/my-chat'])
    assert.equal(vm.runInNewContext(code, { location: { pathname } }), 'my-chat');
});

test('what the editor asks of the dashboard is within its reach', () => {
  // In a frame it sees only the page's functions and what is put on `window`:
  // a top-level `const` is neither.
  const files = (dir, ext) => fs.readdirSync(new URL(dir, import.meta.url), { recursive: true })
    .filter(f => f.endsWith(ext)).map(f => read(dir + f.replaceAll('\\', '/'))).join('\n');
  const asked = new Set([...files('../chat-editor/', '.js').matchAll(/\bhost\.(\w+)/g)].map(m => m[1]));
  const page = files('../dashboard/', '.js') + files('../integrations/', '.js');
  assert.ok(asked.has('ChatPage'));
  for (const name of asked) {
    assert.match(page, new RegExp(`function ${name}\\(|window\\.${name} = `), name);
  }
});
