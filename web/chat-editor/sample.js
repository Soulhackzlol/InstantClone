// ---- what this page was opened for (chat-editor.html) ----
const ask = new URLSearchParams(location.search),
  SHOW = ask.get('show'), // the overlay it only plays, '' for a few styles in turn, null for the editor
  work = document.querySelector('.work');
let making = false; // a new one, step by step (builder.js)
if (SHOW !== null) document.documentElement.classList.add('show');
// ---- the sample chat the look is tried on ----
// The page's words where they are drawn rather than read by the translator.
const said = text => tr.exact(text) ?? text;
// `q`: waits its turn. `th`: an answer, for a thread.
// The sample chat. Bots and commands only join it when they are switched on.
const LINES = [
  { p: 'twitch', u: 'Nat', b: 'sub', c: '#ff8a5c', t: said('that clutch was unreal') },
  { p: 'kick', u: 'kova', c: '#8df08a', t: said('gg') },
  { p: 'youtube', u: 'Rhen', c: '#f2d95c', t: said('what sens do you play on?') },
  { p: 'twitch', u: 'mirelle', b: 'mod', c: '#6fd3c9', t: said('0.35 at 800 dpi'), re: 'Rhen', is: ['sub'] },
  { p: 'twitch', u: 'Vale', b: 'vip', c: '#ff9be0', t: said('@you one more game?'), is: ['mention'] },
  { p: 'youtube', u: 'Lumi', c: '#ffb3f0', t: said('clip that!!') },
  { p: 'tiktok', u: 'dai.plays', c: '#ff9db0', t: said('first time here, this is so good'), is: ['first'], q: 1 },
  { p: 'kick', u: 'Tao', b: 'vip', c: '#9fd0ff', t: '🔥🔥🔥', is: ['emotes'], q: 1 },
  { p: 'twitch', u: 'you', b: 'broadcaster', c: '#5ac8fa', t: said('one more, then ranked'), q: 1 },
  { p: 'twitch', u: 'Nightbot', c: '#9aa4b2', t: said('join the Discord!'), k: 'bots', q: 1 },
  { p: 'kick', u: 'Orin', c: '#7fc4ff', t: said('!rank'), k: 'cmds', q: 1 },
  { p: 'youtube', u: 'Pia', c: '#ffd08a', t: said('my clips: youtu.be/pia'), k: 'links', q: 1 },
  { p: 'twitch', u: 'Kit', c: '#c8a6ff', amt: said('Raid'), t: said('brought 42 people'), ev: 'raid', q: 1 },
  { p: 'youtube', u: 'Arlo', c: '#ffb27a', amt: '€5', t: said('keep it up!'), ev: 'paid', q: 1 },
  { p: 'kick', u: 'Sol', c: '#b7f27a', amt: said('Sub'), t: said('7 months in a row'), ev: 'subev', q: 1 },
  { p: 'tiktok', u: 'Juno', c: '#8ff0e8', amt: '🌹 x5', t: said('sent roses'), ev: 'gift', q: 1 },
  { p: 'twitch', u: 'Fen', c: '#f7a8c0', amt: '🎯 500', t: said('drink some water!'), ev: 'points', q: 1 },
  { p: 'tiktok', u: 'Mio', c: '#c2e08a', amt: said('Follow'), t: said('is following you'), ev: 'follow', q: 1 },
  { p: 'twitch', u: 'Ivo', c: '#9be7c4', t: said('how is the new mouse?'), q: 1 },
  { p: 'youtube', u: 'Noor', c: '#ffc2a1', t: said('watching from work, shh'), q: 1 },
  { p: 'kick', u: 'Bex', c: '#a9b8ff', t: said('two more wins!'), q: 1 },
  { p: 'twitch', u: 'Wren', c: '#ffb27a', t: said('same as yours, just slower'), re: 'mirelle', th: 1, q: 1 },
  { p: 'youtube', u: 'Ash', c: '#8ff0e8', t: said('clipped it'), re: 'Lumi', th: 1, q: 1 },
  { p: 'kick', u: 'Orla', c: '#c8a6ff', t: said('pure luck, admit it'), re: 'Nat', th: 1, q: 1 },
  { p: 'twitch', u: 'Kai', c: '#f2d95c', t: said('send it to me'), re: 'Ash', th: 1, q: 1 },
];
const SPAM = { p: 'kick', u: 'xo_vex', c: '#c79bff', t: said('cheap followers here'), k: 'deleted' };
// What chat votes on in the sample. The counts move while you look.
const VOTE = {
  question: said('Who do I play next?'),
  answers: [
    { text: 'Jett', votes: 52 },
    { text: 'Reyna', votes: 31 },
    { text: 'Sova', votes: 17 },
  ],
};
// The dashboard hides this page without closing it: nothing plays then.
const isShown = () => !stopped && !document.hidden && stage.clientWidth > 0;
// Nobody at it for a minute: the sample holds still and goes on with the first move, so a dashboard left open through a
// game costs it nothing.
const REST_MS = 60000;
let stopped = null, // what was moving when it stopped
  restT = 0;
