// ---- one message: what it says, and the look it has ----
const autoInk = col => (isPale(col) ? '#10131a' : '#ffffff'),
  inkOf = o => (o.ink === 'auto' ? autoInk(o.col) : o.ink),
  // A colour picked for another background, on this one: kept, or dark or light where it could not be read.
  LEAST_RATIO = 3,
  inkOn = (ink, col) => (ink === 'auto' || ratio(rgbOf(ink), col) < LEAST_RATIO ? autoInk(col) : ink),
  toneOf = (l, o) => (o.tone === 'name' ? rgbOf(l.c) : o.tone === 'platform' ? rgbOf(MARKS.p[l.p][0]) : null);
const isPale = c => {
  const [r, g, b] = c.split(' ').map(Number);
  return r * 0.3 + g * 0.59 + b * 0.11 > 150;
};
function dress(el, o, size) {
  el.className =
    (el.id ? 'part ' : '') +
    `chat ${o.bg} fx-${o.fx} i-${o.idle} ${o.up ? 'up ' : ''}${o.move === 'still' ? 'still ' : ''}f-${el.id ? flow() : o.flow === 'ticker' ? 'row' : o.flow} s-${o.side} d-${o.dir}` +
    (o.icons ? '' : ' noicons') +
    (o.badges ? '' : ' nobadges') +
    (o.replies ? '' : ' noreply') +
    (o.face === 'icon' ? ' iconface' : '');
  const v = {
    '--bgc': o.col,
    '--op': o.op,
    '--r': o.r,
    '--ink': inkOf(o),
    '--f': FONTS[o.font][1],
    '--w': o.w,
    '--s': size || o.s,
    '--one': o.one,
    '--hs': o.hs,
    '--gp': o.gpow,
  };
  for (const n in v) el.style.setProperty(n, v[n]);
  [...el.children].forEach(d => dressLine(d, o));
}
// One message: the shared look, plus whatever its platform or kind has of its own.
function dressLine(d, o) {
  const own = ownLook(d.l, o),
    all = { ...o, ...own };
  if ('col' in own && !('tone' in own)) all.tone = 'one';
  const tone = o.bg === 'panel' && !('tone' in own) ? null : toneOf(d.l, all),
    col = tone || all.col,
    tint = !!tone || 'col' in own || 'op' in own || 'r' in own,
    filled = o.bg !== 'none' || tint,
    ownGround = !!tone || 'col' in own;
  [...d.classList].forEach(
    c => /^(names-|fx-|g-|at-|as-|pale|tint|tone|dim)/.test(c) && d.classList.remove(c),
  );
  d.classList.add('names-' + all.names, 'fx-' + all.fx);
  const edge = all[EDGE_INK[all.fx]];
  if (edge) d.classList.add('g-' + all.gmove, edge === 'rainbow' ? 'g-rainbow' : 'g-one');
  if (all.fx === 'bar') d.classList.add('at-' + all.bside);
  if (all.fx === 'tag') d.classList.add('as-' + all.tags);
  if (tint) d.classList.add('tint');
  if (tone) d.classList.add('tone');
  if (filled && isPale(col)) d.classList.add('pale');
  if (d.parentNode === chat && who !== 'all' && !isFor(d.l, who)) d.classList.add('dim');
  const big = d.offsetWidth;
  d.classList.toggle('jumbo', !!o.big && !/row|ticker/.test(o.flow) && !!d.l.is?.includes('emotes'));
  const v = {
    '--bgc': tone || own.col,
    '--op': own.op,
    '--r': own.r,
    '--ink': 'ink' in own ? inkOf({ ink: own.ink, col }) : ownGround ? inkOn(all.ink, col) : undefined,
    '--f': 'font' in own ? FONTS[own.font][1] : undefined,
    '--w': own.w,
    '--z': own.s ? own.s / o.s : undefined,
    '--one': own.one || (ownGround && all.names === 'one' ? inkOn(all.one, col) : undefined),
    '--gc': edge && ({ platform: 'var(--pc)', name: 'var(--nc)', rainbow: '#b18cff' }[edge] || edge),
    '--gp': all.fx === 'none' ? undefined : all.gpow,
    '--ti':
      all.fx === 'tag' && edge !== 'platform' ? autoInk(rgbOf(edge === 'name' ? d.l.c : edge)) : undefined,
    '--tilt': all.fx === 'pop' ? all.tilt : undefined,
    '--sign': all.fx === 'term' ? JSON.stringify(all.sign + ' ') : undefined,
  };
  for (const n in v) v[n] === undefined ? d.style.removeProperty(n) : d.style.setProperty(n, v[n]);
  const z = (d.classList.contains('jumbo') ? 1.7 : 1) * (own.s ? own.s / o.s : 1);
  if (d._z && d._z !== z && big && d.parentNode === chat && !calm) {
    d.style.transformOrigin = '0 100%';
    d.animate([{ scale: d._z / z }, { scale: 1 }], { duration: 360, easing: OUT });
  }
  d._z = z;
}
// Events always count as people you want to see; the rest goes by who may show and what may not.
const RANK = { broadcaster: 3, mod: 3, vip: 2, sub: 1 },
  NEED = { all: 0, subs: 1, vips: 2 };
