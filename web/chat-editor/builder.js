// ---- making a new one: a few questions, each answered on the picture ----
// Its answers are the editor's own settings, so all of it can be changed later. Nothing is written until the end.
const STEPS = [
  ['style', 'Pick a style', 'Click a few. You can change every detail later.'],
  ['spot', 'Where does it go?', 'Pick a place, or drag it on the picture.'],
  ['shown', 'What shows?', 'Your chats, and what else you want on stream.'],
  ['moves', 'How does it move?', 'Point at one to see it play.'],
];
let stepAt = 0; // STEPS.length: made
// Where a chat goes: its shape, and the places of what is on the picture with it.
const SPOTS = {
  left: ['Left side', { flow: 'up', side: 'left' }, { chat: [70, 250, 620, 1], feature: [790, 850, 0, 1], vote: [1440, 80, 0, 1] }],
  right: ['Right side', { flow: 'up', side: 'right' }, { chat: [1230, 250, 620, 1], feature: [560, 850, 0, 1], vote: [70, 80, 0, 1] }],
  top: ['Top corner', { flow: 'down', side: 'left' }, { chat: [70, 70, 620, 1], feature: [790, 850, 0, 1], vote: [1440, 80, 0, 1] }],
  ticker: ['Along the bottom', { flow: 'ticker' }, { wide: [60, 262, 1800, 1] }],
  one: ['One at a time', { flow: 'one', side: 'middle' }, { wide: [60, 262, 1800, 1] }],
  seats: ['Seats', { flow: 'seats', side: 'middle' }, { seats: [210, 262, 1500, 1] }],
};
function spotNow() {
  if (S.flow === 'down') return 'top';
  if (S.flow !== 'up' && S.flow !== 'thread') return S.flow;
  return S.pos.chat[0] + S.pos.chat[2] / 2 > 960 ? 'right' : 'left';
}
const BIG_EVENTS = ['subev', 'gift', 'paid', 'raid'],
  eventsOn = () => BIG_EVENTS.some(w => S.ev[w]);
