// ---- on stream: the chat InstantClone hears, drawn as it is said ----
// What an event says when its platform sends no words for it: [its tag, its text].
const WORDS = {
  en: {
    gone: 'message deleted',
    raid: n => ['Raid', n ? `brought ${n} ${n === 1 ? 'person' : 'people'}` : 'came over'],
    subev: n => ['Sub', n > 1 ? `${n} months` : 'just subscribed'],
    gift: (n, what) => ['Gift', what ? `sent ${what}${n > 1 ? ' x' + n : ''}` : `gifted ${n} ${n === 1 ? 'sub' : 'subs'}`],
    follow: () => ['Follow', 'is following you'],
    points: (n, what) => [what || 'Points', ''],
    paid: () => ['', ''],
  },
  es: {
    gone: 'mensaje borrado',
    raid: n => ['Raid', n ? `ha traído a ${n} ${n === 1 ? 'persona' : 'personas'}` : 'ha venido'],
    subev: n => ['Sub', n > 1 ? `${n} meses` : 'se ha suscrito'],
    gift: (n, what) => ['Regalo', what ? `ha enviado ${what}${n > 1 ? ' x' + n : ''}` : `ha regalado ${n} ${n === 1 ? 'sub' : 'subs'}`],
    follow: () => ['Follow', 'ahora te sigue'],
    points: (n, what) => [what || 'Puntos', ''],
    paid: () => ['', ''],
  },
};
const wordsFor = lang => WORDS[lang] || WORDS.en;
// Bots that answer commands, hidden unless the look shows them.
const BOTS =
  ' nightbot streamelements moobot fossabot streamlabs soundalerts wizebot botrix kickbot sery_bot pretzelrocks commanderroot ';
const LINK = /https?:\/\/|\bwww\.|\b[\w-]+\.(com|net|org|gg|tv|me|be|io|co|es|link|live|shop|store|xyz|example)\b/i,
  ONLY_EMOJI = /^(?:\p{Extended_Pictographic}|\p{Regional_Indicator}|[\u200d\ufe0f\u20e3\s]|[\u{1f3fb}-\u{1f3ff}])+$/u;