function rest() {
  stopped = document.getAnimations().filter(a => a.playState === 'running');
  stopped.forEach(a => a.pause());
  clearInterval(startTicker.timer);
}
function stir() {
  if (stopped) {
    stopped.forEach(a => a.playState === 'paused' && a.play());
    stopped = null;
    startTicker();
  }
  clearTimeout(restT);
  restT = setTimeout(rest, REST_MS);
}
['pointermove', 'pointerdown', 'wheel', 'keydown', 'focusin'].forEach(on =>
  document.addEventListener(on, stir, { capture: true, passive: true }),
);
stir();
// A sample message is never thrown away: it goes to the back of the line.
park = d => {
  d._tick?.cancel();
  d._tick = null;
  d.going = false;
  clearTimeout(d._s);
  d.talk = false;
  d.classList.toggle('mute', flow() === 'seats');
  d.wait = true;
  d.want = false;
  d.hidden = true;
  chat.append(d);
};
let spam = null,
  room = S.max;
// Fills the picture from the back of the line, or lets go of what no longer fits.
function fill(slow) {
  room = S.max;
  if (flow() === 'ticker') return;
  const added = [];
  if (slow && !inSeats()) fits(goAway);
  glide(() => {
    if (!slow || inSeats()) fits();
    for (let n = shownNow().length; n < cap(); n++) {
      const d = [...chat.children].reverse().find(d => d.wait && allowed(d.l));
      if (!d) break;
      quiet(d);
      whole(d.querySelector('.tx'));
      chat.prepend(d);
      d.wait = false;
      d.want = true;
      d.hidden = false;
      d.age = 0;
      dressLine(d, S);
      if (tooTall() && n) {
        park(d);
        break;
      }
      added.push(d);
    }
  });
  if (!calm && S.move !== 'still' && !inSeats())
    added.forEach(d =>
      d.animate(
        [
          { opacity: 0, translate: '0 14px' },
          { opacity: 1, translate: '0 0' },
        ],
        { duration: 320, easing: OUT },
      ),
    );
}
function reshape() {
  shape = flow();
  [...chat.children].forEach(d => {
    d._tick?.cancel();
    d._tick = null;
    d.going = false;
    clearTimeout(d._s);
    d.talk = false;
    d.style.left = d.style.zIndex = '';
    d.classList.toggle('mute', shape === 'seats');
    quiet(d);
    whole(d.querySelector('.tx'));
    if (d !== spam && !d.hidden) park(d);
  });
  startTicker(true);
  if (shape !== 'ticker') fill();
}
// Switched on or off: a message joins or leaves the way the overlay does it.
async function stateLine(d) {
  if (d.going) return;
  const want = allowed(d.l) && !d.wait;
  if (d.want === want) return;
  const first = d.want === undefined;
  if (want && !first && flow() === 'ticker') {
    park(d);
    return;
  }
  d.want = want;
  if (first) {
    d.hidden = !want;
    return;
  }
  if (want) {
    glide(() => {
      d.hidden = false;
      d.age = 0;
    });
    enter(d);
    return;
  }
  if (!d.hidden) await (inSeats() ? shush(d) : leave(d));
  if (d.want) return;
  glide(() => {
    d.hidden = true;
  });
  quiet(d);
  whole(d.querySelector('.tx'));
}
const lineOf = t => {
  const e = chat.querySelector(`[data-t="${t}"]`);
  return e && e.closest('.ln');
};
function poke(t) {
  const d = lineOf(t) || chat.lastChild;
  if (d && !calm)
    d.animate([{ scale: 1 }, { scale: 1.06 }, { scale: 1 }], {
      duration: 420,
      easing: 'cubic-bezier(.34,1.45,.5,1)',
    });
}
// Only while you choose: a message arrives, a mod deletes it, and your choice plays out. Then it is gone.
const pause = ms => new Promise(r => setTimeout(r, ms));
async function moderate(once) {
  const run = (moderate.run = (moderate.run || 0) + 1),
    on = () => moderate.run === run && (once || open === 'deleted');
  let again = true;
  while (on() && again) {
    again = !once;
    while (stopped) await pause(300);
    if (spam) {
      const x = spam;
      spam = null;
      await leave(x);
      glide(() => x.remove());
    }
    const d = (spam = lineEl(SPAM)),
      tx = d.querySelector('.tx');
    d.extra = true;
    if (flow() === 'ticker') {
      d.hidden = true;
      d.wait = true;
      chat.append(d);
      next = d;
      while (on() && d.hidden) await pause(100);
      if (!on()) break;
      for (
        let t = 0;
        on() && t < Math.min(6, (d.offsetWidth + chat.clientWidth * 0.35) / S.run) * 1000;
        t += 100
      )
        await pause(100);
    } else {
      glide(() => chat.append(d));
      dressLine(d, S);
      enter(d);
      await pause(1500);
    }
    if (!on()) break;
    whole(tx);
    quiet(d);
    if (S.deleted === 'vanish') {
      await playOut(d, S.gone);
      if (!on()) break;
      glide(() => d.remove());
      await pause(1500);
    } else {
      if (!calm)
        await tx.animate([{}, { opacity: 0, filter: 'blur(.2em)' }], {
          duration: 200,
          easing: 'ease-in',
          fill: 'forwards',
        }).finished;
      if (!on()) break;
      coverUp(d, S.deleted);
      tx.getAnimations().forEach(a => a.cancel());
      if (!calm)
        tx.animate(S.deleted === 'cover' ? [{ clipPath: CL }, { clipPath: OPEN }] : [{ opacity: 0 }, {}], {
          duration: 350,
          easing: OUT,
        });
      await pause(2600);
    }
  }
  if (moderate.run === run && spam) {
    const d = spam;
    spam = null;
    if (d.isConnected && !d.hidden) await (inSeats() ? shush(d) : leave(d));
    glide(() => d.remove());
  }
}
let turning = false;
// The next message comes in. `why`: something was picked that this shows, so it can't wait.
async function arrive(why, pick) {
  if (!isShown()) return;
  if (turning) {
    if (why) setTimeout(() => arrive(why, pick), 200);
    return;
  }
  if (flow() === 'ticker') {
    if (why)
      next =
        [...chat.children].find(
          x => x !== spam && x.wait && allowed(x.l) && (pick ? pick(x.l) : isFor(x.l, who)),
        ) || null;
    return;
  }
  if (!why && (busy || open === 'deleted' || over)) return;
  const ready = x => x !== spam && !x.going && allowed(x.l),
    can = [...chat.children].filter(x => ready(x) && (pick ? pick(x.l) : isFor(x.l, who))),
    seen = u => visible().some(x => x.l.u === u),
    d =
      (!pick && inThread() && can.find(x => x.wait && x.l.re && seen(x.l.re))) ||
      can.find(x => x.wait) ||
      can.find(x => !x.hidden) ||
      can[0];
  if (!d) return;
  const shown = shownNow(),
    again = !d.hidden,
    swap = inSeats() || flow() === 'one',
    old = again ? d : swap && shown.length >= cap() ? (inSeats() ? freeSeat(shown) : null) || shown[0] : null;
  turning = true;
  if (old) {
    await (inSeats() ? shush(old) : leave(old));
    if (old === d) {
      quiet(old);
      whole(old.querySelector('.tx'));
    }
  }
  glide(() => {
    if (old && old !== d) park(old);
    const ok = allowed(d.l);
    chat.append(d);
    d.wait = false;
    d.want = ok;
    d.hidden = !ok;
    d.age = 0;
    if (inSeats()) d.classList.add('mute');
  });
  if (old && old !== d) {
    quiet(old);
    whole(old.querySelector('.tx'));
  }
  dressLine(d, S);
  if (!d.hidden) enter(d);
  turning = false;
  fits(goAway);
  if (!inSeats())
    for (const x of shownNow())
      if (x !== d && S.stay <= 60 && (x.age = (x.age || 0) + 1) * 2.4 > S.stay) goAway(x);
}
let over = false,
  busy = false,
  left = 12;
setInterval(() => arrive(), 2400);
setInterval(() => {
  if (!isShown()) return;
  left = left ? left - 1 : 12;
  $('clock').textContent = '0:' + String(left).padStart(2, '0');
  if (!left) win();
  else if (left % 4 === 0) {
    const a = Math.round(25 + Math.random() * 20);
    [a, 88 - a, 12].forEach((n, i) => (VOTE.answers[i].votes = n));
    countPoll();
  }
}, 1000);
