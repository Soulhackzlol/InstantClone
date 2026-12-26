// ---- a whole look by its name: a style, one of your own, or a surprise ----
// A style only turns the chat into a ticker (or back into a list) when the shape was not picked by hand.
const styleLook = n => {
  const o = lookOf(n);
  if (!STYLES[n].flow && S.handmade) for (const x of ['flow', 'side', 'dir', 'run']) delete o[x];
  return o;
};
const styleFor = n =>
  n.startsWith('mine')
    ? copy((S.mine.find(m => 'mine' + m.id === n) || {}).look || lookOf('Bubbles'))
    : styleLook(n);
function randomLook() {
  const any = a => a[(Math.random() * a.length) | 0],
    names = Object.keys(STYLES).filter(n => n !== S.base && n !== 'Platforms' && n !== 'VIP'),
    n = any(names),
    o = styleLook(n),
    dark = any([1, 1, 0]);
  if (o.fx !== 'term') {
    o.font = any([0, 1, 1, 2, 4, 5]);
    if (o.bg === 'liquid') o.tone = any(['name', 'name', 'platform', 'one']);
    if (o.bg !== 'none') {
      o.col = dark
        ? any(['12 15 20', '58 28 96', '14 66 92', '120 28 52', '20 44 34'])
        : any(['255 255 255', '255 241 222', '226 240 255']);
      o.ink = o.bg === 'liquid' ? 'auto' : dark ? any(['#ffffff', '#ffe08a', '#8fe3ff']) : '#15171d';
      o.r = any([4, 12, 18, 30]);
      o.op = dark ? any([0.72, 0.85]) : 0.96;
      if (o.bg !== 'liquid') o.names = dark ? any(['own', 'platform']) : 'one';
      o.one = any(['#c2553a', '#5b3fd6', '#0f7c8f']);
    }
  }
  const noDust = o => Object.keys(o).filter(n => n !== 'dust');
  o.comes = any(noDust(COMES));
  o.reveal = any(Object.keys(REVEALS));
  o.goes = any(noDust(GOES));
  o.only = any([{}, {}, lookOf('Platforms').only]);
  o.flook = any(['match', 'match', ...Object.keys(FEATS)]);
  o.vlook = any(['match', 'match', ...Object.keys(VOTES)]);
  o.fcol = any(['#6fd3c9', '#ffd166', '#ff7aa8', '#a970ff', '#7dffa1']);
  o.vcol = any(['#3c86a8', '#a8436f', '#6a4fd0', '#2f8f5b', '#c2703a']);
  return { ...o, ...MOVES[S.move || 'auto'][1], style: 'mix', base: n };
}
// The name can be one a viewer typed: any case, and maybe no style at all.
function momentLook(name) {
  const is = known => known.toLowerCase() === name.trim().toLowerCase();
  if (is('Surprise me')) return randomLook();
  const n = S.mine.some(m => 'mine' + m.id === name) ? name : Object.keys(STYLES).find(is);
  return n ? { ...styleFor(n), ...MOVES[S.move || 'auto'][1] } : null;
}
