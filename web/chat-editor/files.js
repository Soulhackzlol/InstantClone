// ---- the overlay's file: opened, saved, named ----
// (The list of them, with copies and deleting, is the Overlay tab's: studio.js.)
let doc = { slug: '', name: '' }, // no slug: not a file yet
  files = [], // every overlay there is, for names and addresses
  shared = '[]', // your own styles as every overlay has them
  asSaved = '', // its look as the file has it
  savedName = '',
  writing = Promise.resolve(), // one write at a time, so an older version never lands on a newer one
  inFlight = false,
  draft = true; // nothing is written: it is being made (builder.js), or only shown
const chats = () => files.filter(f => f.kind === 'chat' && !host.isDeleting('overlay:' + f.slug));
async function readFiles() {
  try {
    const reply = await fetch('/overlays', { cache: 'no-store' });
    if (reply.ok) files = await reply.json();
  } catch {
    // The app is closed: the next save says so.
  }
}
// `name`, or "name 2" when another overlay has it.
function freeName(name) {
  let free = name;
  for (let n = 2; files.some(f => f.name === free); n++) free = `${name} ${n}`;
  return free;
}
// Its address, which stays when it is renamed: OBS keeps finding it. goal-... and timer-... name goals' and timers' own.
function freeSlug(name) {
  const base =
    name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .replace(/^(goal|timer)-/, '$1s-')
      .slice(0, 60) || 'chat';
  let slug = base;
  for (let n = 2; files.some(f => f.slug.toLowerCase() === slug); n++) slug = `${base.slice(0, 56)}-${n}`;
  return slug;
}
// The whole file: the overlay page (web/chat-overlay/) and this look. ("<\/script>": this script is written in a page.)
const pageOf = (name, look) => `<!DOCTYPE html>
<html lang="${look.lang}">
<head>
<meta charset="utf-8">
<meta name="ic-kind" content="chat">
<title>${name.replaceAll('&', '&amp;').replaceAll('<', '&lt;')}</title>
<link rel="stylesheet" href="/chat-overlay.css">
</head>
<body class="ic-chat">
<div class="stage" id="stage" data-chat=""><div class="world" id="world"></div></div>
<script type="application/json" id="ic-look">${JSON.stringify(look).replaceAll('<', '\\u003c')}<\/script>
<script src="/chat-overlay.js"><\/script>
</body>
</html>
`;
// Viewers see a change once it is saved. A look being tried is not the overlay's own.
const lookNow = () => JSON.stringify(mood || S),
  isDirty = () => !draft && (doc.name !== savedName || lookNow() !== asSaved);
