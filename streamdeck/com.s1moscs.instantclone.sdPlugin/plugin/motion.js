// Movement between key faces, for themes that glide (see themes.js). When
// a key changes state (live -> filling -> delayed), its colours glide over
// and the old words fade out while the new ones slide in. Within one state
// (the fill counting up) faces update directly: no fade per number.
'use strict';

const COLOR_FIELDS = ['fill', 'edge', 'labelColor', 'valueColor', 'captionColor', 'tally'];
const CONTENT_FIELDS = ['label', 'value', 'caption', 'glyph', 'dot'];

function parseRgb(color) {
  const match = /rgb\((\d+),(\d+),(\d+)\)/.exec(color || '');
  return match ? match.slice(1).map(Number) : null;
}

/** Mix two rgb() colours; `t` 0 = from, 1 = to. Unknown colours snap. */
function mixColor(from, to, t) {
  const a = parseRgb(from);
  const b = parseRgb(to);
  if (!a || !b) return t < 0.5 ? from : to;
  const mixed = a.map((channel, i) => Math.round(channel + (b[i] - channel) * t));
  return `rgb(${mixed.join(',')})`;
}

/** Ease out: quick start, soft landing. */
function easeOut(t) {
  return 1 - Math.pow(1 - t, 3);
}

function sameContent(a, b) {
  return CONTENT_FIELDS.every((field) => a[field] === b[field]);
}

/**
 * The face partway from `from` to `to`. Colours blend; if the words
 * differ, the result carries the outgoing words for drawKey to fade out.
 * `defaults` fills colours a face leaves unset, so every pair can blend.
 */
function blendFaces(from, to, progress, defaults) {
  const t = easeOut(Math.max(0, Math.min(1, progress)));
  if (t >= 1) return to;
  const face = { ...to };
  for (const field of COLOR_FIELDS) {
    face[field] = mixColor(from[field] || defaults[field], to[field] || defaults[field], t);
  }
  if (!sameContent(from, to)) {
    face.outgoing = { ...from, labelColor: from.labelColor || defaults.labelColor };
    face.mix = t;
  }
  return face;
}

module.exports = { blendFaces, mixColor };
