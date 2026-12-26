// ---- the featured message and the vote: their own shapes ----
// A moment can turn everything, or only the colours, or only how messages move.
const FEATS = {
    match: 'Like chat',
    card: 'Card',
    quote: 'Quote',
    bubble: 'Bubble',
    banner: 'Banner',
    neon: 'Neon',
    post: 'Post',
    caption: 'Caption',
  },
  VOTES = {
    match: 'Like chat',
    slim: 'Slim',
    columns: 'Columns',
    race: 'Race',
    pie: 'Pie chart',
    neon: 'Neon',
    sticker: 'Sticker',
    versus: 'Versus',
    liquid: 'Liquid',
    rockets: 'Rockets',
    garden: 'Garden',
    bubbles: 'Bubbles',
    eq: 'Meter',
    crowd: 'Crowd',
    leader: 'Big leader',
    card: 'Card',
  },
  COLS = /columns|liquid|rockets|garden/;
const WINS = { confetti: 'Confetti', crown: 'Crown', zoom: 'Zoom', none: 'Nothing' };
function dressCard(id, e = $(id), look = id === 'vote' ? S.vlook : S.flook) {
  [...e.classList].forEach(c => /^(lk-|fx-|i-|clear|still)/.test(c) && e.classList.remove(c));
  e.classList.add('lk-' + look, 'i-' + (e.id ? S.idle : 'none'));
  if (S.move === 'still') e.classList.add('still');
  e.classList.toggle('cols', id === 'vote' && COLS.test(look));
  if (look === 'match') {
    e.classList.add('fx-' + S.fx);
    if (S.bg === 'none') e.classList.add('clear');
  }
  const v = {
    '--bgc': S.col,
    '--op': S.bg === 'none' ? 0 : Math.max(S.op, 0.6),
    '--r': Math.min(S.r, 26),
    '--ink': inkOf(S),
    '--f': FONTS[S.font][1],
    '--acc': id === 'vote' ? S.vcol : S.fcol,
  };
  for (const n in v) e.style.setProperty(n, v[n]);
}
function replay(id) {
  const e = $(id);
  if (calm || !S.on[id] || S.move === 'still') return;
  e.getAnimations().forEach(a => isStyled(a) || a.cancel());
  if (id === 'feature') {
    playIn(e, S.fcomes);
    playReveal(e.querySelector('.tx'), S.reveal === 'none' ? 'words' : S.reveal, 1, 200);
  } else playIn(e, 'pop');
}
const PARTY = ['#ffd166', '#ff6b8b', '#5ac8fa', '#7dffa1', '#b18cff', '#ffffff'];
function confetti(at) {
  for (let i = 0; i < 46; i++) {
    const c = document.createElement('i'),
      a = -Math.PI / 2 + (Math.random() - 0.5) * 2.3,
      v = 420 + Math.random() * 640,
      w = 9 + Math.random() * 9,
      spin = (Math.random() - 0.5) * 1400,
      K = [];
    c.style.cssText = `position:absolute;left:${at.x}px;top:${at.y}px;width:${w}px;height:${w * (Math.random() < 0.4 ? 1 : 0.5)}px;border-radius:${Math.random() < 0.25 ? '50%' : '2px'};background:${PARTY[i % PARTY.length]}`;
    $('fly').append(c);
    for (let n = 0; n <= 14; n++) {
      const t = (n / 14) * 1.9,
        d = (1 - Math.exp(-2.6 * t)) / 2.6;
      K.push({
        transform: `translate(${Math.cos(a) * v * d + Math.sin(t * 7 + i) * 14}px,${Math.sin(a) * v * d + 330 * t * t * 0.62}px) rotate(${(spin * t) / 1.9}deg) rotateX(${t * (500 + i * 13)}deg)`,
        opacity: n > 11 ? (14 - n) / 3 : 1,
      });
    }
    c.animate(K, { duration: 1900, delay: i * 2, fill: 'backwards' }).finished.finally(() => c.remove());
  }
}
// The message the streamer picked.
function showPick(l) {
  const e = $('feature'),
    tx = e.querySelector('.tx');
  whole(tx);
  e.querySelector('.av').textContent = initial(l.u);
  e.querySelector('.who').textContent = l.u;
  tx.replaceChildren(...wordsIn(l));
}
// What chat votes on: {question, answers: [{text, votes}], ends_at_ms, over}, 2 to 6 answers.
let poll = null;
function showPoll(p) {
  const e = $('vote'),
    key = JSON.stringify([p.question, p.answers.map(a => a.text)]);
  poll = p;
  if (e._key !== key) {
    e._key = key;
    e.dataset.n = p.answers.length;
    e.querySelector('.q').textContent = p.question;
    e.querySelector('.rows').innerHTML = p.answers
      .map((a, i) => `<div class="vr"><span>${i + 1}</span><u>${esc(a.text)}</u><em></em></div>`)
      .join('');
  }
  countPoll();
}
function countPoll() {
  const e = $('vote'),
    counts = poll.answers.map(a => a.votes),
    total = counts.reduce((a, b) => a + b, 0),
    most = Math.max(...counts);
  let sum = 0;
  counts.forEach((n, i) => {
    sum += total ? n / total : 0;
    e.style.setProperty('--p' + (i + 1), sum);
  });
  for (let i = counts.length; i < 6; i++) e.style.setProperty('--p' + (i + 1), 1);
  e.querySelectorAll('.vr').forEach((r, i) => {
    const share = total ? counts[i] / total : 0;
    r.style.setProperty('--p', share);
    r.classList.toggle('lead', total > 0 && i === counts.indexOf(most));
    rollTo(r.querySelector('em'), share * 100, counts[i]);
  });
}
// The number runs to its new value.
function rollTo(em, percent, count) {
  const say = (p, n) => {
    em._at = [p, n];
    const share = Math.round(p) + '%',
      votes = Math.round(n);
    em.textContent = S.count === 'votes' ? votes : S.count === 'both' ? votes + ' · ' + share : share;
  };
  const [p0, n0] = em._at || [percent, count],
    t0 = performance.now(),
    run = (em._run = (em._run || 0) + 1);
  if (calm || document.hidden || (p0 === percent && n0 === count)) {
    say(percent, count);
    return;
  }
  requestAnimationFrame(function step(t) {
    if (em._run !== run || !em.isConnected) return;
    const p = clamp((t - t0) / 900),
      e = 1 - (1 - p) ** 3;
    say(p0 + (percent - p0) * e, n0 + (count - n0) * e);
    if (p < 1) requestAnimationFrame(step);
  });
}
function win() {
  // the clock ran out
  if (calm || !S.on.vote || S.move === 'still' || S.vwin === 'none') return;
  const r = $('vote').querySelector('.lead'),
    counts = poll.answers.map(a => a.votes).sort((a, b) => b - a);
  if (!r || counts[0] === counts[1]) return; // nobody voted, or nobody won
  const s = stage.getBoundingClientRect(),
    b = r.getBoundingClientRect(),
    at = { x: (b.left - s.left + b.width / 2) / k, y: (b.top - s.top) / k };
  if (S.vwin === 'confetti') confetti(at);
  if (S.vwin === 'crown') {
    const c = document.createElement('b');
    c.className = 'crown';
    c.textContent = '👑';
    r.append(c);
    c.animate(
      [
        { transform: 'translateY(-3em) rotate(-30deg)', opacity: 0 },
        { transform: 'none', opacity: 1 },
      ],
      { duration: 700, easing: BOUNCE },
    );
    c.animate([{}, { opacity: 0 }], { duration: 300, delay: 2600, easing: 'ease-in', fill: 'forwards' }).finished.then(
      () => c.remove(),
      () => c.remove(),
    );
  }
  if (S.vwin !== 'confetti')
    r.animate([{ scale: 1 }, { scale: S.vwin === 'zoom' ? 1.22 : 1.08 }, { scale: 1 }], {
      duration: 800,
      easing: OUT,
    });
}