Object.assign(PANELS, {
  spot: [
    'Where does it go?',
    () =>
      tiles(
        3,
        Object.entries(SPOTS).map(
          ([v, [l]]) =>
            `<button class="tile" data-spot="${v}"><span class="scr s-${v}"><i></i><i></i><i></i></span><span>${l}</span></button>`,
        ),
      ) +
      slide('s', 'Size', 18, 64) +
      (/up|down|row|thread/.test(S.flow) ? slide('max', 'How many at once<span data-out="max"></span>', 1, 15) : '') +
      (S.flow === 'seats' ? slide('max', 'How many people<span data-out="max"></span>', 2, 10) : '') +
      (S.flow === 'ticker' ? slide('run', 'Slow to fast', 40, 260, 10) : ''),
  ],
  shown: [
    'What shows?',
    () =>
      platformTiles() +
      ownRows() +
      extraRows() +
      `<div class="row"><span>Subs, gifts, cheers and raids</span><button class="flip${eventsOn() ? ' on' : ''}" role="switch" data-evs aria-checked="${eventsOn()}" aria-label="Subs, gifts, cheers and raids"></button></div>` +
      flip('on.feature', 'A message you pick, shown big', 'Tap it in your chat dock or phone deck.') +
      flip('on.vote', 'Chat votes', 'Only while one is running.') +
      flip('bots', 'Bots') +
      flip('cmds', 'Commands') +
      field('When a mod deletes a message', deletedTiles()),
  ],
  moves: ['How does it move?', () => moveDial() + field('How the text appears', moTiles('text'))],
});
pop.addEventListener('click', e => {
  const b = e.target.closest('[data-spot],[data-evs]');
  if (!b) return;
  if (b.dataset.spot) {
    const [, shape, pos] = SPOTS[b.dataset.spot],
      flow = S.flow === 'thread' && shape.flow === 'up' ? 'thread' : shape.flow; // answers under what they answer stay so
    change({ ...shape, flow, pos: { ...S.pos, ...pos } });
    redraw();
    wave();
    return;
  }
  const on = eventsOn() ? 0 : 1;
  change({ ev: { ...S.ev, ...Object.fromEntries(BIG_EVENTS.map(w => [w, on])) } });
  redraw();
  if (on) arrive('in', l => l.ev === 'raid');
});
// The page turns from one shape into another, where the browser can.
const turn = redo => (calm || !document.startViewTransition ? redo() : document.startViewTransition(redo));
$('dots').innerHTML = STEPS.map(([, title], i) => `<button data-step="${i}" title="${title}" aria-label="${title}"></button>`).join('');
function toStep(n) {
  const back = n < stepAt,
    [id, title, hint] = STEPS[n];
  stepAt = n;
  endMood();
  // A style of yours made for the right goes there: the tiles show where it is.
  if (id !== 'style' && S.side === 'right' && spotNow() === 'left') change({ pos: { ...S.pos, ...SPOTS.right[2] } });
  $('mtitle').textContent = tr(title);
  $('mhint').textContent = tr(hint);
  $('dots')
    .querySelectorAll('button')
    .forEach((b, i) => {
      b.classList.toggle('on', i <= n);
      i === n ? b.setAttribute('aria-current', 'step') : b.removeAttribute('aria-current');
    });
  $('mback').style.visibility = n ? '' : 'hidden';
  $('mnext').textContent = tr(n === STEPS.length - 1 ? 'Create it' : 'Next');
  $('gallery').hidden = id !== 'style';
  $('mbody').scrollTop = 0;
  if (id === 'style') {
    open = null;
    pop.classList.remove('on');
    pop.replaceChildren();
    sync();
  } else openPop(id, true);
  if (!calm)
    for (const el of [$('mtitle'), $('mhint'), $('mbody')])
      el.animate([{ opacity: 0, translate: `${back ? -18 : 18}px 0` }, {}], { duration: 320, easing: OUT });
  $('mtitle').focus({ preventScroll: true });
}
// Your own styles, which every chat overlay has: from any of the others, null when there is none.
async function stylesSoFar() {
  for (const f of chats()) {
    const file = await readFile(f.slug);
    if (file) return file.look.mine;
  }
  return null;
}
async function startMaking() {
  takeUp('', freeName(tr('My chat')), { ...readSaved({}), mine: (await stylesSoFar()) || [] });
  making = true;
  document.body.classList.add('making');
  $('mbody').append($('gallery'), pop);
  $('styles').inert = false;
  toStep(0);
  nameBack();
}
async function make() {
  $('mnext').disabled = true;
  const ok = await save();
  $('mnext').disabled = false;
  if (!ok) return; // said by the save
  draft = false;
  drawSave();
  stepAt = STEPS.length;
  open = null;
  await readAutos();
  document.body.classList.add('made');
  $('gallery').hidden = true;
  pop.classList.remove('on');
  $('mtitle').textContent = tr('Your chat overlay is ready');
  $('mbody').insertAdjacentHTML(
    'beforeend',
    `<div class="mdone"><button class="btn main" data-end="obs">Add to OBS</button><button class="btn" data-end="chats">Connect your chats</button><button class="btn" data-end="edit">Change the details</button><button class="btn" data-end="list">Done</button></div>`,
  );
  sayNext();
  nameBack();
  if (!calm)
    [$('mtitle'), $('mhint'), ...$('mbody').querySelectorAll('.mdone > *')].forEach((el, i) =>
      el.animate([{ opacity: 0, translate: '0 14px' }, {}], { duration: 420, delay: i * 60, easing: OUT, fill: 'backwards' }),
    );
  wave();
  if (S.on.vote) win();
  $('mtitle').focus({ preventScroll: true });
}
// What is left to do with the new one, also once back from connecting a chat.
function sayNext() {
  const chats = $('mbody').querySelector('[data-end="chats"]');
  if (!chats) return;
  chats.hidden = !chatsRead || chatsRead.length > 0;
  $('mhint').textContent = tr(
    chats.hidden
      ? 'Add it to OBS once. What you save later shows there by itself.'
      : 'Add it to OBS, and connect your chats: it stays empty on stream until then.',
  );
}
// From here on it is any other overlay, in the editor.
function stopMaking() {
  turn(() => {
    making = false;
    document.body.classList.remove('making', 'made');
    $('mbody').querySelector('.mdone')?.remove();
    document.querySelector('.strip').prepend($('gallery'));
    $('gallery').hidden = false;
    pop.classList.remove('on');
    pop.replaceChildren();
    work.append(pop);
    drawTucked();
    menu();
    fitPage();
    fit();
  });
}
// The picture can still be moved on the last page, which has no Save: its buttons keep that.
$('mbody').addEventListener('click', async e => {
  const end = e.target.closest('[data-end]');
  if (!end) return;
  if (/obs|list/.test(end.dataset.end) && isDirty() && !(await save())) return;
  if (end.dataset.end === 'obs') host.Integrations.addOverlayToObs(end, doc.slug, doc.name);
  if (end.dataset.end === 'chats') connectChats();
  if (end.dataset.end === 'edit') stopMaking();
  if (end.dataset.end === 'list') host.ChatPage.close();
});
$('mback').onclick = () => toStep(stepAt - 1);
$('mnext').onclick = () => (stepAt < STEPS.length - 1 ? toStep(stepAt + 1) : make());
$('dots').addEventListener('click', e => {
  const b = e.target.closest('[data-step]');
  if (b && stepAt < STEPS.length) toStep(+b.dataset.step);
});
