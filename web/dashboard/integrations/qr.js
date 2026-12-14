// - QR code ------------------------------------------
// A QR code for the Phone deck's link, made here so the link (it holds a
// one-time code) never leaves this PC. Byte mode, error correction M,
// versions 1 to 10 (up to 213 bytes): the deck's link needs about 55.
// Follows ISO/IEC 18004; the steps are the standard ones: data bits,
// Reed-Solomon blocks, the fixed patterns, the zigzag, the best of 8 masks.

// Per version (index 1-10) at level M: [error codewords per block,
// blocks of the short length, short block data length, long blocks].
// Long blocks hold one more data codeword than short ones.
const QR_BLOCKS = [null,
  [10, 1, 16, 0], [16, 1, 28, 0], [26, 1, 44, 0], [18, 2, 32, 0], [24, 2, 43, 0],
  [16, 4, 27, 0], [18, 4, 31, 0], [22, 2, 38, 2], [22, 3, 36, 2], [26, 4, 43, 1]];
const QR_ALIGN = [null, [], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];
const QR_MAX_VERSION = 10;
// Level M's two format bits (00), the format BCH code, and its mask.
const QR_LEVEL_M = 0;
const QR_FORMAT_POLY = 0x537;
const QR_FORMAT_MASK = 0x5412;
const QR_VERSION_POLY = 0x1f25;
const QR_MODE_BYTE = 0b0100;
const QR_PAD = [0xec, 0x11];

function qrDataCodewords(version) {
  const [, short, len, long] = QR_BLOCKS[version];
  return short * len + long * (len + 1);
}

function qrBit(value, i) {
  return ((value >>> i) & 1) !== 0;
}

/** Multiply in GF(2^8) modulo x^8 + x^4 + x^3 + x^2 + 1. */
function qrMul(x, y) {
  let z = 0;
  for (let i = 7; i >= 0; i--) {
    z = (z << 1) ^ ((z >>> 7) * 0x11d);
    z ^= ((y >>> i) & 1) * x;
  }
  return z;
}

/** The Reed-Solomon generator polynomial of this degree, highest term dropped. */
function qrDivisor(degree) {
  const result = new Array(degree).fill(0);
  result[degree - 1] = 1;
  let root = 1;
  for (let i = 0; i < degree; i++) {
    for (let j = 0; j < degree; j++) {
      result[j] = qrMul(result[j], root);
      if (j + 1 < degree) result[j] ^= result[j + 1];
    }
    root = qrMul(root, 2);
  }
  return result;
}

function qrRemainder(data, divisor) {
  const result = divisor.map(() => 0);
  for (const b of data) {
    const factor = b ^ result.shift();
    result.push(0);
    divisor.forEach((coef, i) => { result[i] ^= qrMul(coef, factor); });
  }
  return result;
}

/** The text as data codewords: mode, length, bytes, terminator, padding. */
function qrDataBits(bytes, version) {
  const bits = [];
  const push = (value, count) => { for (let i = count - 1; i >= 0; i--) bits.push((value >>> i) & 1); };
  push(QR_MODE_BYTE, 4);
  push(bytes.length, version < 10 ? 8 : 16);
  bytes.forEach(b => push(b, 8));
  const capacity = qrDataCodewords(version) * 8;
  push(0, Math.min(4, capacity - bits.length));
  push(0, (8 - bits.length % 8) % 8);
  const words = [];
  for (let i = 0; i < bits.length; i += 8) words.push(bits.slice(i, i + 8).reduce((v, b) => v << 1 | b, 0));
  for (let i = 0; words.length < capacity / 8; i++) words.push(QR_PAD[i % 2]);
  return words;
}

