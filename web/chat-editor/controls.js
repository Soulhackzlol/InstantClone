// ---- what the panels are made of ----
const tile = (set, inner, label, css = '') =>
  `<button class="tile" data-set='${JSON.stringify(set)}' style="${css}">${inner}${label ? `<span>${label}</span>` : ''}</button>`;
const tiles = (n, a) => `<div class="tiles" style="--n:${n}">${a.join('')}</div>`,
  field = (l, x) => `<div class="f" data-f="${l}"><div class="l">${l}</div>${x}</div>`;
const slide = (key, l, a, b, st = 1) =>
  `<div class="f"><label for="r-${key}">${l}${l.includes('data-out') ? '' : `<span data-num="${key}"></span>`}</label><input id="r-${key}" type="range" data-key="${key}" min="${a}" max="${b}" step="${st}"></div>`;
const swatches = (key, list, auto = '') =>
  `<div class="sw">${auto}${list.map(c => `<button data-set='${JSON.stringify({ [key]: c })}' style="background:${hexOf(c)}" aria-label="${hexOf(c)}"></button>`).join('')}<label title="Any color"><input type="color" data-color="${key}" aria-label="Any color"></label></div>`;
const flip = (key, l, s) =>
  `<div class="row"><span>${l}${s ? `<small>${s}</small>` : ''}</span><button class="flip" role="switch" data-flip="${key}" aria-label="${l}"></button></div>`;
const demo = (...rows) => `<div class="mini">${rows.map(r => `<div>${r}</div>`).join('')}</div>`,
  N = (c, n, t) => `<b style="color:${c}">${n}</b> <i>${t}</i>`;
const WHO = {
  all: ['Everyone'],
  ...Object.fromEntries(PLATS.map(([p, n]) => [p, [n, 'Platform', mark('p', p)]])),
  broadcaster: ['You', 'People', mark('r', 'broadcaster')],
  mod: ['Mods', 'People', mark('r', 'mod')],
  vip: ['VIPs', 'People', mark('r', 'vip')],
  sub: ['Subs', 'People', mark('r', 'sub')],
  first: ['New here', 'People', I('user-plus')],
  reply: ['Replies', 'Messages', I('arrow-back-up')],
  mention: ['Mentions you', 'Messages', I('at')],
  emotes: ['Only emotes', 'Messages', I('mood-smile')],
  cmds: ['Commands', 'Messages', I('terminal-2')],
  bots: ['Bots', 'Messages', I('robot')],
  subev: ['New subs', 'Events', I('star')],
  gift: ['Gifts', 'Events', I('gift')],
  paid: ['Cheers', 'Events', I('diamond')],
  raid: ['Raids', 'Events', I('swords')],
  points: ['Channel points', 'Events', I('target')],
  follow: ['Follows', 'Events', I('heart')],
};
const EVENTS = {
  subev: ['New subs', 'star', ['twitch', 'kick', 'youtube', 'tiktok']],
  gift: ['Gifts', 'gift', ['twitch', 'kick', 'youtube', 'tiktok']],
  paid: ['Cheers, Super Chats', 'diamond', ['twitch', 'youtube']],
  raid: ['Raids and hosts', 'swords', ['twitch', 'kick']],
  points: ['Channel points', 'target', ['twitch', 'kick']],
  follow: ['Follows', 'heart', ['twitch', 'tiktok']],
};
let ctx = [];
const canPick = w =>
  w === 'all' ||
  (MARKS.p[w] ? !S.off[w] : w === 'bots' || w === 'cmds' ? !!S[w] : EVENTS[w] ? !!S.ev[w] : true);
const chip = w =>
  `<button data-who="${w}" class="${who === w ? 'on' : ''}${S.only[w] ? ' has' : ''}">${WHO[w][2] || ''}<span>${WHO[w][0]}</span></button>`;