const allowed = l =>
  (l.via ? !!S.also[`${l.p}:${l.via}`] : !S.off[l.p] && !S.off[`${l.p}:${l.ch || ''}`]) &&
  (l.ev ? !!S.ev[l.ev] : (l.k ? !!S[l.k] : true) && (RANK[l.b] || 0) >= NEED[S.from]) &&
  !S.never.some(w => l.t.toLowerCase().includes(w.toLowerCase()));
// The words, their emotes as pictures. Everything a viewer typed goes in as text, never as HTML.
function wordsIn(l) {
  const pics = l.em,
    out = [];
  let said = '';
  const flush = () => {
    if (said) {
      out.push(document.createTextNode(said));
      said = '';
    }
  };
  const put = word => {
    const url = pics?.get(word);
    if (!url) {
      said += word;
      return;
    }
    flush();
    const img = document.createElement('img');
    img.className = 'emo';
    img.alt = word;
    img.referrerPolicy = 'no-referrer';
    img.decoding = 'async';
    img.onload = () => recentre(img.closest('.ln'));
    img.onerror = () => {
      const d = img.closest('.ln');
      img.failed = true;
      img.replaceWith(word);
      recentre(d);
    };
    img.src = url;
    out.push(img);
  };
  if (!pics) return [document.createTextNode(l.t)];
  for (const word of l.t.split(/(\s+)/))
    if (pics.has(word) || !word.includes(':')) put(word);
    else word.split(/(:[^:\s]+:)/).forEach(put);
  flush();
  return out;
}
// Longer than this, a bubble over a seat would leave the picture.
const LONG_TEXT = 160;
let made = 0;
function lineEl(l) {
  const d = document.createElement('div');
  // Its turn in the row of tilts and idle motions is its own: one leaving must not change the others'.
  d.className = 'ln';
  d.classList.add(made % 2 ? 'even' : 'odd', 'of' + (made++ % 3));
  d.classList.toggle('long', l.t.length > LONG_TEXT);
  d.l = l;
  d.style.setProperty('--nc', l.c);
  d.style.setProperty('--pc', MARKS.p[l.p][0]);
  const badges = [l.b, l.b !== 'sub' && l.is?.includes('sub') && 'sub']
    .filter(Boolean)
    .map(b => `<span class="ic bi" data-t="names">${mark('r', b)}</span>`)
    .join('');
  d.innerHTML = `<i class="gl"></i><i class="tl"></i>${l.re ? `<span class="rp" data-t="replies">↩ ${esc(l.re)}</span>` : ''}<span class="bd"><span class="ic pi" data-t="platforms">${mark('p', l.p)}</span>${badges}<span class="nm" data-t="names">${esc(l.u)}</span>${l.amt ? `<span class="amt">${esc(l.amt)}</span>` : ''}<span class="tx" data-t="${l.k || 'text'}"></span></span><i class="sh"></i>`;
  d.querySelector('.tx').append(...wordsIn(l));
  return d;
}