/** Split into blocks, add each block's error words, and interleave them. */
function qrCodewords(data, version) {
  const [ecLen, short, len, long] = QR_BLOCKS[version];
  const divisor = qrDivisor(ecLen);
  const blocks = [];
  let at = 0;
  for (let i = 0; i < short + long; i++) {
    const size = i < short ? len : len + 1;
    const part = data.slice(at, at + size);
    at += size;
    blocks.push({ data: part, ec: qrRemainder(part, divisor) });
  }
  const out = [];
  for (let i = 0; i <= len; i++) blocks.forEach(b => { if (i < b.data.length) out.push(b.data[i]); });
  for (let i = 0; i < ecLen; i++) blocks.forEach(b => out.push(b.ec[i]));
  return out;
}

/** A blank grid with the finder, timing and alignment patterns drawn. */
function qrGrid(version) {
  const size = version * 4 + 17;
  const dark = Array.from({ length: size }, () => new Array(size).fill(false));
  const fixed = Array.from({ length: size }, () => new Array(size).fill(false));
  const set = (x, y, on) => { dark[y][x] = on; fixed[y][x] = true; };
  for (let i = 0; i < size; i++) {
    set(6, i, i % 2 === 0);
    set(i, 6, i % 2 === 0);
  }
  // Finders with their light separators.
  for (const [cx, cy] of [[3, 3], [size - 4, 3], [3, size - 4]]) {
    for (let dy = -4; dy <= 4; dy++) {
      for (let dx = -4; dx <= 4; dx++) {
        const x = cx + dx, y = cy + dy;
        const ring = Math.max(Math.abs(dx), Math.abs(dy));
        if (x >= 0 && x < size && y >= 0 && y < size) set(x, y, ring !== 2 && ring !== 4);
      }
    }
  }
  const spots = QR_ALIGN[version];
  const last = spots.length - 1;
  spots.forEach((cy, i) => spots.forEach((cx, j) => {
    // Not over a finder's corner.
    if ((i === 0 && j === 0) || (i === 0 && j === last) || (i === last && j === 0)) return;
    for (let dy = -2; dy <= 2; dy++) {
      for (let dx = -2; dx <= 2; dx++) set(cx + dx, cy + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
    }
  }));
  qrFormat(dark, fixed, 0);
  if (version >= 7) qrVersionBits(dark, fixed, version);
  return { size, dark, fixed };
}

/** The format bits (level M, this mask), in both copies, and the dark module. */
function qrFormat(dark, fixed, mask) {
  const size = dark.length;
  const data = QR_LEVEL_M << 3 | mask;
  let rem = data;
  for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >>> 9) * QR_FORMAT_POLY);
  const bits = (data << 10 | rem) ^ QR_FORMAT_MASK;
  const set = (x, y, on) => { dark[y][x] = on; fixed[y][x] = true; };
  for (let i = 0; i <= 5; i++) set(8, i, qrBit(bits, i));
  set(8, 7, qrBit(bits, 6));
  set(8, 8, qrBit(bits, 7));
  set(7, 8, qrBit(bits, 8));
  for (let i = 9; i < 15; i++) set(14 - i, 8, qrBit(bits, i));
  for (let i = 0; i < 8; i++) set(size - 1 - i, 8, qrBit(bits, i));
  for (let i = 8; i < 15; i++) set(8, size - 15 + i, qrBit(bits, i));
  set(8, size - 8, true);
}

function qrVersionBits(dark, fixed, version) {
  const size = dark.length;
  let rem = version;
  for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >>> 11) * QR_VERSION_POLY);
  const bits = version << 12 | rem;
  for (let i = 0; i < 18; i++) {
    const a = size - 11 + i % 3, b = Math.floor(i / 3);
    dark[b][a] = qrBit(bits, i);
    dark[a][b] = qrBit(bits, i);
    fixed[b][a] = fixed[a][b] = true;
  }
}

/** Codewords into the free cells, two columns at a time, snaking up and down. */
function qrPlace(grid, words) {
  const { size, dark, fixed } = grid;
  let i = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    const upward = ((right + 1) & 2) === 0;
    for (let step = 0; step < size; step++) {
      const y = upward ? size - 1 - step : step;
      for (let j = 0; j < 2; j++) {
        const x = right - j;
        if (fixed[y][x] || i >= words.length * 8) continue;
        dark[y][x] = qrBit(words[i >>> 3], 7 - (i & 7));
        i++;
      }
    }
  }
}

