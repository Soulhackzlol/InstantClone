// Key themes. A theme turns a face (what a key says and which state colour
// it carries, from actions.js) into SVG with its own frame, lettering,
// icons, progress meter and way of changing state.
//
// The SVG sticks to what both key renderers draw (Elgato's, and Stream
// Dock's Qt one): rect, path, circle, text and rgb() colours. No '#' (it
// would end the data URL), no opacity, gradients, filters or clip paths.
//
// face fields (roles are live, filling, cut, accent, and key: an
// Integration key's own colour, from its Deck key step):
//   label, value | glyph, caption   the three rows
//   labelAsTyped   the label is a name the streamer typed: never re-cased
//   solid          role: the key is "on" in that colour
//   accent         role for the label: what the key is busy with
//   outline        role: an emphasised border
//   dot            role | 'muted': a status dot before the label
//   valueMuted     the value is greyed out: nothing to do here
//   valueTone      role for the value or picture
//   captionStrong  the caption in full text colour
//   progress       0..1, with progressTone (role | 'ink') and glow (0..1)
//   urgent         a caption every theme shows (press again, disarm, not now)
//   captionTone    role for an urgent caption
'use strict';

const { mixColor } = require('./motion');
const { PIXEL_FONT, PIXEL_GLYPHS } = require('./pixels');

const SIZE = 144;
const INSET = 5;
const EDGE = SIZE - INSET;
const LIGHT_INK = 'rgb(250,250,250)';
const DARK_INK = 'rgb(12,14,18)';

/** '#34c759' -> 'rgb(52,199,89)'; anything else -> null. */
function hexToRgb(hex) {
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(String(hex || '').trim());
  return match ? `rgb(${match.slice(1).map((pair) => parseInt(pair, 16)).join(',')})` : null;
}

/** Dark words on a light colour, light words on a dark one. */
function inkOn(color) {
  const match = /rgb\((\d+),(\d+),(\d+)\)/.exec(color || '');
  if (!match) return DARK_INK;
  const [r, g, b] = match.slice(1).map(Number);
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.55 ? DARK_INK : LIGHT_INK;
}

/* ---------- shapes ---------- */

/** A rounded square border as one path from top centre, clockwise. */
function borderPath(radius) {
  const r = radius;
  return [
    `M ${SIZE / 2} ${INSET}`, `H ${EDGE - r}`, `A ${r} ${r} 0 0 1 ${EDGE} ${INSET + r}`,
    `V ${EDGE - r}`, `A ${r} ${r} 0 0 1 ${EDGE - r} ${EDGE}`, `H ${INSET + r}`,
    `A ${r} ${r} 0 0 1 ${INSET} ${EDGE - r}`, `V ${INSET + r}`,
    `A ${r} ${r} 0 0 1 ${INSET + r} ${INSET}`, 'Z',
  ].join(' ');
}

function borderLength(radius) {
  return 4 * (SIZE - 2 * INSET - 2 * radius) + 2 * Math.PI * radius;
}

/** The same rounded square as points, for cutting it at a level. */
function outlinePoints(radius) {
  const points = [];
  const corners = [
    [EDGE - radius, INSET + radius, -90], [EDGE - radius, EDGE - radius, 0],
    [INSET + radius, EDGE - radius, 90], [INSET + radius, INSET + radius, 180],
  ];
  for (const [cx, cy, start] of corners) {
    for (let step = 0; step <= 8; step += 1) {
      const angle = ((start + (90 * step) / 8) * Math.PI) / 180;
      points.push([cx + radius * Math.cos(angle), cy + radius * Math.sin(angle)]);
    }
  }
  return points;
}

