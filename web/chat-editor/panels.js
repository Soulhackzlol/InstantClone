// ---- the panels ----
const cardDemo = (set, label, id, look) =>
  tile(set, `<span class="mk" translate="no" data-id="${id}" data-v="${look}"></span>`, label).replace(
    'class="tile"',
    'class="tile shot"',
  );
const drop = (key, l) =>
  `<div class="f"><div class="l">${l}</div><div class="own"><input id="${key}" maxlength="24" placeholder="Type a word, press Enter" aria-label="${l}" spellcheck="false" autocomplete="off"></div>${S.never.length ? `<div class="words">${S.never.map((w, i) => `<button class="on" translate="no" data-never="${i}" aria-label="Remove ${esc(w)}">${esc(w)} ×</button>`).join('')}</div>` : ''}</div>`;
const SHAPES = {
  up: 'List',
  down: 'On top',
  row: 'In a row',
  ticker: 'Ticker',
  one: 'One by one',
  thread: 'Thread',
  seats: 'Seats',
};
const low = x => x.replaceAll('class="tile"', 'class="tile low"');
const layoutPanel = () =>
  `<div class="tiles" style="--n:4">${Object.entries(SHAPES)
    .map(([v, l]) => tile({ flow: v }, `<span class="shp p-${v}"><i></i><i></i><i></i></span>`, l))
    .join('')}</div>` +
  (S.flow === 'seats'
    ? slide('max', 'How many people<span data-out="max"></span>', 2, 10)
    : /up|down|row|thread/.test(S.flow)
      ? slide('max', 'How many at once<span data-out="max"></span>', 1, 15)
      : '') +
  (S.flow === 'seats'
    ? slide('hs', 'Small to big heads', 1.2, 3.4, 0.1) +
      low(
        field(
          'Heads show',
          tiles(2, [tile({ face: 'letter' }, '', 'First letter'), tile({ face: 'icon' }, '', 'Platform')]),
        ),
      )
    : '') +
  (S.flow === 'thread' ? slide('indent', 'How far answers move in', 0.8, 3.4, 0.1) : '') +
  (S.flow === 'row'
    ? low(
        field(
          'New ones come in from the',
          tiles(2, [tile({ dir: 'right' }, '', 'Right'), tile({ dir: 'left' }, '', 'Left')]),
        ),
      )
    : '') +
  (S.flow === 'ticker'
    ? slide('run', 'Slow to fast', 40, 260, 10)
    : /up|down|one|seats/.test(S.flow)
      ? low(
          field(
            'Align',
            tiles(3, [
              tile({ side: 'left' }, '', 'Left'),
              tile({ side: 'middle' }, '', 'Middle'),
              tile({ side: 'right' }, '', 'Right'),
            ]),
          ),
        )
      : '');
// Where a message gets its colour from. A name or a platform brings its own, and the text turns dark or light to match.
const toneField = () =>
  S.bg === 'panel' && who === 'all'
    ? ''
    : low(
        field(
          'Color from',
          tiles(3, [
            tile({ tone: 'one' }, '', 'One color'),
            tile({ tone: 'name', ink: 'auto' }, '', 'Their name'),
            tile({ tone: 'platform', ink: 'auto' }, '', 'Platform'),
          ]),
        ),
      ) + (val('tone') === 'one' ? field('Color', swatches('col', FILLS)) : '');
// Every edge has its own box: whose colour, where it sits, how it moves, how strong.
const EDGE_NAMES = [
  ['none', 'None'],
  ['line', 'Outline'],
  ['glow', 'Glow'],
  ['soft', 'Shadow'],
  ['bar', 'Stripe'],
  ['pop', 'Sticker'],
  ['tag', 'Tag'],
  ['term', 'Prompt'],
];
const edgeInk = (key, l, own, list) =>
  field(
    l,
    tiles(
      own.length,
      own.map(v =>
        tile(
          { [key]: v },
          {
            platform:
              '<span class="gdots"><i style="background:#a970ff"></i><i style="background:#53fc18"></i><i style="background:#ff4e45"></i></span>',
            name: `<span class="gdots">${N('#ff8a5c', 'Nat', '')}</span>`,
            rainbow: '<span class="gdots"><i class="rb"></i></span>',
          }[v],
          { platform: 'Platform', name: 'Name color', rainbow: 'Rainbow' }[v],
        ),
      ),
    ) + swatches(key, list),
  );
