// ---- nothing pops: what goes fades on top while the new one comes in ----
let fresh = false;
function ghost(e, ms = 240) {
  if (calm || e.classList.contains('out')) return;
  document.querySelectorAll(`.ghost[data-of=${e.id}]`).forEach((g, i, l) => i < l.length - 1 && g.remove());
  const g = e.cloneNode(true),
    live = e.children;
  [...g.children].forEach((c, i) => {
    const o = live[i];
    if (o._tick) c.style.translate = getComputedStyle(o).translate;
    if (o.hidden || o.going) c.dataset.drop = 1;
    // One still coming in fades from where it is, words and all.
    const now = [o, ...o.querySelectorAll('.w,.c')],
      copy = [c, ...c.querySelectorAll('.w,.c')];
    now.forEach((x, n) => {
      if (!x.getAnimations().some(a => !isStyled(a))) return;
      const { opacity, transform } = getComputedStyle(x);
      Object.assign(copy[n].style, { opacity, transform });
    });
  });
  if (e === chat) g.querySelectorAll('[data-drop]').forEach(c => c.remove());
  g.dataset.of = e.id;
  g.removeAttribute('id');
  g.querySelectorAll('[id]').forEach(x => x.removeAttribute('id'));
  g.classList.add('ghost');
  g.inert = true;
  e.before(g);
  g.animate([{ opacity: getComputedStyle(e).opacity }, { opacity: 0 }], {
    duration: ms,
    easing: 'ease-out',
    fill: 'forwards',
  }).finished.then(
    () => g.remove(),
    () => g.remove(),
  );
}
const ghostCard = (id, next) => {
  if (calm || !S.on[id] || !next.on[id] || cardKey(S, id) === cardKey(next, id)) return;
  ghost($(id));
  $(id).animate([{ opacity: 0 }, {}], { duration: 260, easing: 'ease-out' });
};
function ghostChat() {
  if (fresh || calm) return;
  fresh = true;
  queueMicrotask(() => (fresh = false));
  ghost(chat);
  // Words that wrap elsewhere do so under the fade, not halfway through a growing edge.
  chat.style.setProperty('--room', '0s');
  clearTimeout(ghostChat.t);
  ghostChat.t = setTimeout(() => chat.style.removeProperty('--room'), 260);
  if (!chat.getAnimations().some(a => a.id === 'back'))
    chat.animate([{ opacity: 0 }, {}], { duration: 260, easing: 'ease-out', id: 'back' });
}
const cardKey = (o, id) =>
  JSON.stringify([
    o[id === 'vote' ? 'vlook' : 'flook'],
    o[id === 'vote' ? 'vcol' : 'fcol'],
    o.bg === 'none',
    o.col,
    o.ink,
    o.font,
    o.fx,
    o.on[id],
    o.pos[id],
    o.flow,
  ]);
const CARDS = ['feature', 'vote'],
  ghostAll = next => {
    ghostChat();
    CARDS.forEach(id => ghostCard(id, next));
  };