/** The part of a closed outline on one side of `level` (one-edge polygon clip). */
function cutAt(points, level, keepsBelow) {
  const isKept = ([, y]) => (keepsBelow ? y >= level : y <= level);
  const kept = [];
  for (let i = 0; i < points.length; i += 1) {
    const a = points[(i + points.length - 1) % points.length];
    const b = points[i];
    if (isKept(a) !== isKept(b)) {
      const t = (level - a[1]) / (b[1] - a[1]);
      kept.push([a[0] + (b[0] - a[0]) * t, level]);
    }
    if (isKept(b)) kept.push(b);
  }
  return kept;
}

function cutBelow(points, level) {
  return cutAt(points, level, true);
}

function cutAbove(points, level) {
  return cutAt(points, level, false);
}

function pathOf(points) {
  return `M ${points.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join(' L ')} Z`;
}

/* ---------- lettering ---------- */

/** Largest size up to `max` at which `text` fits `width` (em = glyph width share). */
function fitFontSize(text, max, width, em) {
  const length = Math.max(1, String(text || '').length);
  return Math.min(max, Math.floor(width / (length * em)));
}

/** Text as SVG character data: an '&' or '<' would break the picture. */
function escapeXml(text) {
  return String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function textAt(text, x, y, style) {
  if (!text) return '';
  const size = fitFontSize(text, style.size, style.width || 120, style.em);
  const spacing = style.spacing ? ` letter-spacing="${style.spacing}"` : '';
  const italic = style.italic ? ' font-style="italic"' : '';
  return `<text x="${x}" y="${y}" font-family="${style.font}" text-anchor="${style.anchor || 'middle'}" font-size="${size}" ` +
    `font-weight="${style.weight}"${spacing}${italic} fill="${style.color}">${escapeXml(text)}</text>`;
}

/** 'CUT NOW' -> 'Cut now'. */
function sentenceCase(text) {
  const lower = String(text || '').toLowerCase();
  return lower.charAt(0).toUpperCase() + lower.slice(1);
}

/** Text drawn as square pixels (pixels.js), centred on (cx, cy). */
function pixelText(text, cx, cy, color, maxSize) {
  const chars = String(text || '').toUpperCase().split('');
  const columns = chars.length * 6 - 1;
  // Half-pixel steps keep long words (DIRECTO) readable and clear of the frame.
  const size = Math.max(2, Math.min(maxSize, Math.floor((2 * 106) / columns) / 2));
  const left = cx - (columns * size) / 2;
  const top = cy - (7 * size) / 2;
  const rects = [];
  chars.forEach((char, index) => {
    const rows = PIXEL_FONT[char] || PIXEL_FONT[' '];
    rows.forEach((row, y) => runsOf(row).forEach(([start, length]) => {
      const x = left + (index * 6 + start) * size;
      rects.push(`<rect x="${x.toFixed(1)}" y="${(top + y * size).toFixed(1)}" width="${length * size}" height="${size}" fill="${color}"/>`);
    }));
  });
  return rects.join('');
}

/** Pixel picture (pixels.js) centred on (cx, cy). */
function pixelPicture(rows, cx, cy, color, size) {
  const left = cx - (rows[0].length * size) / 2;
  const top = cy - (rows.length * size) / 2;
  return rows.map((row, y) => runsOf(row).map(([start, length]) =>
    `<rect x="${left + start * size}" y="${top + y * size}" width="${length * size}" height="${size}" fill="${color}"/>`).join('')).join('');
}

/** '0110' -> [[1, 2]]: runs of lit pixels as [start, length]. */
function runsOf(row) {
  const runs = [];
  let start = -1;
  for (let i = 0; i <= row.length; i += 1) {
    if (row[i] === '1' && start < 0) start = i;
    if (row[i] !== '1' && start >= 0) { runs.push([start, i - start]); start = -1; }
  }
  return runs;
}

/* ---------- icons ---------- */

/** Cut now (skip to live), cut after (a clock) and a bolt (Integration), filled or as lines. */
function vectorGlyph(name, color, cy, isLine) {
  const width = isLine ? 4 : 5.5;
  if (name === 'bolt') {
    // The dashboard's bolt (24 units) at 2.4x, centred on (72, cy).
    const points = [[13, 2], [4, 14], [11, 14], [10, 22], [19, 10], [12, 10]]
      .map(([x, y]) => `${(72 + (x - 11.5) * 2.4).toFixed(1)} ${(cy + (y - 12) * 2.4).toFixed(1)}`);
    return `<path d="M${points.join(' L')} Z" stroke="${color}" stroke-width="${isLine ? 4 : 3}" ` +
      `stroke-linejoin="round" fill="${isLine ? 'none' : color}"/>`;
  }
  if (name === 'cutNow') {
    const triangle = `<path d="M50 ${cy - 20} L82 ${cy} L50 ${cy + 20} Z" stroke="${color}" stroke-width="${isLine ? 4 : 5}" ` +
      `stroke-linejoin="round" fill="${isLine ? 'none' : color}"/>`;
    const bar = isLine
      ? `<path d="M90 ${cy - 21} V ${cy + 21}" stroke="${color}" stroke-width="4" stroke-linecap="round"/>`
      : `<rect x="86" y="${cy - 22}" width="9" height="44" rx="3" fill="${color}"/>`;
    return triangle + bar;
  }
  return `<circle cx="72" cy="${cy + 2}" r="22" fill="none" stroke="${color}" stroke-width="${width}"/>` +
    `<path d="M72 ${cy + 2} V ${cy - 11} M72 ${cy + 2} L82 ${cy + 8}" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round"/>` +
    `<path d="M65 ${cy - 26} H79" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round"/>`;
}

/* ---------- colours ---------- */

/**
 * The plain mapping from a face to colours, which most themes use as is:
 * a solid key fills with its colour, others stay on the background with
 * the state colour on the label, border or meter.
 */
function styleFace(face, palette, base) {
  // 'ink' is the key's own text colour: dark on a light lit key, light on a dark one.
  const ink = face.solid ? inkOn(palette[face.solid]) : base.text;
  const tone = (role) => (role === 'muted' ? base.muted : role === 'ink' ? ink : palette[role]);
  const styled = { ...face, fill: base.background, edge: base.edge, labelColor: base.muted,
    valueColor: base.text, captionColor: base.muted };
  if (face.solid) {
    const color = palette[face.solid];
    Object.assign(styled, { fill: color, edge: color, labelColor: ink, valueColor: ink, captionColor: ink });
  } else {
    if (face.accent) styled.labelColor = palette[face.accent];
    if (face.outline) styled.edge = palette[face.outline];
    else if (face.progress !== undefined) styled.edge = base.track;
    if (face.valueTone) styled.valueColor = palette[face.valueTone];
    if (face.valueMuted) styled.valueColor = base.muted;
    if (face.captionStrong) styled.captionColor = base.text;
  }
  if (face.dot) styled.dotColor = tone(face.dot);
  if (face.progress !== undefined) {
    const color = tone(face.progressTone);
    styled.progressColor = face.glow === undefined ? color : mixColor(base.track, color, face.glow);
  }
  if (face.urgent) styled.captionColor = face.captionTone ? palette[face.captionTone] : styled.solid ? styled.captionColor : base.text;
  return styled;
}

/** Colours a styled face may leave unset, so any two faces can blend. */
function blendDefaults(base) {
  return { fill: base.background, edge: base.edge, labelColor: base.muted, valueColor: base.text,
    captionColor: base.muted, tally: base.track };
}

/**
 * Fade a face's words toward its fill and lift them, for a glide's
 * outgoing / incoming halves. Returns { face, shift } pairs to draw.
 */
function contentLayers(face) {
  if (!face.outgoing || face.mix >= 1) return [{ face, fade: 0, shift: 0 }];
  return [
    { face: face.outgoing, fade: Math.min(1, face.mix * 2), shift: Math.round(-6 * face.mix) },
    { face, fade: 1 - Math.max(0, face.mix * 2 - 1), shift: Math.round(6 * (1 - face.mix)) },
  ];
}

function faded(color, fill, fade) {
  return mixColor(color, fill, fade);
}

/* ---------- themes ---------- */

const STUDIO_FONT = 'Segoe UI, Helvetica, Arial, sans-serif';

/** Studio: the InstantClone look. A border that fills like a clock. */
const studio = {
  id: 'studio',
  colors: { live: '#34c759', filling: '#ffb020', cut: '#ff5449', accent: '#5ac8fa' },
  base: { background: 'rgb(17,20,26)', edge: 'rgb(42,47,58)', track: 'rgb(34,38,47)',
    text: 'rgb(238,241,246)', muted: 'rgb(132,138,152)' },
  change: { kind: 'glide', ms: 260 },
  draw(face) {
    const radius = 22;
    const path = borderPath(radius);
    const parts = [`<rect width="${SIZE}" height="${SIZE}" fill="${DARK_INK}"/>`,
      `<path d="${path}" fill="${face.fill}" stroke="${face.edge}" stroke-width="3"/>`];
    if (face.progress !== undefined) {
      const length = clamp(face.progress) * borderLength(radius);
      parts.push(`<path d="${path}" fill="none" stroke="${this.base.track}" stroke-width="7"/>`,
        `<path d="${path}" fill="none" stroke="${face.progressColor}" stroke-width="7" stroke-linecap="round" ` +
        `stroke-dasharray="${length.toFixed(1)} ${borderLength(radius).toFixed(1)}"/>`);
    }
    for (const layer of contentLayers(face)) parts.push(roundRows(layer, face.fill, { font: STUDIO_FONT }));
    return parts.join('');
  },
};

/**
 * The three rows as Studio and Glass set them: small label, big value or
 * icon, caption. `options.font`, `options.labelCase`, `options.weight`.
 */
function roundRows({ face, fade, shift }, fill, options) {
  const color = (value) => faded(value, fill, fade);
  const label = options.labelCase === 'sentence' && !face.labelAsTyped ? sentenceCase(face.label) : face.label || '';
  const parts = [];
  const labelX = face.dot ? SIZE / 2 + 8 : SIZE / 2;
  if (face.dot) {
    const width = Math.min(100, label.length * 12);
    parts.push(`<circle cx="${(labelX - width / 2 - 9).toFixed(1)}" cy="${31 + shift}" r="4.5" fill="${color(face.dotColor)}"/>`);
  }
  parts.push(textAt(label, labelX, 37 + shift, { font: options.font, size: 17, width: face.dot ? 100 : 118,
    em: options.labelCase === 'sentence' ? 0.6 : 0.72, weight: 700, spacing: options.labelCase === 'sentence' ? 0 : 1.2,
    color: color(face.labelColor) }));
  if (face.glyph) parts.push(vectorGlyph(face.glyph, color(face.valueColor), 76 + shift, false));
  else {
    const size = fitFontSize(face.value, 46, 122, 0.66);
    const y = Math.round(92 - (46 - size) * 0.35) + shift;
    parts.push(textAt(face.value, SIZE / 2, y, { font: options.font, size: 46, width: 122, em: 0.66,
      weight: options.weight || 700, color: color(face.valueColor) }));
  }
  parts.push(textAt(face.caption, SIZE / 2, 122 + shift, { font: options.font, size: 17, width: 124, em: 0.54,
    weight: 600, color: color(face.captionColor) }));
  return parts.join('');
}

const GLASS_FONT = 'Segoe UI Variable Display, Segoe UI, SF Pro Display, Helvetica, sans-serif';

/** Glass: glossy keys, a liquid level with a moving wave, slow glides. */
const glass = {
  id: 'glass',
  colors: { live: '#4cd98a', filling: '#ffc65c', cut: '#ff6b81', accent: '#7cc8ff' },
  base: { background: 'rgb(24,29,40)', edge: 'rgb(62,72,92)', track: 'rgb(44,51,67)',
    text: 'rgb(244,247,252)', muted: 'rgb(146,156,176)' },
  change: { kind: 'glide', ms: 380 },
  style(face, palette) {
    const styled = styleFace(face, palette, this.base);
    // The liquid rises behind the bottom line: a muted caption would sink into it.
    if (face.progress !== undefined && !face.urgent) styled.captionColor = mixColor(this.base.muted, this.base.text, 0.7);
    return styled;
  },
  draw(face, time) {
    const radius = 30;
    const points = outlinePoints(radius);
    const parts = [`<rect width="${SIZE}" height="${SIZE}" fill="rgb(9,11,16)"/>`,
      `<path d="${borderPath(radius)}" fill="${face.fill}"/>`];
    // Gloss: the top of the key a shade lighter (under the liquid, which
    // can't be see-through on these decks), with a bright rim.
    parts.push(`<path d="${pathOf(cutAbove(points, 60))}" ` +
      `fill="${mixColor(face.fill, 'rgb(255,255,255)', face.solid ? 0.14 : 0.05)}"/>`);
    if (face.progress !== undefined) parts.push(liquid(points, clamp(face.progress), face, time));
    parts.push(`<path d="${borderPath(radius)}" fill="none" stroke="${mixColor(face.edge, 'rgb(255,255,255)', 0.12)}" stroke-width="2"/>`,
      `<path d="M ${INSET + radius} ${INSET + 1.5} H ${EDGE - radius}" stroke="${mixColor(face.fill, 'rgb(255,255,255)', 0.35)}" ` +
      'stroke-width="2" stroke-linecap="round"/>');
    for (const layer of contentLayers(face)) {
      parts.push(roundRows(layer, face.fill, { font: GLASS_FONT, labelCase: 'sentence', weight: 600 }));
    }
    return parts.join('');
  },
};

/** The liquid body under a wavy surface that drifts with time. */
function liquid(points, progress, face, time) {
  if (progress <= 0) return '';
  const level = EDGE - progress * (EDGE - INSET);
  // On a lit key the liquid is a shade, not a second colour.
  const depth = face.solid ? 0.22 : 0.45;
  const bodyColor = mixColor(face.fill, face.progressColor, depth);
  const below = cutBelow(points, level);
  if (progress >= 1) return `<path d="${pathOf(below)}" fill="${bodyColor}"/>`;
  // The outline below the level runs from the right wall round to the left
  // one; the wave closes it from left to right, so the body's top IS the wave.
  const xs = below.filter(([, y]) => Math.abs(y - level) < 0.01).map(([x]) => x);
  const left = Math.min(...xs);
  const right = Math.max(...xs);
  const phase = (time || 0) / 420;
  const wave = [];
  for (let x = left; x < right; x += 6) wave.push([x, level + 2.2 * Math.sin(x / 11 + phase)]);
  wave.push([right, level + 2.2 * Math.sin(right / 11 + phase)]);
  const body = `<path d="${pathOf(below.concat(wave))}" fill="${bodyColor}"/>`;
  // A thin, softened surface on that same edge: it often crosses the number.
  const surface = mixColor(face.progressColor, face.fill, 0.25);
  return body + `<path d="M ${wave.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join(' L ')}" ` +
    `fill="none" stroke="${surface}" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/>`;
}

// Cambria and Charter draw lining numbers; Georgia's old-style ones bounce.
const PAPER_SERIF = 'Cambria, Charter, Times New Roman, serif';
const PAPER_SANS = 'Segoe UI, Helvetica Neue, Arial, sans-serif';
const PAPER_LEFT = 18;
const PAPER_RULE_Y = 44;

/**
 * Paper: a printed card. Full-bleed paper, everything set flush left like
 * a page: a tracked heading over a hairline rule (the rule is the meter),
 * a big serif number, an italic note. Lit keys are the card in colour.
 */
const paper = {
  id: 'paper',
  colors: { live: '#1f8a4c', filling: '#c2711a', cut: '#d0342c', accent: '#1f6fd1' },
  base: { background: 'rgb(242,241,237)', edge: 'rgb(28,28,30)', track: 'rgb(214,211,203)',
    text: 'rgb(20,20,22)', muted: 'rgb(116,114,108)' },
  change: { kind: 'cut' },
  draw(face) {
    const left = PAPER_LEFT;
    const right = SIZE - PAPER_LEFT;
    const parts = [`<rect width="${SIZE}" height="${SIZE}" fill="${face.fill}"/>`];
    const labelX = face.dot ? left + 13 : left;
    if (face.dot) parts.push(`<circle cx="${left + 4}" cy="28.5" r="4" fill="${face.dotColor}"/>`);
    parts.push(textAt(face.label, labelX, 33, { font: PAPER_SANS, size: 13, width: right - labelX, em: 0.72,
      weight: 700, spacing: 1.4, color: face.labelColor, anchor: 'start' }));
    parts.push(paperRule(face, this.base, left, right));
    if (face.glyph) {
      // Icons sit flush left with the words (the glyph is drawn centred at 72).
      parts.push(`<g transform="translate(${left + 22 - SIZE / 2} 0)">${vectorGlyph(face.glyph, face.valueColor, 82, true)}</g>`);
    } else {
      parts.push(textAt(face.value, left - 2, 100, { font: PAPER_SERIF, size: 48, width: right - left, em: 0.56,
        weight: 700, color: face.valueColor, anchor: 'start' }));
    }
    parts.push(textAt(face.caption, left, 126, { font: PAPER_SERIF, size: 17, width: right - left, em: 0.47,
      weight: face.solid || face.captionStrong || face.urgent ? 700 : 400, italic: true, color: face.captionColor, anchor: 'start' }));
    return parts.join('');
  },
};

/** The hairline under the heading: coloured when the key calls for you, filled as a meter when it counts. */
function paperRule(face, base, left, right) {
  const color = face.solid ? mixColor(face.fill, face.labelColor, 0.45) : face.outline ? face.edge : base.track;
  const rule = `<path d="M ${left} ${PAPER_RULE_Y} H ${right}" stroke="${color}" stroke-width="${face.outline ? 2.5 : 1.5}"/>`;
  if (face.progress === undefined) return rule;
  const end = left + clamp(face.progress) * (right - left);
  return rule + `<path d="M ${left} ${PAPER_RULE_Y} H ${end.toFixed(1)}" stroke="${face.progressColor}" stroke-width="4"/>`;
}

const BROADCAST_FONT = 'Bahnschrift SemiBold Condensed, Bahnschrift Condensed, Bahnschrift, Arial Narrow, Arial, sans-serif';

/** Broadcast: a control-room key. Tally strip, condensed type, LED meter, hard cuts. */
const broadcast = {
  id: 'broadcast',
  colors: { live: '#00d26a', filling: '#ffb000', cut: '#ff2b2b', accent: '#2f8cff' },
  base: { background: 'rgb(9,9,10)', edge: 'rgb(40,40,43)', track: 'rgb(32,32,35)',
    text: 'rgb(246,246,246)', muted: 'rgb(112,112,118)' },
  change: { kind: 'cut' },
  style(face, palette) {
    const styled = styleFace(face, palette, this.base);
    // On air is the strip, not the key: the key stays black like a monitor.
    const role = face.solid || face.accent || (face.dot && face.dot !== 'muted' ? face.dot : null);
    styled.tally = face.solid ? palette[face.solid] : role ? mixColor(this.base.background, palette[role], 0.32) : this.base.track;
    styled.labelColor = face.solid ? inkOn(styled.tally) : role ? palette[role] : this.base.muted;
    if (face.solid) Object.assign(styled, { fill: this.base.background, edge: palette[face.solid],
      valueColor: this.base.text, captionColor: this.base.text });
    if (face.urgent && !face.captionTone) styled.captionColor = this.base.text;
    return styled;
  },
  draw(face) {
    const parts = [`<rect width="${SIZE}" height="${SIZE}" fill="${face.fill}"/>`,
      `<path d="${borderPath(6)}" fill="none" stroke="${face.edge}" stroke-width="2.5"/>`,
      `<rect x="${INSET + 4}" y="${INSET + 4}" width="${SIZE - 2 * INSET - 8}" height="22" rx="3" fill="${face.tally}"/>`,
      textAt(face.label, SIZE / 2, INSET + 21, { font: BROADCAST_FONT, size: 15, width: 116, em: 0.5,
        weight: 700, spacing: 2, color: face.labelColor })];
    const hasMeter = face.progress !== undefined;
    if (face.glyph) parts.push(vectorGlyph(face.glyph, face.valueColor, 72, false));
    else parts.push(textAt(face.value, SIZE / 2, 92, { font: BROADCAST_FONT, size: 56, width: 124, em: 0.5,
      weight: 700, color: face.valueColor }));
    if (hasMeter) parts.push(ledMeter(clamp(face.progress), face.progressColor, this.base.track));
    parts.push(textAt(face.caption, SIZE / 2, hasMeter ? 113 : 124, { font: BROADCAST_FONT, size: 16, width: 120,
      em: 0.46, weight: 600, spacing: 1, color: face.captionColor }));
    return parts.join('');
  },
};

/** Ten LED segments along the bottom. */
function ledMeter(progress, color, track) {
  const lit = Math.round(progress * 10);
  const segments = [];
  for (let i = 0; i < 10; i += 1) {
    segments.push(`<rect x="${17 + i * 11}" y="121" width="9" height="9" rx="1.5" fill="${i < lit ? color : track}"/>`);
  }
  return segments.join('');
}

const ARCADE_FONT = 'Consolas, Menlo, Courier New, monospace';

/** Arcade: pixel numbers and icons, a block meter, scanlines, stepped changes. */
const arcade = {
  id: 'arcade',
  colors: { live: '#3dff8b', filling: '#ffd23d', cut: '#ff3d71', accent: '#3de0ff' },
  base: { background: 'rgb(15,11,26)', edge: 'rgb(62,46,100)', track: 'rgb(40,31,66)',
    text: 'rgb(240,236,255)', muted: 'rgb(128,116,170)' },
  // Colours step over in three hard frames, like an old console: no flashing.
  change: { kind: 'steps', ms: 300, steps: 3 },
  style(face, palette) {
    const styled = styleFace(face, palette, this.base);
    // "On" glows in its colour on the dark screen, it doesn't flood the key.
    if (face.solid) {
      const color = palette[face.solid];
      Object.assign(styled, { fill: mixColor(this.base.background, color, 0.16), edge: color, glow: true,
        labelColor: color, valueColor: color, captionColor: this.base.text });
    }
    if (face.outline) styled.glow = true;
    return styled;
  },
  draw(face) {
    const parts = [`<rect width="${SIZE}" height="${SIZE}" fill="${DARK_INK}"/>`,
      `<path d="${notchedPath(8)}" fill="${face.fill}"/>`];
    for (let y = INSET + 4; y < EDGE - 2; y += 6) {
      parts.push(`<rect x="${INSET + 3}" y="${y}" width="${SIZE - 2 * INSET - 6}" height="2" fill="${mixColor(face.fill, DARK_INK, 0.35)}"/>`);
    }
    if (face.glow) parts.push(`<path d="${notchedPath(8)}" fill="none" stroke="${mixColor(face.edge, face.fill, 0.55)}" stroke-width="8"/>`);
    parts.push(`<path d="${notchedPath(8)}" fill="none" stroke="${face.edge}" stroke-width="${face.glow ? 3 : 2.5}"/>`);
    const hasMeter = face.progress !== undefined;
    if (face.dot) parts.push(`<rect x="20" y="22" width="7" height="7" fill="${face.dotColor}"/>`);
    parts.push(textAt(face.label, SIZE / 2 + (face.dot ? 5 : 0), 31, { font: ARCADE_FONT, size: 14, width: face.dot ? 104 : 118,
      em: 0.6, weight: 700, spacing: 0.5, color: face.labelColor }));
    if (face.glyph) parts.push(pixelPicture(PIXEL_GLYPHS[face.glyph], SIZE / 2, 70, face.valueColor, 5));
    else parts.push(pixelText(face.value, SIZE / 2, 70, face.valueColor, 5));
    if (hasMeter) parts.push(blockMeter(clamp(face.progress), face.progressColor, this.base.track));
    parts.push(textAt(face.caption, SIZE / 2, hasMeter ? 111 : 122, { font: ARCADE_FONT, size: 14, width: 120,
      em: 0.6, weight: 700, color: face.captionColor }));
    return parts.join('');
  },
};

/** A square border with stepped corners, like a game's menu box. */
function notchedPath(notch) {
  const a = INSET;
  const b = EDGE;
  const n = notch;
  return `M ${a + n} ${a} H ${b - n} V ${a + n / 2} H ${b - n / 2} V ${a + n} H ${b} V ${b - n} H ${b - n / 2} ` +
    `V ${b - n / 2} H ${b - n} V ${b} H ${a + n} V ${b - n / 2} H ${a + n / 2} V ${b - n} H ${a} V ${a + n} ` +
    `H ${a + n / 2} V ${a + n / 2} H ${a + n} Z`;
}

/** Eight chunky blocks along the bottom. */
function blockMeter(progress, color, track) {
  const lit = Math.round(progress * 8);
  const blocks = [];
  for (let i = 0; i < 8; i += 1) {
    blocks.push(`<rect x="${18 + i * 14}" y="119" width="12" height="12" fill="${i < lit ? color : track}"/>`);
  }
  return blocks.join('');
}

function clamp(value) {
  return Math.max(0, Math.min(1, value));
}

const THEMES = { studio, broadcast, arcade, glass, paper };
const THEME_IDS = Object.keys(THEMES);

/** The theme for an id; Studio for anything unknown. */
function themeFor(id) {
  return THEMES[id] || studio;
}

/** A theme's state colours as rgb(), with the streamer's picks (hex) over its defaults. */
function paletteFor(theme, picks) {
  const palette = {};
  for (const [role, hex] of Object.entries(theme.colors)) {
    palette[role] = hexToRgb(picks && picks[role]) || hexToRgb(hex);
  }
  return palette;
}

/** Style a face for a theme: its own mapping, or the plain one. */
function styleFor(theme, face, palette) {
  return theme.style ? theme.style(face, palette) : styleFace(face, palette, theme.base);
}

// A pressed key sinks a little, like a real button (0.96, not less).
const PRESSED_SCALE = 0.96;

/** The whole key as an SVG document. */
function drawKey(theme, face, time) {
  const body = theme.draw(face, time);
  const offset = (SIZE * (1 - PRESSED_SCALE)) / 2;
  const content = face.pressed ? `<g transform="translate(${offset} ${offset}) scale(${PRESSED_SCALE})">${body}</g>` : body;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${SIZE}" height="${SIZE}" viewBox="0 0 ${SIZE} ${SIZE}">` +
    `${content}</svg>`;
}

/** Each theme's default colours (hex), for the settings panel. */
function themeColors() {
  return Object.fromEntries(THEME_IDS.map((id) => [id, THEMES[id].colors]));
}

module.exports = { THEME_IDS, themeFor, paletteFor, styleFor, blendDefaults, drawKey, themeColors, hexToRgb };