const edgeMoves = names =>
  field(
    'Moves',
    tiles(
      4,
      ['still', 'breathe', 'run', 'flicker'].map((v, i) => {
        const fx = val('fx'),
          ink = val(EDGE_INK[fx]);
        return tile(
          { gmove: v },
          `<span class="ln gdemo fx-${fx} g-${v} ${ink === 'rainbow' ? 'g-rainbow' : 'g-one'}${fx === 'bar' ? ' at-' + val('bside') : ''}${fx === 'tag' ? ' as-' + val('tags') : ''}"><i class="gl"></i>${fx === 'tag' ? '<b class="nm">Nat</b>' : ''}</span>`,
          names[i],
        );
      }),
    ),
  );
const EDGE_SETS = {
  line: () =>
    edgeInk('glow', 'Color', ['platform', 'name', 'rainbow'], BRIGHTS) +
    (liquid() ? '' : edgeMoves(['Still', 'Breathes', 'Runs round', 'Flickers'])) +
    slide('gpow', 'Thin to thick', 0.4, 3, 0.1),
  glow: () =>
    edgeInk('glow', 'Color', ['platform', 'name', 'rainbow'], BRIGHTS) +
    (liquid() ? '' : edgeMoves(['Still', 'Breathes', 'Runs round', 'Flickers'])) +
    slide('gpow', 'Soft to strong', 0.4, 2, 0.1),
  soft: () => slide('gpow', 'Soft to strong', 0.4, 2, 0.1),
  bar: () =>
    edgeInk('glow', 'Color', ['platform', 'name', 'rainbow'], BRIGHTS) +
    low(
      field(
        'Where',
        tiles(3, [
          tile({ bside: 'left' }, '', 'Left'),
          tile({ bside: 'right' }, '', 'Right'),
          tile({ bside: 'below' }, '', 'Below'),
        ]),
      ),
    ) +
    edgeMoves(['Still', 'Breathes', 'Flows', 'Flickers']) +
    slide('gpow', 'Thin to thick', 0.4, 3, 0.1),
  pop: () =>
    edgeInk('popc', 'Outline', ['platform', 'name'], ['#11131a', '#ffffff', ...BRIGHTS.slice(0, 4)]) +
    slide('gpow', 'Thin to thick', 0.4, 2.4, 0.1) +
    (liquid() ? '' : slide('tilt', 'Straight to crooked', 0, 3, 0.05)),
  tag: () =>
    edgeInk('tagc', 'Color', ['platform', 'name'], BRIGHTS) +
    field(
      'Shape',
      tiles(
        4,
        [
          ['square', 'Square'],
          ['round', 'Round'],
          ['slant', 'Slanted'],
          ['under', 'Line under'],
        ].map(([v, l]) =>
          tile(
            { tags: v },
            `<span class="ln gdemo fx-tag g-still g-one as-${v}"><b class="nm">Nat</b></span>`,
            l,
          ),
        ),
      ),
    ) +
    edgeMoves(['Still', 'Breathes', 'Shines', 'Flickers']),
  term: () =>
    field(
      'Sign',
      tiles(
        4,
        ['>', '$', '~', '::'].map(v => tile({ sign: v }, `<span class="sign">${esc(v)}</span>`, '')),
      ),
    ),
};
const BRIGHTS = ['#5ac8fa', '#ff5fa8', '#ffd166', '#7dffa1', '#ff5a4e', '#ffffff'];
const edgePanel = () => (EDGE_SETS[val('fx')] ? `<div class="glows">${EDGE_SETS[val('fx')]()}</div>` : '');
const MO = [
    ['in', 'Comes in', 'comes'],
    ['text', 'Text', 'reveal'],
    ['idle', 'Stays', 'idle'],
    ['out', 'Leaves', 'goes'],
  ],
  moName = v => {
    const x = val(MO.find(m => m[0] === v)[2]);
    const name = v === 'idle' ? IDLES[x] : { in: COMES, text: REVEALS, out: GOES }[v][x]?.[0] || '';
    return v === 'out' && S.stay <= 60 && S.flow !== 'ticker' ? `${tr(name)}, after ${S.stay} seconds` : name;
  };
