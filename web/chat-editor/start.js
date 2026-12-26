// ---- start ----
const LEAST = 415, // the picture and what is under it, in a very short window: then the page scrolls
  TRAY = 46,
  BETWEEN = 16,
  RAIL = 44; // the menu in a narrow window, and the styles tucked away
// The picture is the largest that fits, and the styles (or the builder) get the width it leaves. On a phone the page
// scrolls under the picture instead.
function fitPage() {
  if (!work.clientWidth || NARROW.matches) return;
  const tall = Math.max(LEAST, innerHeight - work.getBoundingClientRect().top - scrollY - 18),
    menuWide = making ? 0 : (innerWidth <= 1000 ? RAIL : 128) + BETWEEN,
    spare = work.clientWidth - menuWide - BETWEEN - ((tall - TRAY) * 16) / 9,
    [least, most] = making ? [innerWidth <= 1100 ? 320 : 380, 460] : tucked ? [RAIL, RAIL] : [innerWidth <= 1000 ? 150 : 172, 520];
  document.body.classList.toggle('snug', tall < 550);
  work.style.setProperty('--tall', tall + 'px');
  work.style.setProperty('--strip', Math.max(least, Math.min(most, spare)) + 'px');
}
const back = () => host.ChatPage.close();
$('back').onclick = back;
// Making one has a Back of its own, a question at a time: this one gives up.
function nameBack() {
  $('back').innerHTML = making && stepAt < STEPS.length ? `<span>${tr('Cancel')}</span>` : I('chevron-down') + `<span>${tr('Back')}</span>`;
}
$('url').onclick = copyUrl;
$('undo').onclick = () => step(-1);
$('redo').onclick = () => step(1);
$('name').addEventListener('blur', rename);
$('name').addEventListener('keydown', e => {
  if (e.key === 'Escape') $('name').textContent = doc.name;
  if (e.key !== 'Enter' && e.key !== 'Escape') return;
  e.preventDefault();
  $('name').blur();
});
$('save').onclick = save;
$('obs').onclick = async () => {
  if (!isDirty() || (await save())) host.Integrations.addOverlayToObs($('obs'), doc.slug, doc.name);
};
addEventListener('keydown', e => {
  const typing = e.target.isContentEditable || e.target.matches?.('input[id=ban]'),
    key = e.key.toLowerCase();
  if ((e.ctrlKey || e.metaKey) && key === 's') {
    e.preventDefault();
    if (typing) e.target.blur(); // a name being typed is part of it
    if (isDirty() && !inFlight) save();
    return;
  }
  if (typing && e.key !== 'Escape') return;
  if ((e.ctrlKey || e.metaKey) && (key === 'z' || key === 'y')) {
    e.preventDefault();
    step(key === 'y' || e.shiftKey ? 1 : -1);
  } else if (e.key === 'Escape') {
    if (e.target.isContentEditable) return;
    if (picking) shut();
    else if (open && !making) closePop();
    else back();
  }
});
$('undo').innerHTML = I('arrow-back-up');
$('redo').innerHTML = I('arrow-forward-up');
nameBack();
$('spot').append(document.createElement('b'));
$('tip').textContent = tr('Click anything to change it');
setScene(['alpha', 'gray', 'cream'].find(v => v === localStorage.getItem(SCENE_KEY)) || 'alpha');
showPick({ p: 'twitch', u: 'mirelle', c: '#6fd3c9', t: said('Chat, that is a new personal best'), is: [], can: [] });
showPoll(VOTE);
menu();
sync();
LINES.forEach(l => {
  const d = lineEl(l);
  d.wait = !!l.q;
  chat.append(d);
});
new ResizeObserver(() => stage.clientWidth && fit()).observe(stage);
addEventListener('resize', fitPage);
NARROW.addEventListener('change', fitPage);
const follow = new ResizeObserver(() => stage.clientWidth && boxes());
['chat', 'feature', 'vote'].forEach(id => follow.observe($(id)));
render();
fit();
addEventListener('beforeunload', e => SHOW === null && (isDirty() || (draft && at > 0)) && e.preventDefault());
document.addEventListener('visibilitychange', () => document.hidden || wake());
// Playing by itself: one overlay (the Overlay tab's preview), or a few styles in turn when there is none yet.
const PARADE = ['Bubbles', 'Neon', 'Liquid', 'Panel', 'Sticker', 'Thread', 'Platforms'],
  PARADE_MS = 5200;
function parade() {
  takeUp('', '', readSaved({}));
  if (calm) return;
  let n = 0;
  setInterval(() => isShown() && useStyle(PARADE[++n % PARADE.length]), PARADE_MS);
}
async function begin() {
  await readFiles();
  const slug = ask.get('open') || SHOW;
  if (slug && !(await openFile(slug))) {
    if (SHOW) return;
    host.toast('Could not open that overlay', 'err');
    host.ChatPage.close();
    return;
  }
  if (!slug) await (SHOW === '' ? parade() : startMaking());
  else if (SHOW === null) draft = false;
  document.body.classList.add('ready');
  fitPage();
  if (SHOW === null) readAutos();
}
begin();
if (SHOW !== null) addEventListener('message', e => e.source === host && e.data?.__ic_reread && reread());
// What the dashboard asks of it (dashboard/overlays/chat-page.js).
async function mayLeave() {
  if (later) record();
  if (draft && at > 0)
    return host.askFirst({ title: 'Leave without making it?', text: 'What you picked is lost.', yes: 'Leave' });
  if (!isDirty()) return true;
  const said = await host.askFirst({
    title: 'Save your changes?',
    text: `${doc.name} has changes that are not saved yet.`,
    yes: 'Save',
    other: 'Leave without saving',
    danger: false,
  });
  return said === 'other' || (said && save());
}
window.ChatEditor = { wake, reread, mayLeave, isDirty, slug: () => doc.slug };