// Something changed: the button says there is something to save. Your own styles don't wait for it.
function edited() {
  drawSave();
  if (SHOW === null && JSON.stringify(S.mine) !== shared) shareStyles(S.mine);
}
function drawSave() {
  const b = $('save'),
    dirty = isDirty();
  b.disabled = inFlight || !dirty;
  b.textContent = tr(inFlight ? 'Saving…' : dirty ? 'Save' : 'Saved');
  b.title = tr(dirty ? 'Viewers see your changes once you save (Ctrl+S)' : 'Everything is saved');
}
// Written now; true once it is.
async function save() {
  if (later) record();
  inFlight = true;
  drawSave();
  if (!doc.slug) {
    // Another window may have made one since, or kept a style: its address is taken, and the style is this one's too.
    await writing;
    await readFiles();
    takeStyles((await stylesSoFar()) || S.mine);
    doc.slug = freeSlug(doc.name);
    files.push({ slug: doc.slug, name: doc.name, kind: 'chat' });
  }
  const mine = doc,
    { slug, name } = doc,
    look = lookNow();
  wrote = [look, ...wrote].slice(0, 5);
  const run = writing.then(() => host.postAction('/overlays/' + encodeURIComponent(slug), pageOf(name, JSON.parse(look))));
  writing = run.catch(() => {});
  const reply = await run;
  inFlight = false;
  if (!reply.ok) host.toastFailure('Could not save the overlay', reply);
  else if (doc === mine) {
    asSaved = look;
    savedName = name;
  }
  drawSave();
  return reply.ok;
}
// Your own styles are the same in every chat overlay: kept, renamed or deleted in one, they change in all of their files
// at once, this one's too.
function shareStyles(mine) {
  haveStyles(mine);
  writing = writing.then(() => writeStyles(mine)).catch(() => {});
}
// They are no step of one overlay's history: undoing its look never takes one away, or brings one back.
function haveStyles(mine) {
  shared = JSON.stringify(mine);
  if (asSaved) asSaved = JSON.stringify({ ...JSON.parse(asSaved), mine });
  const isGone = n => n.startsWith('mine') && !mine.some(m => 'mine' + m.id === n);
  past = past.map(step => {
    const look = { ...JSON.parse(step), mine };
    if (isGone(look.style)) look.style = '';
    if (isGone(look.base)) look.base = 'Bubbles';
    return JSON.stringify(look);
  });
  if (at && past[at] === past[at - 1]) past.splice(at--, 1);
  drawSteps();
  drawSave();
}
async function writeStyles(mine) {
  await readFiles();
  for (const { slug } of chats()) {
    const at = '/overlay/' + encodeURIComponent(slug) + '.html?look=1',
      page = await fetch(at, { cache: 'no-store' }).then(r => (r.ok ? r.text() : ''), () => ''),
      kept = page.match(/(<script type="application\/json" id="ic-look">)([^<]*)(<\/script>)/);
    if (!kept) continue;
    let look;
    try {
      look = JSON.stringify({ ...JSON.parse(kept[2]), mine }).replaceAll('<', '\\u003c');
    } catch {
      continue; // edited by hand into something else: left alone
    }
    await host.postAction('/overlays/' + encodeURIComponent(slug), page.replace(kept[0], () => kept[1] + look + kept[3]));
  }
}
// The look a file holds and its name, or null.
async function readFile(slug) {
  try {
    const reply = await fetch(`/overlay/${encodeURIComponent(slug)}.html?look=1`, { cache: 'no-store' });
    if (!reply.ok) return null;
    const file = new DOMParser().parseFromString(await reply.text(), 'text/html'),
      look = file.getElementById('ic-look');
    return look && { look: readSaved(JSON.parse(look.textContent)), name: file.title || slug };
  } catch {
    return null;
  }
}
// Puts an overlay on the page, with a history of its own.
function takeUp(slug, name, look) {
  closePop();
  endMood();
  clearTimeout(later);
  later = 0;
  look.lang = document.documentElement.lang;
  ghostAll(look);
  doc = { slug, name };
  S = look;
  asSaved = JSON.stringify(S);
  savedName = name;
  shared = JSON.stringify(S.mine);
  past = [asSaved];
  at = 0;
  $('name').textContent = name;
  drawSave();
  render();
  sync();
}
async function openFile(slug) {
  const file = await readFile(slug);
  if (file) takeUp(slug, file.name, file.look);
  return !!file;
}
function rename() {
  const name = $('name').textContent.replace(/\s+/g, ' ').trim().slice(0, 80);
  $('name').textContent = name || doc.name;
  $('name').scrollLeft = 0;
  if (!name || name === doc.name) return;
  doc.name = name;
  const file = files.find(f => f.slug === doc.slug);
  if (file) file.name = name;
  drawSave();
}
async function copyUrl() {
  const url = `${location.origin}/overlay/${encodeURIComponent(doc.slug)}.html`;
  const copied = await navigator.clipboard?.writeText(url).then(
    () => true,
    () => false,
  );
  if (copied || (await host.writeClipboard(url))) host.toast('Copied', 'ok');
  else host.toast("Couldn't copy it here", 'err');
}
// Shown again (wake), or something in the overlays folder changed (reread): an overlay changed or deleted meanwhile, in
// another window or by hand, is read again.
function wake() {
  stir();
  if (SHOW === null) readAutos();
  reread();
}
let toldOf = '', // the other window's save already said
  wrote = []; // the looks this window saved last, whichever of them the file still has
// A look without your own styles, which every window keeps the same.
const bare = look => JSON.stringify({ ...look, mine: 0 });
function sayChanged(theirs) {
  const ours = [asSaved, ...wrote].map(look => bare(readSaved(JSON.parse(look))));
  if (theirs === toldOf || ours.includes(theirs)) return;
  toldOf = theirs;
  host.toast('Also saved in another window. Saving here replaces it.', 'info', 8000);
}
async function reread() {
  const { slug } = doc,
    written = writing;
  if (!slug) return;
  await written; // this window's own styles are in the file by then
  const file = await readFile(slug);
  if (doc.slug !== slug || inFlight || writing !== written) return;
  const isBusy = later || mood || isDirty();
  if (!file) {
    if (!isBusy && !SHOW) closeIfGone(slug);
    return;
  }
  const theirs = bare({ ...file.look, lang: S.lang });
  if (!isBusy && theirs !== bare(readSaved(JSON.parse(asSaved)))) return takeUp(slug, file.name, file.look);
  takeIn(file);
  if (SHOW === null && isDirty()) sayChanged(theirs);
}
// What another window changed that isn't this look: the name, and your own styles.
function takeIn({ name, look: { mine } }) {
  if (name !== savedName && doc.name === savedName && document.activeElement !== $('name')) {
    doc.name = savedName = name;
    $('name').textContent = name;
    drawSave();
  }
  takeStyles(mine);
}
function takeStyles(mine) {
  if (JSON.stringify(mine) === shared) return;
  S.mine = mine;
  if (mood) mood.mine = mine;
  haveStyles(mine);
  drawMine();
}
// Only when it really was deleted: a file that can't be read for a moment (the app restarts) is still there.
async function closeIfGone(slug) {
  await readFiles();
  if (doc.slug === slug && !files.some(f => f.slug === slug)) host.ChatPage.close();
}