const QR_MASKS = [
  (x, y) => (x + y) % 2 === 0,
  (x, y) => y % 2 === 0,
  (x, y) => x % 3 === 0,
  (x, y) => (x + y) % 3 === 0,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
  (x, y) => x * y % 2 + x * y % 3 === 0,
  (x, y) => (x * y % 2 + x * y % 3) % 2 === 0,
  (x, y) => ((x + y) % 2 + x * y % 3) % 2 === 0,
];

function qrMasked(grid, mask) {
  const dark = grid.dark.map((row, y) => row.map((on, x) => (grid.fixed[y][x] ? on : on !== QR_MASKS[mask](x, y))));
  qrFormat(dark, grid.fixed.map(row => row.slice()), mask);
  return dark;
}

/** The standard penalty: long runs, 2x2 blocks, finder look-alikes, dark balance. */
function qrPenalty(dark) {
  const size = dark.length;
  let score = 0;
  const lines = [];
  for (let i = 0; i < size; i++) {
    lines.push(dark[i]);
    lines.push(dark.map(row => row[i]));
  }
  const finderLike = [true, false, true, true, true, false, true];
  for (const line of lines) {
    let run = 1;
    for (let i = 1; i <= size; i++) {
      if (i < size && line[i] === line[i - 1]) { run++; continue; }
      if (run >= 5) score += run - 2;
      run = 1;
    }
    for (let i = 0; i + 7 <= size; i++) {
      if (!finderLike.every((on, k) => line[i + k] === on)) continue;
      const lightBefore = i >= 4 && [1, 2, 3, 4].every(k => !line[i - k]);
      const lightAfter = i + 11 <= size && [7, 8, 9, 10].every(k => !line[i + k]);
      if (lightBefore || lightAfter) score += 40;
    }
  }
  for (let y = 0; y + 1 < size; y++) {
    for (let x = 0; x + 1 < size; x++) {
      const on = dark[y][x];
      if (dark[y][x + 1] === on && dark[y + 1][x] === on && dark[y + 1][x + 1] === on) score += 3;
    }
  }
  const total = size * size;
  const darkCount = dark.reduce((n, row) => n + row.filter(Boolean).length, 0);
  score += Math.floor(Math.abs(darkCount * 20 - total * 10) / total) * 10;
  return score;
}

/** The QR code for `text` as rows of booleans (true is dark), or null when it is too long. */
function qrEncode(text) {
  const bytes = Array.from(new TextEncoder().encode(text));
  let version = 1;
  // Mode and length take 12 bits (20 from version 10), then the bytes.
  while (version <= QR_MAX_VERSION && (version < 10 ? 12 : 20) + bytes.length * 8 > qrDataCodewords(version) * 8) version++;
  if (version > QR_MAX_VERSION) return null;
  const grid = qrGrid(version);
  qrPlace(grid, qrCodewords(qrDataBits(bytes, version), version));
  let best = null, bestScore = Infinity;
  for (let mask = 0; mask < QR_MASKS.length; mask++) {
    const dark = qrMasked(grid, mask);
    const score = qrPenalty(dark);
    if (score < bestScore) { best = dark; bestScore = score; }
  }
  return best;
}

/** The QR code as an SVG with a 4-module quiet zone, or '' when the text is too long. */
function qrSvg(text, label) {
  const dark = qrEncode(text);
  if (!dark) return '';
  const quiet = 4, size = dark.length + quiet * 2;
  let path = '';
  dark.forEach((row, y) => row.forEach((on, x) => { if (on) path += `M${x + quiet} ${y + quiet}h1v1h-1z`; }));
  return `<svg viewBox="0 0 ${size} ${size}" shape-rendering="crispEdges" role="img" aria-label="${label}">`
    + `<rect width="${size}" height="${size}" fill="#fff"/><path d="${path}" fill="#07080a"/></svg>`;
}