const moTiles = seg =>
  (seg === 'out' && who === 'all' && S.flow !== 'ticker'
    ? slide('stay', 'Leaves after<span data-out="stay"></span>', 5, 65, 5)
    : '') +
  (seg === 'idle'
    ? tiles(
        2,
        Object.entries(IDLES).map(([v, l]) =>
          tile(
            { idle: v },
            `<span class="stub chat i-${v}"><span class="ln"><span class="bd"><b>Nat</b> gg</span></span></span>`,
            l,
          ),
        ),
      ) + '<p class="hint">Anything that never stops moving costs OBS a little more.</p>'
    : tiles(
        3,
        Object.entries({ in: COMES, text: REVEALS, out: GOES }[seg])
          .filter(([v]) => !GONE_ONLY.includes(v) || seg !== 'out')
          .map(([v, e]) =>
            tile(
              { [{ in: 'comes', text: 'reveal', out: 'goes' }[seg]]: v },
              `<span class="stub">${seg === 'text' ? '<span class="tx">nice one</span>' : '<b>Nat</b> <span class="tx">gg</span>'}</span>`,
              e[0],
            ),
          ),
      ).replace('"tiles"', '"tiles fxs"'));
const platformTiles = () =>
  tiles(
    4,
    PLATS.map(
      ([p, n]) =>
        `<button class="tile" data-plat="${p}" style="--pc:${MARKS.p[p][0]}"><svg viewBox="0 0 24 24" fill="currentColor"><path fill-rule="evenodd" d="${MARKS.p[p][1]}"/></svg><span>${n}</span></button>`,
    ),
  );
// One channel with its switch: `attr` says which list it is in.
const channelRow = (platform, channel, attr, key) =>
  `<div class="row"><span class="chan" style="--pc:${MARKS.p[platform][0]}"><svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path fill-rule="evenodd" d="${MARKS.p[platform][1]}"/></svg><b translate="no">${esc(channel)}</b></span><button class="flip" role="switch" data-${attr}="${esc(key)}" aria-label="${esc(channel)}"></button></div>`;
// With several channels of your own on one platform, each can be left out.
const ownRows = () => {
  const several = ownRead.filter(c => ownRead.some(o => o !== c && o.platform === c.platform));
  return several.length
    ? field('Your channels', several.map(c => channelRow(c.platform, c.channel, 'chan', c.key)).join(''))
    : '';
};
// The chats added on the side, a friend's say: each shows here only once it is switched on.
const extraRows = () =>
  extrasRead.length
    ? field(
        'Other channels',
        extrasRead.map(c => channelRow(c.platform, c.channel, 'also', `${c.platform}:${c.channel}`)).join(''),
      )
    : '';
const deletedTiles = () =>
  tiles(3, [
    tile({ deleted: 'vanish' }, demo(N('#ff8a5c', 'Nat', 'nice'), '&nbsp;'), 'Remove it'),
    tile(
      { deleted: 'note' },
      demo(N('#ff8a5c', 'Nat', 'nice'), N('#c79bff', 'xo', '<em>deleted</em>')),
      'Say so',
    ),
    tile(
      { deleted: 'cover' },
      demo(
        N('#ff8a5c', 'Nat', 'nice'),
        N(
          '#c79bff',
          'xo',
          '<span style="background:#8a93a1;border-radius:2px;color:transparent">followers</span>',
        ),
      ),
      'Cover it',
    ),
  ]);