const picker = () => {
  const set = (g, l) => (l.length ? field(g, `<div class="who grid">${l.map(chip).join('')}</div>`) : '');
  return (
    `<div class="who grid all">${chip('all')}</div>` +
    (Object.keys(S.only).length > 1 ? '<button class="btn wide" data-order>Who comes first</button>' : '') +
    set('The message you clicked', ctx.filter(canPick)) +
    ['Platform', 'People', 'Messages', 'Events']
      .map(g =>
        set(
          g,
          Object.keys(WHO).filter(w => WHO[w][1] === g && canPick(w) && !ctx.includes(w)),
        ),
      )
      .join('')
  );
};
const ROW = {
    self: ['Their own look', I('user')],
    events: ['Events', I('confetti')],
    platform: ['Platforms', I('broadcast')],
  },
  rowName = r => (ROW[r] || WHO[r])[0],
  hasLook = r => (r === 'self' ? viewersStyle() : inRow(r).some(w => S.only[w]));
const rowsNow = () => S.order.filter(r => hasLook(r) || WHO[r]?.[1] === 'People');
const orderList = () =>
  `<p class="hint first">When someone is two things, the higher one wins. What it doesn't set comes from the next.</p><div class="ords">${rowsNow()
    .map(r => {
      const w = inRow(r).find(w => S.only[w]),
        o = { ...S, ...S.only[w] };
      return `<div class="ord" data-row="${r}"><button class="grip" aria-label="Move ${rowName(r)}, use the arrow keys">${I('grip-vertical')}</button>${(ROW[r] || [0, WHO[r]?.[2]])[1]}<b>${rowName(r)}</b>${w ? `<span class="gets" style="background:rgb(${o.col}/${Math.max(o.op, 0.5)});color:${inkOf(o)};border-radius:${Math.min(o.r / 2, 10)}px">own look</span>` : `<span class="gets none">${r === 'self' ? 'they choose' : 'no own look'}</span>`}</div>`;
    })
    .join(
      '',
    )}</div>${S.order.join() === ORDER.join() ? '' : '<button class="btn wide" data-default>Back to default</button>'}`;
// Puts a row where another one is; rows that are not on screen keep their place around them.
function moveRow(r, to) {
  const rows = rowsNow(),
    from = rows.indexOf(r);
  to = Math.max(0, Math.min(rows.length - 1, to));
  if (to === from) return false;
  const order = S.order.filter(x => x !== r);
  order.splice(order.indexOf(rows[to]) + (to > from ? 1 : 0), 0, r);
  change({ order });
  redraw();
  return true;
}
pop.addEventListener('pointerdown', e => {
  const row = e.target.closest('.ord'),
    grip = e.target.closest('.grip');
  if (!row || e.button || (e.pointerType !== 'mouse' && !grip)) return;
  e.preventDefault();
  grip?.focus({ preventScroll: true });
  const all = [...row.parentNode.children],
    from = all.indexOf(row),
    h = all.length > 1 ? all[1].offsetTop - all[0].offsetTop : 40,
    y0 = e.clientY;
  let to = from;
  row.setPointerCapture(e.pointerId);
  row.classList.add('held');
  const move = e => {
    const dy = Math.max(-from * h - 8, Math.min((all.length - 1 - from) * h + 8, e.clientY - y0));
    row.style.translate = `0 ${dy}px`;
    to = Math.max(0, Math.min(all.length - 1, from + Math.round(dy / h)));
    all.forEach((x, i) => {
      if (x !== row) x.style.translate = `0 ${i > from && i <= to ? -h : i < from && i >= to ? h : 0}px`;
    });
  };
  const up = e => {
    row.removeEventListener('pointermove', move);
    row.removeEventListener('pointerup', up);
    row.removeEventListener('pointercancel', up);
    if (e.type === 'pointercancel') to = from;
    row.classList.remove('held');
    all.forEach((x, i) => {
      if (x !== row && to === from) x.style.translate = '';
    });
    row.style.translate = `0 ${(to - from) * h}px`;
    setTimeout(
      () => {
        if (row.isConnected) moveRow(row.dataset.row, to) || (row.style.translate = '');
      },
      calm ? 0 : 190,
    );
  };
  row.addEventListener('pointermove', move);
  row.addEventListener('pointerup', up);
  row.addEventListener('pointercancel', up);
});
pop.addEventListener('keydown', e => {
  const g = e.target.closest?.('.grip'),
    by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
  if (!g || !by) return;
  e.preventDefault();
  e.stopPropagation();
  const r = g.parentNode.dataset.row;
  if (moveRow(r, rowsNow().indexOf(r) + by)) pop.querySelector(`[data-row="${r}"] .grip`).focus();
});
