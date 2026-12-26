// ---- Integrations: when the overlay changes by itself ----
// This page draws how things look. What sets them off is an integration, made and edited in the Integrations tab: here
// are the ones that touch this overlay, to try, switch or open.
const host = parent;
let autos = null, // the ones that touch this overlay, null until read
  chatsRead = null, // the platforms whose chat InstantClone reads, null until read
  ownRead = [], // your own channels
  extrasRead = []; // the chats added on the side
const RECIPES = [
  ['viewer_looks', 'user', 'Viewers style their own messages', 'They type !me pink glow in your chat'],
  ['chat_party', 'confetti', 'Raid party in chat', 'A surprise look and raining emoji when someone raids you'],
  ['chat_vote', 'chart-bar', 'Chat vote', 'Type !vote Who next? Jett, Reyna in your chat to start one'],
];
const stepsOf = list => (list || []).flatMap(s => [s, ...stepsOf(s.then), ...stepsOf(s.else)]);
const touches = s =>
  s.enabled !== false && (s.type === 'vote' || (s.type === 'chat_look' && [doc.slug, ''].includes(s.params.overlay || '')));
async function readAutos() {
  const now = await host.Integrations.forChat();
  if (!now) return; // the app is closed, and the dashboard says so
  chatsRead = now.chats;
  ownRead = now.own;
  extrasRead = now.extras;
  $('connect').hidden = chatsRead.length > 0;
  sayNext();
  autos = now.integrations
    .map(i => ({ ...i, steps: (i.handlers || []).flatMap(h => stepsOf(h.steps)).filter(touches) }))
    .filter(i => i.steps.length);
  if (['auto', 'platforms', 'shown', 'deleted'].includes(open) || picking === 'order') redraw();
}
// Whether viewers can pick the look of their own messages here.
const viewersStyle = () =>
  !!autos?.some(i => i.enabled && i.steps.some(s => s.type === 'chat_look' && s.params.action === 'viewer'));
const DOES = {
  look: s => (s.params.look === 'Surprise me' ? 'A surprise look' : 'Another look'),
  emoji: () => 'Emoji on stream',
  viewer: () => 'Viewers style their messages',
  back: () => 'Back to its own look',
};
// A vote says what to type: nothing else in here starts one.
const voteStart = i => {
  const t = (i.handlers || []).find(h => stepsOf(h.steps).some(s => s.type === 'vote'))?.trigger;
  return t?.type === 'chat_command' ? `Type ${esc(t.command)} Who next? Jett, Reyna` : 'A chat vote';
};
const doesWhat = i => [
  ...new Set(i.steps.map(s => (s.type === 'vote' ? voteStart(i) : (DOES[s.params.action] || DOES.look)(s)))),
];
const autoRow = i =>
  `<div class="ev auto${i.enabled ? ' on' : ''}" data-row="${esc(i.id)}"><button class="gt" data-open="${esc(i.id)}" title="Open in Integrations"><b translate="no">${esc(i.name)}</b>${doesWhat(i)
    .map(t => `<small>${t}</small>`)
    .join('')}${i.needs ? `<small class="needs">${i.needs}</small>` : ''}</button><button class="btn sm" data-play="${esc(i.id)}">Try</button><button class="flip${i.enabled ? ' on' : ''}" role="switch" data-live="${esc(i.id)}" aria-checked="${!!i.enabled}" aria-label="${esc(i.name)}"></button></div>`;
const recipeRow = ([preset, icon, name, hint]) =>
  `<div class="ev"><span class="gi">${I(icon)}</span><span class="gt">${name}<small>${hint}</small></span><button class="btn sm" data-add="${preset}">Add</button></div>`;
function autoList() {
  if (!autos) return '<p class="hint first">Reading your integrations…</p>';
  const more = RECIPES.filter(r => !autos.some(i => i.preset === r[0]));
  return (
    '<p class="hint first">Change the look, throw emoji or start a vote when something happens on stream.</p>' +
    (autos.length ? `<div class="evs">${autos.map(autoRow).join('')}</div>` : '') +
    (more.length ? field(autos.length ? 'More to add' : 'Ready to add', `<div class="evs">${more.map(recipeRow).join('')}</div>`) : '') +
    '<button class="btn wide" data-add="">Make your own in Integrations</button>'
  );
}
// One of them, played on the sample chat.
const TRY_MS = 7000;
function playAuto(i) {
  for (const s of i.steps) {
    if (s.type === 'vote') {
      if (S.on.vote) replay('vote');
      else openPop('vote');
      continue;
    }
    const { action, look, emoji, how, can } = s.params;
    if (action === 'back') endMood();
    else if (action === 'viewer') styleSample((can || '').split(','));
    else if (action === 'emoji')
      react(!emoji || emoji.includes('{') ? '🎉' : emoji, { x: 260 + Math.random() * 1200, y: 940 }, how || 'float');
    else {
      const worn = momentLook(look || 'Surprise me');
      if (worn) startMood(worn, TRY_MS);
    }
  }
}
// The newest sample message, in a look its viewer could have typed.
function styleSample(can) {
  const d = visible()
    .filter(d => !d.l.ev && !d.l.k && !d.going)
    .pop();
  if (!d) return;
  const wear = look => {
    Object.assign(d.l, { look, can: look ? can : [] });
    dressLine(d, S);
    boxes();
    if (!calm) d.animate([{ scale: 1 }, { scale: 1.05 }, { scale: 1 }], { duration: 420, easing: OUT });
  };
  wear('pink round glow float');
  setTimeout(() => wear(''), TRY_MS);
}
// Opened in the Integrations tab; closing it comes back here.
const visit = what => host.Integrations.fromChatPage(what);
const connectChats = () => visit(host.Integrations.chats());
$('connect').onclick = connectChats;
pop.addEventListener('click', async e => {
  if (e.target.closest('[data-chats]')) return connectChats();
  if (e.target.closest('[data-goto]')) return openPop('auto', true);
  const b = e.target.closest('[data-play],[data-open],[data-live],[data-add]');
  if (!b) return;
  const { play, open: opens, live, add } = b.dataset;
  if (play) playAuto(autos.find(i => i.id === play));
  else if (live) {
    await host.Integrations.toggle(live);
    readAutos();
  } else if (opens) {
    host.showTab('integrations');
    visit(host.Integrations.open(opens));
  } else if (add) visit(host.Integrations.addPreset(add));
  else host.showTab('integrations');
});