// A name in its owner's colour, lighter when it is too dark to read on
// stream; in one of its own, always the same, when they chose none.
function nameColour(l) {
  const two = n => Math.round(n).toString(16).padStart(2, '0');
  if (/^#[0-9a-f]{6}$/i.test(l.color || '')) {
    const c = [1, 3, 5].map(i => parseInt(l.color.slice(i, i + 2), 16)),
      light = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722,
      up = light < 150 ? (150 - light) / (255 - light) : 0;
    return '#' + c.map(x => two(x + (255 - x) * up)).join('');
  }
  let h = 0;
  for (const c of l.user) h = (h * 31 + c.codePointAt(0)) >>> 0;
  const at = n => {
    const x = (n + (h % 360) / 30) % 12;
    return 0.73 - 0.2106 * Math.max(-1, Math.min(x - 3, 9 - x, 1));
  };
  return '#' + [0, 8, 4].map(n => two(at(n) * 255)).join('');
}
// A message from the feed, as the overlay draws it.
function lineFrom(raw, lang) {
  const tags = raw.tags || [],
    words = raw.event && wordsFor(lang)[raw.event],
    [tag, text] = words ? words(raw.count || 0, raw.what) : ['', ''],
    said = raw.reply_to ? raw.text.replace(/^@\S+\s+/, '') : raw.text,
    em = raw.emotes && new Map(raw.emotes),
    rest = em ? said.split(/\s+/).filter(w => !em.has(w)).join(' ').replace(/:[^:\s]+:/g, e => (em.has(e) ? '' : e)) : said;
  const is = tags.filter(t => t !== 'bot');
  if (said.trim() && (!rest.trim() || ONLY_EMOJI.test(rest))) is.push('emotes');
  return {
    id: raw.id,
    at: raw.at_ms,
    p: raw.platform,
    via: raw.via,
    ch: raw.channel,
    u: raw.user,
    b: raw.role,
    c: nameColour(raw),
    re: raw.reply_to,
    t: said || text,
    em,
    is,
    k: raw.event
      ? ''
      : tags.includes('bot') || BOTS.includes(` ${raw.user.toLowerCase()} `)
        ? 'bots'
        : raw.text.startsWith('!')
          ? 'cmds'
          : LINK.test(raw.text) && !/broadcaster|mod/.test(raw.role)
            ? 'links'
            : '',
    ev: raw.event,
    amt: raw.amount || tag,
    look: raw.look,
    can: raw.can || [],
  };
}
// What a removed message leaves behind, when it is not taken off the screen.
function coverUp(d, how) {
  const tx = d.querySelector('.tx');
  whole(tx);
  d.classList.add(how);
  if (how === 'note') tx.textContent = wordsFor(S.lang).gone;
}
function goLive() {
  const KEPT = 60,
    WAITING = 600,
    OLD_MS = 30 * 60000,
    HOLD_MS = 4000,
    LATE_MS = 1000,
    DRAW_GAP = 220,
    READ_MS = 1500;
  const page = location.pathname.split('/').pop().replace(/\.html$/, '');
  let saved = readSaved(JSON.parse($('ic-look').textContent)),
    mood = null,
    said = [],
    newest = 0,
    skew = 0,
    opened = false,
    era = 0,
    turning = false,
    drew = 0,
    timer = 0,
    saves,
    vote = null,
    picked = null;
  const now = () => Date.now() + skew,
    isDue = l => !S.hold || now() - l.at >= HOLD_MS,
    isGone = l => l.never || (l.gone && S.deleted === 'vanish'),
    again = ms => {
      clearTimeout(timer);
      timer = setTimeout(pump, ms);
    };

  // ---- lines coming in ----
  // Draws what is waiting, the way this shape does it. In a chat too fast to read, the older ones are skipped.
  function pump() {
    clearTimeout(timer);
    if (document.hidden || !opened || turning) return;
    const waiting = said.filter(l => !l.shown);
    for (const l of waiting) if (isGone(l) || !allowed(l)) l.shown = true;
    const due = waiting.filter(l => !l.shown && isDue(l)),
      later = waiting.find(l => !l.shown && !isDue(l)),
      f = flow();
    if (due.length) {
      const wait = f === 'ticker' ? 0 : f === 'one' ? nextOne(due) : f === 'seats' ? nextSeat(due) : nextLines(due);
      if (wait > 0) return again(wait);
      if (f === 'ticker') due.forEach(queueUp);
    }
    if (later) again(Math.max(50, HOLD_MS - (now() - later.at)));
  }
  const skipTo = (due, n) => due.splice(0, Math.max(0, due.length - n)).forEach(l => (l.shown = true));
  function draw(l) {
    l.shown = true;
    const d = lineEl(l);
    if (l.gone) coverUp(d, S.deleted);
    return d;
  }
  function put(d) {
    chat.append(d);
    dressLine(d, S);
  }
  // The clock of a message that only stays a while. A seat's bubble has its own (say).
  function stayFor(d) {
    clearTimeout(d._s);
    d.since = d.since || performance.now();
    if (S.stay <= 60 && !inSeats() && flow() !== 'ticker')
      d._s = setTimeout(() => goAway(d), Math.max(0, S.stay * 1000 - (performance.now() - d.since)));
  }
  function nextLines(due) {
    const wait = DRAW_GAP - (performance.now() - drew);
    if (wait > 0) return wait;
    drew = performance.now();
    skipTo(due, cap());
    const fresh = due.map(draw);
    glide(() => {
      // Those still on their way out when even more come give their place up now.
      [...chat.children].filter(d => d.going).slice(0, -3).forEach(park);
      fresh.forEach(put);
    });
    fresh.forEach((d, i) => {
      enter(d, i * 70);
      stayFor(d);
    });
    fits(goAway);
    return 0;
  }
  function nextOne(due) {
    skipTo(due, 2);
    if ([...chat.children].some(d => d.going)) return 120;
    const old = shownNow()[0],
      wait = old ? READ_MS - (performance.now() - old.since) : 0;
    if (wait > 0) return wait;
    handOver(old, due[0], () => {
      if (old) park(old);
    });
    return 0;
  }
  function nextSeat(due) {
    skipTo(due, cap());
    const l = due[0],
      on = shownNow(),
      own = on.find(d => d.l.p === l.p && d.l.u === l.u),
      byAge = [...on].sort((a, b) => (a.since || 0) - (b.since || 0)),
      old = own || (on.length >= cap() ? freeSeat(on) || byAge[0] : null),
      wait = old?.talk ? READ_MS - (performance.now() - old.since) : 0;
    if (wait > 0) return wait;
    handOver(old, l, d => {
      if (!old) return;
      // The same person says something else: their seat stays, the bubble is new.
      if (own && old.hd) {
        d.hd = old.hd;
        d.hd.d = d;
        d.hd.l = l;
        places[places.indexOf(old)] = d;
        old.hd = null;
      }
      park(old);
    });
    return 0;
  }
  // One leaves, then the next takes its place.
  async function handOver(old, l, swap) {
    const run = era;
    turning = true;
    l.shown = true;
    if (old) {
      old.going = true;
      clearTimeout(old._s);
      await (inSeats() ? shush(old) : leave(old));
      if (run !== era) return;
    }
    if (isGone(l)) {
      if (old) glide(() => park(old));
    } else {
      const d = draw(l);
      if (inSeats()) d.classList.add('mute');
      glide(() => {
        swap(d);
        put(d);
      });
      enter(d);
      stayFor(d);
      fits(goAway);
    }
    turning = false;
    pump();
  }
  function queueUp(l) {
    const d = draw(l);
    d.wait = d.hidden = true;
    chat.append(d);
    const line = [...chat.children].filter(x => x.wait);
    line.slice(0, -8).forEach(park);
  }

  // ---- everything again, without anyone walking in ----
  function rebuild() {
    era++;
    turning = false;
    for (const d of [...chat.children]) {
      d._tick?.cancel();
      park(d);
    }
    next = null;
    shape = flow();
    drawWorld();
    const longest = S.stay <= 60 && !/seats|ticker/.test(shape) ? S.stay * 1000 : OLD_MS;
    let lines = [];
    for (const l of said)
      if (isDue(l) || l.shown) {
        l.shown = true;
        if (!isGone(l) && allowed(l) && now() - l.at < Math.min(longest, OLD_MS)) lines.push(l);
      }
    if (shape === 'seats') lines = lines.filter((l, i) => !lines.slice(i + 1).some(x => x.p === l.p && x.u === l.u));
    if (shape === 'ticker') {
      lines.slice(-6).forEach(queueUp);
      startTicker(true);
    } else {
      startTicker();
      for (const l of lines.slice(-cap())) {
        const d = draw(l);
        d.since = performance.now() - (now() - l.at);
        if (shape === 'seats') d.classList.add('mute');
        put(d);
        stayFor(d);
      }
      fits();
    }
    boxes();
    pump();
  }

  // ---- what a moderator takes down ----
  function takeDown(ids) {
    const gone = new Set(ids);
    for (const l of said)
      if (gone.has(l.id) && !l.gone) {
        l.gone = true;
        l.never = !l.shown;
      }
    if (document.hidden) return;
    for (const d of [...chat.children]) if (gone.has(d.l.id) && !d.gone) remove(d);
  }
  async function remove(d) {
    d.gone = true;
    if (S.deleted !== 'vanish') {
      const tx = d.querySelector('.tx');
      coverUp(d, S.deleted);
      if (S.move !== 'still')
        tx.animate(S.deleted === 'cover' ? [{ clipPath: CL }, { clipPath: OPEN }] : [{ opacity: 0 }, {}], {
          duration: 350,
          easing: OUT,
        });
      if (flow() === 'ticker') respace();
      boxes();
      return;
    }
    if (d.wait || d.going || d.classList.contains('mute')) {
      glide(() => park(d));
      return;
    }
    d.going = true;
    clearTimeout(d._s);
    // One still coming in only fades: an effect would show it off first.
    const early = getComputedStyle(d).opacity < 0.9;
    await playOut(d, S.move === 'still' ? 'none' : early ? 'fade' : S.gone);
    d._tick?.cancel();
    glide(() => park(d));
  }

  // ---- the look: saved again, or changed for a while by an integration ----
  const REDO = ['flow', 'max', 'stay', 'hold', 'from', 'never', 'off', 'also', 'ev', 'bots', 'cmds', 'links', 'lang', 'deleted'],
    SEEN = ['bg', 'font', 'up', 'fx', 'tone', 'face', 'ink', 'col', 'names', 'only', 's', 'on', 'pos'],
    SLID = ['side', 'dir', 'indent', 'hs'];
  function wear(look) {
    const differs = keys => keys.some(x => JSON.stringify(look[x]) !== JSON.stringify(S[x])),
      redo = differs(REDO);
    if (document.hidden) {
      S = look;
      return;
    }
    const seen = differs(SEEN),
      slid = differs(SLID);
    if (redo || seen) ghostAll(look);
    S = look;
    if (redo) rebuild();
    else {
      slid && !seen ? glide(drawWorld) : drawWorld();
      fits(goAway);
      if (flow() === 'ticker') respace();
      boxes();
    }
    drawCards();
  }
  const lookNow = () => (mood?.look ? { ...saved, ...mood.look } : saved);
  function setMood(m) {
    if ((m?.id || 0) === (mood?.id || 0)) return;
    const was = S;
    S = saved;
    mood = m && { id: m.id, look: momentLook(m.look) };
    S = was;
    wear(lookNow());
    if (mood?.look && picked && !document.hidden) replay('feature');
  }
  // Saved in the editor while it is on stream: it changes where it stands.
  async function readAgain() {
    const run = (readAgain.run = (readAgain.run || 0) + 1);
    try {
      const reply = await fetch(location.pathname + '?look=1', { cache: 'no-store' });
      if (!reply.ok) return;
      const file = new DOMParser().parseFromString(await reply.text(), 'text/html'),
        look = file.getElementById('ic-look');
      if (!look || run !== readAgain.run) return;
      const had = asksFor();
      saved = readSaved(JSON.parse(look.textContent));
      wear(lookNow());
      if (asksFor() !== had) connect();
    } catch {
      setTimeout(readAgain, 3000);
    }
  }
  // Someone changed their own look: what they said already takes it too.
  function redress(list) {
    for (const w of list) {
      const same = l => l.look === w.look && String(l.can) === String(w.can),
        theirs = l => l.p === w.platform && l.u === w.user;
      if (!said.some(l => theirs(l) && !same(l))) continue;
      said.filter(theirs).forEach(l => Object.assign(l, { look: w.look, can: w.can }));
      for (const d of visible())
        if (theirs(d.l)) {
          dressLine(d, S);
          if (S.move !== 'still' && flow() !== 'ticker')
            d.animate([{ scale: 1 }, { scale: 1.05 }, { scale: 1 }], { duration: 420, easing: OUT });
        }
    }
    boxes();
  }

  // ---- the featured message and the vote ----
  function drawCards() {
    const show = (id, on) => $(id).classList.toggle('out', !on || !S.on[id]);
    show('feature', picked);
    show('vote', vote);
    boxes();
  }
  function setPick(l) {
    if ((l?.id || 0) === (picked?.id || 0)) return;
    const up = picked && l;
    if (up && !document.hidden) ghost($('feature'));
    picked = l && lineFrom(l, S.lang);
    if (picked) showPick(picked);
    drawCards();
    if (picked && !document.hidden) replay('feature');
  }
  function setVote(v) {
    if (!v && !vote) return;
    const was = vote;
    vote = v;
    if (v) {
      showPoll(v);
      tellTime();
    }
    drawCards();
    if (document.hidden) return;
    if (v && (!was || was.question !== v.question)) replay('vote');
    if (v?.over && was && !was.over) win();
  }
  function tellTime() {
    clearTimeout(tellTime.t);
    if (!vote) return;
    const left = Math.max(0, Math.ceil((vote.ends_at_ms - now()) / 1000));
    $('clock').textContent = vote.over ? '' : `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
    if (!vote.over) tellTime.t = setTimeout(tellTime, 250);
  }
  function fly(cue) {
    if (document.hidden) return;
    const d = cue.line && visible().find(x => x.l.id === cue.line);
    react(cue.emoji, d ? spotAt(d) : { x: 260 + Math.random() * 1200, y: 940 }, cue.how);
  }

  // ---- the feed ----
  // The newest ones, and in a fast chat also those that still wait for a mod.
  function keep(lines) {
    const waits = l => S.hold && !l.shown && now() - l.at < HOLD_MS + LATE_MS;
    return lines.slice(-WAITING).filter((l, i, all) => i >= all.length - KEPT || waits(l));
  }
  function hear(frame, id) {
    skew = frame.now - Date.now();
    if (id < newest) said = []; // InstantClone started again: its count is new
    newest = id;
    if (saves !== undefined && frame.saves !== saves) readAgain();
    saves = frame.saves;
    said = keep([...said, ...frame.lines.map(l => lineFrom(l, S.lang))]);
    if (frame.removed.length) takeDown(frame.removed);
    if (frame.wears?.length) redress(frame.wears);
    setMood(frame.mood);
    if (!opened) {
      opened = true;
      rebuild();
    } else pump();
    setPick(frame.featured);
    setVote(frame.vote);
    // The message a word was in comes first, then what flies from it.
    if (frame.cues?.length) setTimeout(() => frame.cues.forEach(fly), S.hold ? HOLD_MS + 300 : 300);
  }
  // What only some overlays show: InstantClone asks Twitch for follows and rewards just for those.
  const asksFor = () =>
    `&events=${Object.keys(saved.ev).filter(e => saved.ev[e])}&also=${Object.keys(saved.also)}` +
    (saved.on.feature ? '&featured=1' : '');
  function connect() {
    const key = document.querySelector('meta[name="ic-key"]');
    if (!key) return;
    connect.feed?.close();
    const url = `/overlay-chat-events?key=${key.content}&page=${page}${asksFor()}`,
      feed = (connect.feed = new EventSource(newest ? `${url}&after=${newest}` : url));
    feed.onmessage = e => {
      if (feed === connect.feed) hear(JSON.parse(e.data), +e.lastEventId);
    };
    // A dropped feed comes back by itself. One the app turned away does not:
    // it restarted, and this page's key is from before, so load it again.
    feed.onerror = () => {
      if (feed.readyState !== 2 || feed !== connect.feed) return;
      setTimeout(async () => {
        try {
          const reply = await fetch(url);
          reply.body?.cancel();
          if (reply.status === 403) return location.reload();
        } catch {
          // Not back yet: the feed tells when it is.
        }
        if (feed === connect.feed) connect();
      }, 1000);
    };
  }

  S = saved;
  addEventListener('resize', fit);
  // A hidden source draws nothing; it catches up when it is shown.
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) return;
    drawCards();
    if (opened) rebuild();
  });
  drawWorld();
  fit();
  connect();
}