const PANELS = {
  layout: ['Layout', () => layoutPanel()],
  platforms: [
    'Platforms',
    () =>
      field('Your chats', platformTiles()) +
      ownRows() +
      extraRows() +
      (chatsRead
        ? '<button class="btn wide" data-chats>' + (chatsRead.length ? 'Add another channel' : 'Connect your chats') + '</button>'
        : '') +
      flip('icons', 'Show their icons') +
      field(
        'Make each one different',
        tiles(2, [
          `<button class="tile" data-each="tint"><span class="four">${PLATS.map(([p]) => `<i style="background:${MARKS.p[p][0]}"></i>`).join('')}</span><span>Their own colors</span></button>`,
          `<button class="tile" data-each="entry"><span class="four move">${PLATS.map(([p]) => `<i style="background:${MARKS.p[p][0]}"></i>`).join('')}</span><span>Their own motion</span></button>`,
        ]),
      ) +
      '<p class="hint">For more, press <b>Everyone</b> in Names, Text, Background or Motion and pick a platform.</p>',
  ],
  names: [
    'Names',
    () =>
      tiles(3, [
        tile(
          { names: 'own' },
          demo('<b style="color:#ff8a5c">Nat</b>', '<b style="color:#c79bff">kova</b>'),
          'Their own',
        ),
        tile(
          { names: 'platform' },
          demo('<b style="color:#a970ff">Nat</b>', '<b style="color:#53fc18">kova</b>'),
          'By platform',
        ),
        tile(
          { names: 'one' },
          demo('<b style="color:var(--one)">Nat</b>', '<b style="color:var(--one)">kova</b>'),
          'One color',
        ),
      ]) +
      field('Color', swatches('one', ['#5ac8fa', '#ffd166', '#ff7aa8', '#7dffa1', '#c2553a', '#ffffff'])) +
      (who === 'all'
        ? (S.flow === 'seats' ? '' : flip('up', 'Name above the message')) +
          flip('badges', 'Mod, VIP and sub icons') +
          flip('icons', 'Platform icons')
        : ''),
  ],
  text: [
    'Text',
    () =>
      tiles(
        3,
        FONTS.map((f, i) =>
          tile({ font: i }, `<span class="aa" style='font-family:${f[1]}'>Aa</span>`, f[0]),
        ),
      ) +
      slide('s', 'Size', 18, 64) +
      slide('w', 'Thin to bold', 400, 800, 50) +
      field(
        'Color',
        swatches(
          'ink',
          INKS,
          `<button class="auto" data-set='{"ink":"auto"}' title="Dark or light, whatever reads best" aria-label="Automatic">A</button>`,
        ),
      ) +
      (who === 'all' && !/row|ticker/.test(S.flow) ? flip('big', 'Bigger when it is only emotes') : ''),
  ],
  back: [
    'Background',
    () =>
      (who !== 'all'
        ? ''
        : tiles(5, [
            tile({ bg: 'none' }, demo(N('#ff8a5c', 'Nat', 'nice'), N('#8df08a', 'kova', 'gg')), 'None'),
            tile(
              { bg: 'bubble' },
              demo(
                `<span style="background:#fff2;border-radius:5px;padding:1px 5px">${N('#ff8a5c', 'Nat', 'nice')}</span>`,
                `<span style="background:#fff2;border-radius:5px;padding:1px 5px">${N('#8df08a', 'kova', 'gg')}</span>`,
              ),
              'Bubbles',
            ),
            tile(
              { bg: 'lines' },
              demo(
                '<span style="background:#fff2;padding:1px 4px">Nat nice</span>',
                '<span style="background:#fff2;padding:1px 4px">one</span>',
              ),
              'Per line',
            ),
            tile(
              { bg: 'panel' },
              `<div class="mini" style="background:#fff2;border-radius:6px"><div>${N('#ff8a5c', 'Nat', 'nice')}</div><div>${N('#8df08a', 'kova', 'gg')}</div></div>`,
              'Panel',
            ),
            tile(
              { bg: 'liquid' },
              '<svg class="wet" viewBox="0 0 44 28"><path d="M4 9a6 6 0 0 1 6-6h24a6 6 0 0 1 4 10c4 1 4 4 3 7a6 6 0 0 1-6 5H10a6 6 0 0 1-3-11 6 6 0 0 1-3-5z" fill="url(#lqt)"/><defs><linearGradient id="lqt" x2="0" y2="1"><stop offset=".3" stop-color="#ff8a5c"/><stop offset=".7" stop-color="#8df08a"/></linearGradient></defs></svg>',
              'Liquid' + GPU,
            ),
          ])) +
      toneField() +
      (liquid() && who === 'all' ? slide('melt', 'Bubbles apart to merged', 1, 30) : '') +
      slide('op', 'See-through to solid', 0, 1, 0.02) +
      slide('r', 'Corners', 0, 40) +
      field(
        'Edge',
        tiles(
          4,
          EDGE_NAMES.map(([v, l]) =>
            tile(
              { fx: v },
              `<span class="edge e-${v}">${v === 'tag' ? '<b>Nat</b>' : v === 'term' ? '&gt; gg' : ''}</span>`,
              l,
            ),
          ),
        ),
      ) +
      edgePanel(),
  ],
  motion: [
    'Motion',
    () =>
      (who === 'all' ? moveDial() : '') +
      `<div class="mos">${MO.map(([v, l]) => `<button class="mo" data-seg="${v}" aria-expanded="${seg === v}"><span>${l}</span><i data-mo="${v}"></i>${I('chevron-down')}</button>${seg === v ? `<div class="mob" data-v="${v}">${moTiles(v)}</div>` : ''}`).join('')}</div>` +
      slide('pace', 'Slow to fast', 0.5, 1.8, 0.05),
  ],
  msgs: [
    'Who and what shows',
    () =>
      field(
        'Who shows',
        tiles(3, [
          tile({ from: 'all' }, '', 'Everyone'),
          tile({ from: 'subs' }, '', 'Subs and up'),
          tile({ from: 'vips' }, '', 'VIPs and mods'),
        ]),
      )
        .replaceAll('class="tile"', 'class="tile low"')
        .replace('class="f"', 'class="f top"') +
      field(
        'Replies',
        tiles(2, [
          tile(
            { replies: 1 },
            demo('<i style="opacity:.6">↩ Rhen</i>', N('#6fd3c9', 'mirelle', '0.35')),
            'Show who to',
          ),
          tile({ replies: 0 }, demo(N('#6fd3c9', 'mirelle', '0.35')), 'Just the message'),
        ]),
      ) +
      flip('bots', 'Bots') +
      flip('cmds', 'Commands') +
      flip('links', 'Messages with links') +
      drop('ban', 'Never show messages with'),
  ],
  events: [
    'Events',
    () =>
      `<div class="evs">${Object.entries(EVENTS)
        .map(
          ([w, [n, e, on]]) =>
            `<div class="ev${S.ev[w] ? ' on' : ''}"><span class="gi">${I(e)}</span><span class="gt">${n}<i>${on.map(p => mark('p', p)).join('')}</i></span>${!S.ev[w] ? '' : `<button class="btn sm" data-own="${w}">Its look</button>`}<button class="flip" role="switch" data-ev="${w}" aria-label="${n}"></button></div>`,
        )
        .join('')}</div>`,
  ],
  deleted: [
    'Deleted messages',
    () =>
      `<p class="hint first">What viewers see when a mod removes a message.${
        chatsRead?.includes('tiktok') ? " <span>TikTok's stay: it doesn't tell InstantClone.</span>" : ''
      }</p>` +
      deletedTiles() +
      (S.deleted === 'vanish'
        ? field(
            'How it goes',
            tiles(
              3,
              ['strike', 'bonk', 'zap', 'burn', 'scatter', 'erase', 'shrink', 'fade'].map(v =>
                tile(
                  { gone: v },
                  '<span class="stub"><b>xo</b> <span class="tx">spam</span></span>',
                  GOES[v][0],
                ),
              ),
            ).replace('"tiles"', '"tiles fxs"'),
          )
        : '') +
      flip('hold', 'Give mods 4 seconds first', 'New messages wait, so bad ones never show.'),
  ],
  auto: ['Integrations', () => autoList()],
  feature: [
    'Featured message',
    () =>
      flip('on.feature', 'On this overlay', 'Tap a message in your chat dock or phone deck.') +
      field('Color', swatches('fcol', ['#6fd3c9', '#5ac8fa', '#ffd166', '#ff7aa8', '#a970ff', '#7dffa1'])) +
      field(
        'Shape',
        tiles(
          2,
          Object.entries(FEATS).map(([v, l]) => cardDemo({ flook: v }, l, 'feature', v)),
        ),
      ) +
      field(
        'Comes in',
        tiles(
          4,
          ['pop', 'rise', 'open', 'swing', 'zoom', 'whip', 'unfold', 'jelly'].map(v =>
            tile({ fcomes: v }, '<span class="stub">gg</span>', COMES[v][0]),
          ),
        ).replace('"tiles"', '"tiles fxs"'),
      ),
  ],
  vote: [
    'Chat vote',
    () =>
      flip('on.vote', 'On this overlay', 'Only while one is running.') +
      '<button class="btn wide" data-goto="auto">How to start a vote</button>' +
      field('Color', swatches('vcol', ['#3c86a8', '#a8436f', '#6a4fd0', '#2f8f5b', '#c2703a', '#ffd166'])) +
      field(
        'Shape',
        tiles(
          3,
          Object.entries(VOTES).map(([v, l]) => cardDemo({ vlook: v }, l, 'vote', v)),
        ),
      ) +
      field(
        'Results as',
        tiles(2, [tile({ count: 'percent' }, '', 'Percent'), tile({ count: 'votes' }, '', 'Votes')]),
      ).replaceAll('class="tile"', 'class="tile low"') +
      field(
        'When it ends',
        tiles(
          4,
          Object.entries(WINS).map(([v, l]) => tile({ vwin: v }, '', l)),
        ),
      ).replaceAll('class="tile"', 'class="tile low"'),
  ],
};
const IDLES = { none: 'Holds still', float: 'Floats', breathe: 'Breathes', sway: 'Sways', shine: 'Shines' },
  GONE_ONLY = ['strike', 'bonk', 'zap', 'burn'],
  lookName = n =>
    n.startsWith('mine') ? (S.mine.find(m => 'mine' + m.id === n) || {}).name || 'My style' : n;
const moveDial = () =>
  `<div class="dial"><div class="l">Movement<span data-out="move"></span></div><div class="seg">${Object.entries(
    MOVES,
  )
    .map(([v, [l]]) => `<button data-move="${v}">${l}</button>`)
    .join('')}</div></div>`;
// The panels whose settings can be for some messages only.
const SCOPED = ['names', 'text', 'back', 'motion'],
  hasEach = set =>
    Object.keys(set).every(p => S.only[p] && Object.keys(set[p]).every(x => S.only[p][x] === set[p][x]));
// What a click on the picture opens, when it has no panel of its own.
const PANEL_OF = { replies: 'msgs', bots: 'msgs', cmds: 'msgs', links: 'msgs' };
