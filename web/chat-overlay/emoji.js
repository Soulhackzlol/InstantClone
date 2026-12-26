// ---- emoji that fly over the picture ----
// while you try one out, the sample chat holds its own
let combo = null,
  trying = 0;
function react(emoji, from, how, layer = $('fly'), z = 1) {
  if (calm || layer.childElementCount > 60) return;
  const R = (a, b) => a + Math.random() * (b - a),
    W = layer.offsetWidth,
    H = layer.offsetHeight;
  const add = (x, y, size, frames, ms, delay = 0, easing = 'linear') => {
    const e = document.createElement('span');
    e.textContent = emoji;
    e.style.cssText = `left:${x}px;top:${y}px;font-size:${size * z}px`;
    layer.append(e);
    e.animate(frames, { duration: ms, delay, easing, fill: 'both' }).finished.then(
      () => e.remove(),
      () => e.remove(),
    );
  };
  // A thrown thing, worked out point by point, so it falls the way things fall.
  const throwIt = (vx, vy, g, s, floor) => {
    const f = [];
    let x = 0,
      y = 0,
      v = vy;
    for (let i = 0; i <= 40; i++) {
      f.push({
        transform: `translate(${x * z}px,${y * z}px) rotate(${x * 0.4}deg)`,
        opacity: i < 2 ? i / 2 : i > 32 ? (40 - i) / 8 : 1,
      });
      const dt = s / 40;
      v += g * dt;
      x += vx * dt;
      y += v * dt;
      if (floor !== undefined && y > floor) {
        y = floor;
        v *= -0.68;
      }
    }
    return f;
  };
  if (how === 'float')
    for (let i = 0; i < 9; i++) {
      const s = R(-60, 60),
        up = R(420, 720);
      add(
        from.x + R(-40, 120) * z,
        from.y,
        R(40, 66),
        [0, 0.15, 0.4, 0.7, 1].map((t, j) => ({
          transform: `translate(${Math.sin(t * 5 + i) * s * z}px,${-up * t * z}px) scale(${t ? 1 : 0.2}) rotate(${Math.sin(t * 6 + i) * 14}deg)`,
          opacity: [0, 1, 1, 0.9, 0][j],
          offset: t,
        })),
        R(2100, 3000),
        i * 110,
        'cubic-bezier(.3,.3,.6,1)',
      );
    }
  if (how === 'burst')
    for (let i = 0; i < 16; i++) {
      const a = R(-2.7, -0.45),
        v = R(520, 1050);
      add(from.x, from.y, R(34, 58), throwIt(Math.cos(a) * v, Math.sin(a) * v, 1500, 1.5), 1500, i * 6);
    }
  if (how === 'rain')
    for (let i = 0; i < 22; i++) {
      const r = R(-160, 160);
      add(
        R(0, W - 50 * z),
        -80 * z,
        R(38, 66),
        [
          { transform: 'translateY(0)', opacity: 1 },
          { transform: `translateY(${H + 160 * z}px) rotate(${r}deg)`, opacity: 1 },
        ],
        R(1500, 2300),
        i * 70,
        'cubic-bezier(.4,.1,.8,.9)',
      );
    }
  if (how === 'bounce')
    for (let i = 0; i < 6; i++) {
      const drop = (H - from.y) / z - 70;
      add(
        from.x,
        from.y,
        R(48, 68),
        throwIt(R(240, 520), R(-900, -500), 2300, 2.4, Math.max(40, drop)),
        2400,
        i * 120,
      );
    }
  if (how === 'big')
    add(
      from.x - 60 * z,
      from.y - 170 * z,
      190,
      [
        { transform: 'scale(0) rotate(-30deg)', opacity: 0 },
        { transform: 'scale(1.15) rotate(8deg)', opacity: 1, offset: 0.22 },
        { transform: 'scale(1) rotate(0)', opacity: 1, offset: 0.36 },
        { transform: 'scale(1) rotate(0)', opacity: 1, offset: 0.75 },
        { transform: 'scale(1.5)', opacity: 0 },
      ],
      1500,
      0,
      'ease-out',
    );
  if (how === 'combo') {
    const top = chat.offsetTop - 96;
    if (layer.id === 'fly')
      from = { x: chat.offsetLeft + 10, y: (top < 20 ? chat.offsetTop + chat.offsetHeight + 20 : top) + 130 };
    if (!combo || !combo.isConnected || combo._e !== emoji || combo.parentNode !== layer) {
      if (combo) combo.remove();
      combo = document.createElement('b');
      combo._n = 0;
      combo._e = emoji;
      combo.style.cssText = `left:${from.x}px;top:${from.y - 130 * z}px;font-size:${64 * z}px`;
      layer.append(combo);
    }
    const c = combo;
    c.textContent = emoji + ' x' + ++c._n;
    quiet(c);
    c.style.transformOrigin = '0 100%';
    c.animate([{ transform: 'scale(1.5) rotate(-5deg)' }, { transform: 'none' }], {
      duration: 420,
      easing: BOUNCE,
    });
    clearTimeout(c._t);
    c._t = setTimeout(
      () =>
        c
          .animate([{ opacity: 1 }, { opacity: 0, transform: 'scale(.7)' }], {
            duration: 260,
            fill: 'forwards',
          })
          .finished.then(
            () => c.remove(),
            () => {},
          ),
      1500,
    );
  }
}
const spotAt = d => {
  const s = stage.getBoundingClientRect(),
    r = (d.querySelector('.tx') || d).getBoundingClientRect();
  return { x: (r.left - s.left + r.width * 0.4) / k, y: (r.top - s.top) / k };
};
