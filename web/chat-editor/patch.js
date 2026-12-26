// ---- a panel drawn again changes only what differs ----
// The same block of settings, turned into its new self: what stays stays, what is new opens up, what goes closes.
const KEYS =
  'data-set data-flip data-seg data-ev data-own data-who data-plat data-chan data-also data-each data-key data-never data-row data-id data-v data-move data-mine data-f data-open data-play data-add data-live data-chats data-spot data-evs for id'.split(
    ' ',
  );
const sig = n =>
  n.nodeType !== 1
    ? '#' + n.nodeType
    : n.tagName +
      KEYS.map(a => n.getAttribute(a) || '').join('|') +
      ([...n.classList].find(c => !/^(on|has|some)$/.test(c)) || '') +
      (n.classList.contains('f') ? n.querySelector('input[id]')?.id || '' : '');
const SHUT = {
  height: '0px',
  marginTop: '0px',
  marginBottom: '0px',
  paddingTop: '0px',
  paddingBottom: '0px',
  opacity: 0,
};
function openUp(n) {
  if (calm || n.nodeType !== 1 || !n.offsetWidth) return;
  if (n.offsetWidth < n.parentNode.clientWidth * 0.6) {
    n.animate([{ scale: 0.5, opacity: 0 }, {}], { duration: 300, easing: OUT });
    return;
  }
  n.animate(
    [
      { ...SHUT, overflow: 'clip' },
      { height: n.offsetHeight + 'px', overflow: 'clip' },
    ],
    { duration: 320, easing: OUT },
  );
}
function shutDown(n) {
  if (calm || n.nodeType !== 1 || !n.offsetWidth) {
    n.remove();
    return;
  }
  n.leaving = true;
  n.inert = true;
  for (const e of [n, ...n.querySelectorAll('[id],[data-set],[data-seg]')])
    for (const a of ['id', 'data-set', 'data-seg', 'data-key']) e.removeAttribute(a);
  (n.offsetWidth < n.parentNode.clientWidth * 0.6
    ? n.animate([{}, { scale: 0.5, opacity: 0 }], { duration: 160, easing: 'ease-in', fill: 'forwards' })
    : n.animate(
        [
          { height: n.offsetHeight + 'px', overflow: 'clip' },
          { ...SHUT, overflow: 'clip' },
        ],
        { duration: 260, easing: 'ease', fill: 'forwards' },
      )
  ).finished.then(
    () => n.remove(),
    () => n.remove(),
  );
}
function patch(a, b) {
  const old = [...a.childNodes].filter(n => !n.leaving),
    used = new Set(),
    added = [],
    want = [...b.childNodes].map(n => {
      const s = sig(n),
        m = old.find(o => !used.has(o) && sig(o) === s);
      if (m) used.add(m);
      return [n, m];
    });
  // What goes stays where it is while it closes, so nothing around it has to jump.
  let cur = a.firstChild;
  const done = new Set(),
    skip = () => {
      while (cur && (cur.leaving || done.has(cur) || !used.has(cur))) cur = cur.nextSibling;
    };
  for (const [n, m] of want) {
    skip();
    if (!m) {
      a.insertBefore(n, cur);
      added.push(n);
      continue;
    }
    done.add(m);
    if (m !== cur) a.insertBefore(m, cur);
    if (m.nodeType !== 1) {
      if (m.data !== n.data && m.data !== tr(n.data)) m.data = n.data;
      continue;
    }
    for (const x of [...m.attributes])
      if (!n.hasAttribute(x.name) && x.name !== 'style') m.removeAttribute(x.name);
    for (const x of n.attributes) if (m.getAttribute(x.name) !== x.value) m.setAttribute(x.name, x.value);
    if (!m.matches('.mk,.stub,.chat,input,svg,[data-out],[data-num],[data-mo]')) patch(m, n);
  }
  for (const o of old) if (!used.has(o)) shutDown(o);
  added.forEach(openUp);
  return added;
}
const turnInto = (e, html) => {
  const t = document.createElement('div');
  t.innerHTML = html;
  return patch(e, t);
};
