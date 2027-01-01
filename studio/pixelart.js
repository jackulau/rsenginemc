/**
 * Original 16x16 pixel art for RSEngineMC Studio.
 *
 * Every tile here is computed from a few colours, noise and shapes written for this project. Nothing is traced,
 * sampled or copied from a game file or a resource pack, and nothing is downloaded.
 */

const TAU = Math.PI * 2;

/** Hash of a pixel and a seed, 0..1. */
export function pixelHash(x, y, seed) {
  let h = Math.imul(x + 1, 0x27d4eb2d) ^ Math.imul(y + 1, 0x165667b1) ^ Math.imul(Math.round(seed) + 7, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

const rand = pixelHash;

function seedOf(s) {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return (h >>> 0) % 9973;
}

/** Smooth noise that repeats every 16 pixels; `nx` and `ny` are cells per tile. */
function noise(x, y, nx, ny, seed) {
  const fx = (x / 16) * nx;
  const fy = (y / 16) * ny;
  const x0 = Math.floor(fx);
  const y0 = Math.floor(fy);
  const ease = (t) => t * t * (3 - 2 * t);
  const tx = ease(fx - x0);
  const ty = ease(fy - y0);
  const at = (i, j) => rand(((x0 + i) % nx + nx) % nx, ((y0 + j) % ny + ny) % ny, seed);
  const a = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
  const b = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
  return a + (b - a) * ty;
}

/** Shade a colour by `t` (-1 dark .. 1 light). Shadows lean cool and highlights lean warm. */
function tone([r, g, b], t) {
  const k = 1 + t;
  const c = (v, lean) => Math.max(0, Math.min(255, Math.round(v * k + lean * t)));
  return `rgb(${c(r, 10)},${c(g, 4)},${c(b, -8)})`;
}

const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);

class Tile {
  constructor(ctx) { this.ctx = ctx; }

  rect(x, y, w, h, color) { this.ctx.fillStyle = color; this.ctx.fillRect(x, y, w, h); return this; }

  dot(x, y, color) { return this.rect(x, y, 1, 1, color); }

  clear(x = 0, y = 0, w = 16, h = 16) { this.ctx.clearRect(x, y, w, h); return this; }

  each(fn) {
    for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const c = fn(x, y); if (c) this.dot(x, y, c); }
    return this;
  }

  /** Layered noise in a few flat tones. `layers` = [cellsX, cellsY, weight]. */
  grain(rgb, seed, { layers = [[4, 4, 1], [8, 8, 0.7], [16, 16, 0.5]], depth = 0.2, steps = 5 } = {}) {
    const total = layers.reduce((s, l) => s + l[2], 0);
    return this.each((x, y) => {
      let v = 0;
      layers.forEach(([nx, ny, w], i) => { v += noise(x, y, nx, ny, seed + i * 101) * w; });
      const q = Math.round(Math.max(0, Math.min(1, (v / total - 0.5) * 2.7 + 0.5)) * (steps - 1)) / (steps - 1);
      return tone(rgb, (q - 0.5) * 2 * depth);
    });
  }

  /** Small shaded lump, lit from the upper left. */
  lump(cx, cy, r, rgb, seed = 1, depth = 0.34) {
    for (let y = Math.floor(cy - r); y <= cy + r; y++) {
      for (let x = Math.floor(cx - r); x <= cx + r; x++) {
        const d = Math.hypot(x - cx, y - cy) + (rand(x, y, seed) - 0.5) * 0.7;
        if (d <= r) this.dot(x, y, tone(rgb, Math.max(-1, Math.min(1, -((x - cx) + (y - cy)) / (r * 2)) ) * depth));
      }
    }
    return this;
  }

  line(x0, y0, x1, y1, color) {
    const n = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0), 1);
    for (let i = 0; i <= n; i++) this.dot(Math.round(x0 + ((x1 - x0) * i) / n), Math.round(y0 + ((y1 - y0) * i) / n), color);
    return this;
  }

  /** Raised edge: light on top and left, dark below and right. */
  bevel(rgb, x = 0, y = 0, w = 16, h = 16, depth = 0.3) {
    this.rect(x, y, w, 1, tone(rgb, depth)).rect(x, y, 1, h, tone(rgb, depth));
    return this.rect(x, y + h - 1, w, 1, tone(rgb, -depth)).rect(x + w - 1, y, 1, h, tone(rgb, -depth));
  }
}

// bark, heartwood, leaf
const WOOD = {
  oak: [[104, 82, 50], [172, 138, 84], [72, 126, 44]],
  spruce: [[62, 42, 24], [122, 90, 54], [60, 92, 58]],
  birch: [[222, 220, 212], [204, 186, 130], [116, 148, 74]],
  jungle: [[90, 72, 30], [170, 122, 88], [56, 138, 34]],
  acacia: [[108, 102, 92], [180, 98, 54], [92, 128, 40]],
  dark_oak: [[62, 48, 28], [72, 48, 24], [54, 98, 30]],
  mangrove: [[86, 68, 42], [126, 58, 54], [74, 132, 48]],
  cherry: [[58, 34, 46], [226, 180, 172], [232, 160, 196]],
  pale_oak: [[92, 80, 76], [230, 218, 214], [122, 128, 118]],
  crimson: [[108, 30, 54], [124, 56, 82], [140, 12, 22]],
  warped: [[32, 84, 88], [52, 118, 116], [26, 130, 124]],
};

const ROCK = {
  stone: [126, 126, 128], deepslate: [80, 80, 86], deepslate_top: [84, 84, 90], netherrack: [104, 40, 40],
  blackstone: [44, 38, 46], blackstone_top: [46, 40, 48], smooth_basalt: [74, 74, 80], cobbled_deepslate: [78, 78, 84],
};

const ORE = {
  coal: [[40, 40, 46], 11], iron: [[216, 172, 142], 21], copper: [[212, 114, 78], 33], gold: [[250, 208, 66], 41],
  redstone: [[226, 24, 18], 57], emerald: [[34, 206, 100], 63], lapis: [[40, 82, 190], 71], diamond: [[96, 228, 222], 87],
  quartz: [[232, 224, 214], 93],
};

const SOIL = {
  dirt: [[134, 96, 66], [96, 68, 48]], coarse_dirt: [[118, 84, 58], [150, 130, 108]], rooted_dirt: [[142, 104, 76], [190, 158, 120]],
  farmland: [[140, 100, 68], [100, 70, 46]], farmland_moist: [[82, 54, 34], [56, 36, 22]], sand: [[218, 206, 162], [196, 182, 136]],
  red_sand: [[190, 104, 36], [162, 84, 26]], gravel: [[130, 126, 124], [88, 82, 82]], podzol_top: [[92, 62, 28], [124, 92, 40]],
  crimson_nylium: [[132, 32, 32], [176, 46, 44]], warped_nylium: [[42, 110, 100], [62, 156, 138]], mycelium_top: [[112, 100, 104], [146, 132, 140]],
};

const FLOWERS = {
  dandelion: ['tuft', [250, 212, 50]], poppy: ['cup', [220, 42, 32]], blue_orchid: ['orchid', [48, 170, 240]],
  allium: ['ball', [182, 110, 226]], azure_bluet: ['spray', [240, 242, 236]], red_tulip: ['tulip', [216, 44, 36]],
  orange_tulip: ['tulip', [238, 128, 34]], white_tulip: ['tulip', [232, 236, 232]], pink_tulip: ['tulip', [238, 170, 206]],
  oxeye_daisy: ['daisy', [244, 244, 240]], cornflower: ['tuft', [76, 110, 232]], lily_of_the_valley: ['bells', [246, 248, 246]],
  wither_rose: ['cup', [44, 38, 40]], torchflower: ['flame', [248, 134, 30]], closed_eyeblossom: ['cup', [110, 104, 108]],
  open_eyeblossom: ['daisy', [240, 142, 44]],
};

const STEM = [66, 128, 48];

function stem(t, top, x = 8, lean = 0) {
  for (let y = top; y < 16; y++) {
    const xx = Math.round(x + lean * Math.sin(((y - top) / (16 - top)) * Math.PI));
    t.dot(xx, y, tone(STEM, y % 3 === 0 ? 0.16 : -0.08));
  }
}

function leafPair(t, y, x = 8) {
  const hi = tone(STEM, 0.24);
  const lo = tone(STEM, -0.16);
  t.dot(x - 1, y, lo).dot(x - 2, y - 1, hi).dot(x - 3, y - 1, hi).dot(x + 1, y + 1, lo).dot(x + 2, y, hi).dot(x + 3, y, lo);
}

function flower(t, name) {
  const [shape, rgb] = FLOWERS[name];
  const s = seedOf(name);
  const c = (v) => tone(rgb, v);
  t.clear();
  if (shape === 'tuft') {
    stem(t, 8, 8, 1); leafPair(t, 13);
    for (let i = 0; i < 9; i++) {
      const a = (i / 9) * TAU;
      t.line(8, 6, Math.round(8 + Math.cos(a) * 2.6), Math.round(6 + Math.sin(a) * 2.2), c(i % 2 ? 0.1 : -0.2));
    }
    t.rect(8, 5, 1, 2, c(0.35));
  } else if (shape === 'cup') {
    stem(t, 7, 7, 1); leafPair(t, 12, 7);
    t.lump(7.4, 5, 2.9, rgb, s, 0.36).rect(7, 5, 2, 1, tone([40, 34, 34], 0)).dot(7, 4, c(0.45));
  } else if (shape === 'tulip') {
    stem(t, 7); leafPair(t, 13);
    t.rect(6, 3, 5, 4, c(0)).rect(7, 7, 3, 1, c(-0.3)).dot(6, 2, c(0.2)).dot(8, 2, c(0.3)).dot(10, 2, c(0.1));
    t.rect(8, 3, 1, 4, c(-0.18)).rect(6, 3, 1, 3, c(0.24));
  } else if (shape === 'daisy') {
    stem(t, 8, 8, -1); leafPair(t, 13);
    for (let i = 0; i < 8; i++) {
      const a = (i / 8) * TAU + 0.3;
      t.lump(8 + Math.cos(a) * 2.7, 5.4 + Math.sin(a) * 2.7, 0.9, rgb, s + i, 0.14);
    }
    t.rect(7, 5, 2, 2, '#e0a828').dot(7, 5, '#f6cf58');
  } else if (shape === 'ball') {
    stem(t, 8);
    t.lump(8, 4.6, 3.4, rgb, s, 0.3);
    for (let i = 0; i < 7; i++) t.dot(5 + ((rand(i, 1, s) * 7) | 0), 2 + ((rand(i, 2, s) * 6) | 0), c(0.35));
  } else if (shape === 'orchid') {
    stem(t, 5, 7, 2); leafPair(t, 14);
    for (const [x, y] of [[7, 3], [11, 5], [6, 8]]) t.rect(x - 1, y, 3, 1, c(0.1)).dot(x, y - 1, c(0.3)).dot(x, y + 1, c(-0.2)).dot(x, y, '#f4f0b8');
  } else if (shape === 'spray') {
    for (const [x, y] of [[4, 8], [8, 5], [12, 7], [6, 11], [11, 11]]) {
      t.line(8, 15, x, y + 1, tone(STEM, -0.05));
      t.rect(x - 1, y, 3, 1, c(0)).dot(x, y - 1, c(0.04)).dot(x, y + 1, c(-0.12)).dot(x, y, '#ecc63c');
    }
  } else if (shape === 'bells') {
    t.line(6, 15, 7, 4, tone(STEM, 0)).line(7, 4, 11, 3, tone(STEM, 0.1)).line(4, 15, 2, 8, tone(STEM, 0.2)).line(5, 15, 3, 9, tone(STEM, -0.1));
    for (const [x, y] of [[9, 5], [11, 4], [8, 8], [6, 6]]) t.rect(x, y, 2, 2, c(0)).dot(x + 1, y + 1, c(-0.18));
  } else {
    stem(t, 9); leafPair(t, 12); leafPair(t, 14);
    for (let y = 1; y < 9; y++) {
      const w = y < 3 ? 1 : y < 7 ? 3 : 2;
      for (let x = 0; x < w; x++) t.dot(8 - (w >> 1) + x, y, tone(mix([255, 226, 96], rgb, y / 8), rand(x, y, s) * 0.2 - 0.1));
    }
    t.dot(6, 8, '#3a9a8c').dot(10, 8, '#3a9a8c');
  }
  return true;
}

const CROWN = {
  oak: (x, y) => Math.hypot(x - 7.5, (y - 5.5) * 1.1) < 5, spruce: (x, y) => y < 13 && Math.abs(x - 7.5) < 0.7 + ((y % 4) + y * 0.55) * 0.62,
  birch: (x, y) => Math.hypot((x - 7.5) * 1.35, (y - 6) * 0.9) < 4.9, jungle: (x, y) => (y < 5 && Math.abs(x - 7.5) < 5.2 - Math.abs(y - 2)) || (y > 7 && y < 10 && Math.abs(x - 5) < 2.2),
  acacia: (x, y) => (y > 0 && y < 4 && Math.abs(x - 9) < 5) || (y > 5 && y < 8 && Math.abs(x - 4) < 3), dark_oak: (x, y) => y < 9 && y > 1 && Math.abs(x - 7.5) < 6 - Math.abs(y - 5) * 0.5,
  cherry: (x, y) => Math.hypot(x - 5, y - 6) < 3.4 || Math.hypot(x - 11, y - 4) < 3.4, pale_oak: (x, y) => y < 11 && Math.abs(x - 7.5) < 5.4 && rand(x, 0, 5) * 11 > y - 4,
  mangrove: (x, y) => Math.hypot(x - 7.5, (y - 4) * 1.3) < 4.4,
};

function sapling(t, species) {
  const [bark, , leaf] = WOOD[species];
  const s = seedOf(species);
  t.clear();
  for (let y = 5; y < 16; y++) t.dot(7, y, tone(bark, 0.1)).dot(8, y, tone(bark, -0.2));
  if (species === 'mangrove') t.line(7, 11, 4, 15, tone(bark, 0.1)).line(8, 11, 11, 15, tone(bark, -0.1));
  return t.each((x, y) => (CROWN[species](x, y) && rand(x, y, s) > 0.1 ? tone(leaf, rand(x >> 1, y >> 1, s + 3) * 0.5 - 0.2 - (y + x) * 0.006) : null));
}

function blades(t, rgb, seed, { count = 11, top = 3, curl = 2 } = {}) {
  t.clear();
  for (let i = 0; i < count; i++) {
    const x = 1 + ((i * 13) / count) + rand(i, 1, seed) * 1.4;
    const h = top + Math.floor(rand(i, 2, seed) * 8);
    const lean = (rand(i, 3, seed) - 0.5) * curl * 2;
    for (let y = 15; y >= h; y--) {
      const f = (15 - y) / (15 - h + 1);
      t.dot(Math.max(0, Math.min(15, Math.round(x + lean * f * f))), y, tone(rgb, f * 0.45 - 0.2 + (i % 2) * 0.08));
    }
  }
  return t;
}

function fern(t, rgb) {
  t.clear();
  for (const [x1, y1] of [[2, 6], [5, 2], [8, 1], [11, 3], [14, 7]]) {
    t.line(8, 15, x1, y1, tone(rgb, -0.15));
    for (let f = 0.3; f < 1; f += 0.17) {
      const x = Math.round(8 + (x1 - 8) * f);
      const y = Math.round(15 + (y1 - 15) * f);
      t.dot(Math.max(0, x - 1), y, tone(rgb, 0.18)).dot(Math.min(15, x + 1), y - 1, tone(rgb, 0.3));
    }
  }
}

function candle(t, rgb) {
  t.clear().rect(0, 8, 2, 6, tone(rgb, 0)).rect(0, 8, 1, 6, tone(rgb, 0.2)).rect(0, 6, 2, 2, tone(rgb, 0.3)).dot(1, 7, tone(rgb, 0.1));
  t.rect(0, 5, 1, 1, '#2c2622');
}

function bark(t, rgb, seed, species) {
  t.grain(rgb, seed, { layers: [[8, 1, 1], [16, 2, 0.9], [16, 8, 0.3]], depth: species === 'birch' ? 0.07 : 0.3, steps: 6 });
  if (species === 'birch') {
    for (const [x, y, w] of [[1, 2, 4], [10, 4, 3], [5, 7, 5], [13, 9, 3], [0, 11, 3], [8, 13, 4]]) t.rect(x, y, w, 1, '#3e3a36').dot(x + 1, y + 1, '#8c867c');
  } else if (species === 'cherry') {
    for (const [x, y] of [[2, 3], [9, 6], [5, 10], [12, 13]]) t.rect(x, y, 3, 1, tone(rgb, 0.7));
  }
}

function logEnd(t, species, stripped) {
  const [outer, heart] = WOOD[species];
  const s = seedOf(species + 'end');
  t.each((x, y) => {
    const d = Math.hypot(x - 7.1, (y - 8.2) * 1.04) + (noise(x, y, 4, 4, s) - 0.5) * 1.7;
    const edge = Math.min(x, y, 15 - x, 15 - y);
    if (!stripped && edge < 1 + (rand(x, y, s) > 0.72 ? 1 : 0)) return tone(outer, rand(x, y, s + 1) * 0.3 - 0.15);
    return tone(heart, (Math.floor(d / 1.5) % 2 ? -0.16 : 0.06) + (rand(x, y, s + 2) - 0.5) * 0.06 - (d < 1.3 ? 0.16 : 0));
  });
}

function rock(t, kind) {
  const rgb = ROCK[kind] || ROCK.stone;
  const s = seedOf(kind);
  if (kind === 'deepslate') return t.grain(rgb, s, { layers: [[2, 8, 1], [4, 16, 0.8], [16, 16, 0.25]], depth: 0.22 });
  if (kind === 'netherrack') return t.grain(rgb, s, { layers: [[8, 8, 1], [16, 16, 0.6]], depth: 0.34 });
  if (kind === 'cobbled_deepslate') return cobble(t, rgb, s);
  return t.grain(rgb, s, { layers: [[3, 6, 1], [8, 16, 0.5], [16, 16, 0.25]], depth: 0.15 });
}

/** Rounded stones from a wrapped cell pattern. */
function cobble(t, rgb, seed, cells = 4) {
  const pts = [];
  const step = 16 / cells;
  for (let j = 0; j < cells; j++) for (let i = 0; i < cells; i++) pts.push([(i + 0.15 + rand(i, j, seed) * 0.7) * step, (j + 0.15 + rand(i, j, seed + 1) * 0.7) * step, rand(i, j, seed + 2)]);
  return t.each((x, y) => {
    let a = 99;
    let b = 99;
    let own = null;
    for (const p of pts) {
      const wrap = (d) => d - Math.round(d / 16) * 16;
      const d = Math.hypot(wrap(x - p[0]), wrap(y - p[1]));
      if (d < a) { b = a; a = d; own = p; } else if (d < b) b = d;
    }
    if (b - a < 0.9) return tone(rgb, -0.42);
    return tone(rgb, own[2] * 0.3 - 0.12 + (y - own[1] < -0.8 ? 0.12 : 0));
  });
}

function ore(t, kind) {
  const m = /^(deepslate_|nether_)?(\w+)_ore$/.exec(kind);
  const host = m[1] === 'deepslate_' ? 'deepslate' : m[1] === 'nether_' ? 'netherrack' : 'stone';
  const [rgb, s] = ORE[m[2]];
  rock(t, host);
  const spots = [[3, 3], [10, 2], [13, 8], [6, 8], [2, 12], [10, 13]];
  spots.forEach(([x, y], i) => {
    const jx = x + Math.round((rand(i, 1, s) - 0.5) * 2);
    const jy = y + Math.round((rand(i, 2, s) - 0.5) * 2);
    const r = 1 + rand(i, 3, s) * 0.9;
    t.lump(jx + 0.7, jy + 0.7, r + 0.5, tone3(ROCK[host], -0.35), s + i, 0.1).lump(jx, jy, r, rgb, s + i, 0.42);
    t.dot(Math.round(jx - 0.5), Math.round(jy - 0.5), tone(rgb, 0.55));
  });
}

const tone3 = (rgb, t) => rgb.map((v) => Math.max(0, Math.min(255, v * (1 + t))));

function soil(t, kind) {
  const [rgb, fleck] = SOIL[kind];
  const s = seedOf(kind);
  if (kind === 'gravel') return cobble(t, rgb, s, 6);
  t.grain(rgb, s, { layers: kind.includes('sand') ? [[4, 8, 0.6], [16, 16, 1]] : [[5, 5, 1], [16, 16, 0.9]], depth: kind.includes('sand') ? 0.08 : 0.2 });
  for (let i = 0; i < 15; i++) {
    const x = (rand(i, 1, s) * 15) | 0;
    const y = (rand(i, 2, s) * 16) | 0;
    t.dot(x, y, tone(fleck, rand(i, 3, s) * 0.3 - 0.15));
    if (i % 3 === 0) t.dot(x + 1, y, tone(fleck, -0.1));
  }
  if (kind.startsWith('farmland')) for (const y of [1, 5, 9, 13]) t.rect(0, y, 16, 1, tone(rgb, -0.3)).rect(0, y + 1, 16, 1, tone(rgb, 0.14));
  return t;
}

/** Corner ticks and glints instead of a full pane border. */
function glass(t, rgb, alpha) {
  const c = (a, v = 0) => tone(rgb, v).replace('rgb', 'rgba').replace(')', `,${a})`);
  t.clear();
  if (alpha) t.rect(0, 0, 16, 16, c(alpha));
  const edge = alpha ? 0.5 : 0.8;
  for (const [x, y, w, h] of [[0, 0, 16, 1], [0, 15, 16, 1], [0, 1, 1, 14], [15, 1, 1, 14]]) t.rect(x, y, w, h, c(edge, -0.12));
  for (const [x, y] of [[1, 1], [14, 1], [1, 14], [14, 14]]) t.dot(x, y, c(edge, 0.1));
  for (const [x, y, n] of [[9, 3, 4], [12, 3, 3], [4, 10, 3]]) for (let i = 0; i < n; i++) t.dot(x - i, y + i, c(0.75, 0.35));
  return true;
}

const METALS = {
  iron_block: [[214, 214, 218], 'plates'], gold_block: [[244, 202, 62], 'bars'], diamond_block: [[104, 228, 220], 'facets'],
  emerald_block: [[44, 200, 98], 'facets'], netherite_block: [[68, 62, 68], 'bars'], coal_block: [[28, 28, 32], 'facets'],
  lapis_block: [[36, 72, 160], 'bars'], redstone_block: [[182, 26, 12], 'plates'],
};

function metal(t, kind) {
  const [rgb, style] = METALS[kind];
  const s = seedOf(kind);
  t.grain(rgb, s, { layers: [[4, 16, 1], [16, 16, 0.4]], depth: 0.06 });
  if (style === 'plates') {
    for (const [x, y] of [[0, 0], [8, 0], [0, 8], [8, 8]]) {
      t.bevel(rgb, x, y, 8, 8, 0.22).dot(x + 2, y + 2, tone(rgb, -0.34)).dot(x + 5, y + 5, tone(rgb, -0.34));
    }
  } else if (style === 'bars') {
    for (const [x, y, w] of [[0, 0, 10], [10, 0, 6], [0, 5, 5], [5, 5, 11], [0, 10, 8], [8, 10, 8]]) t.bevel(rgb, x, y, w, y === 10 ? 6 : 5, 0.24);
  } else {
    t.each((x, y) => {
      const u = x + y;
      const v = x - y;
      const cell = Math.floor(u / 8) * 3 + Math.floor((v + 16) / 8);
      const edge = ((u % 8) + 8) % 8 === 0 || (((v % 8) + 8) % 8) === 0;
      return tone(rgb, edge ? 0.3 : (cell % 3) * 0.13 - 0.16);
    });
    t.bevel(rgb, 0, 0, 16, 16, 0.3);
  }
}

/** Upright boards held by metal straps. `lid` turns the boards and moves the straps. */
function chest(t, boards, strap, part) {
  const s = seedOf(part);
  t.each((x, y) => {
    const along = part === 'top' ? y : x;
    const plank = Math.floor(along / 4);
    const seam = along % 4 === 3;
    return tone(boards, seam ? -0.34 : rand(plank, 1, s) * 0.16 - 0.06 + noise(x, y, part === 'top' ? 2 : 8, part === 'top' ? 8 : 2, s) * 0.14);
  });
  const c = (v) => tone(strap, v);
  if (part === 'top') {
    for (const x of [2, 11]) t.rect(x, 0, 3, 16, c(0)).rect(x, 0, 1, 16, c(0.25)).rect(x + 2, 0, 1, 16, c(-0.25)).dot(x + 1, 3, c(-0.4)).dot(x + 1, 12, c(-0.4));
  } else {
    t.rect(0, 5, 16, 1, tone(boards, -0.5));
    for (const x of [0, 13]) t.rect(x, 0, 3, 16, c(0)).rect(x, 0, 3, 1, c(0.28)).rect(x, 15, 3, 1, c(-0.3)).dot(x + 1, 3, c(-0.4)).dot(x + 1, 8, c(-0.4)).dot(x + 1, 13, c(-0.4));
    if (part === 'front') t.rect(6, 3, 4, 5, c(0.1)).bevel(strap, 6, 3, 4, 5, 0.3).rect(7, 5, 2, 2, '#241c16');
  }
}

const CHESTS = {
  chest: [[158, 104, 48], [92, 92, 98]], trapped_chest: [[158, 104, 48], [150, 60, 50]], ender_chest: [[30, 52, 56], [70, 190, 150]],
  copper_chest: [[190, 104, 76], [116, 62, 46]], exposed_copper_chest: [[162, 122, 102], [100, 86, 72]],
  weathered_copper_chest: [[106, 148, 110], [64, 96, 80]], oxidized_copper_chest: [[80, 158, 130], [46, 104, 92]],
};

const LETTERS = { T: ['111', '010', '010', '010', '010'], N: ['101', '111', '111', '111', '101'] };

function tntSide(t, rgb) {
  t.each((x, y) => {
    const u = x % 4;
    return tone(rgb, [0.16, 0.02, -0.08, -0.34][u] + (y < 2 || y > 13 ? -0.14 : 0));
  });
  t.rect(0, 4, 16, 8, '#efe6cf').rect(0, 4, 16, 1, '#c9bd9f').rect(0, 11, 16, 1, '#b3a686');
  for (let x = -2; x < 16; x += 4) t.rect(Math.max(0, x), 5, x < 0 ? 0 : 2, 1, '#d9a62c').rect(Math.max(0, x + 2), 10, 2, 1, '#d9a62c');
  [...'TNT'].forEach((l, i) => LETTERS[l].forEach((row, y) => [...row].forEach((b, x) => { if (b === '1') t.dot(2 + i * 4 + x + (i > 0 ? 1 : 0), 6 + y, '#2a2420'); })));
}

function tntEnd(t, rgb, fuse) {
  t.rect(0, 0, 16, 16, tone(rgb, -0.48));
  for (const [x, y] of [[2, 2], [7.5, 2], [13, 2], [2, 7.5], [7.5, 7.5], [13, 7.5], [2, 13], [7.5, 13], [13, 13]]) t.lump(x, y, 2.5, rgb, 9, 0.26).dot(Math.round(x), Math.round(y), '#e8dcc0');
  if (fuse) t.line(7, 7, 10, 4, '#d8cdb4').line(10, 4, 12, 5, '#a89c82').dot(12, 5, '#ffcf4a');
}

function wool(t, rgb, seed) {
  // Diagonal knit: two strands crossing every four pixels.
  t.each((x, y) => tone(rgb, ((x + y) % 4 < 2 ? 0.07 : -0.05) + ((x - y + 64) % 4 === 0 ? -0.09 : 0) + (rand(x, y, seed) - 0.5) * 0.07));
}

function masonry(t, rgb, seed, chiseled) {
  t.grain(rgb, seed, { layers: [[5, 8, 1], [16, 16, 0.5]], depth: 0.12 });
  if (chiseled) {
    t.bevel(rgb, 0, 0, 16, 16, 0.28);
    return t.each((x, y) => { const d = Math.abs(x - 7.5) + Math.abs(y - 7.5); return d < 6.6 && d > 5 ? tone(rgb, -0.34) : d < 2.4 ? tone(rgb, 0.24) : null; });
  }
  for (const [x, y, w, h] of [[0, 0, 11, 6], [11, 0, 5, 6], [0, 6, 4, 5], [4, 6, 12, 5], [0, 11, 8, 5], [8, 11, 8, 5]]) t.bevel(rgb, x, y, w, h, 0.24);
  return t;
}

function casing(t, rgb, seed) {
  t.grain(rgb, seed, { layers: [[4, 4, 1], [16, 16, 0.6]], depth: 0.13 }).bevel(rgb, 0, 0, 16, 16, 0.3).bevel(rgb, 3, 3, 10, 10, -0.2);
  for (const [x, y] of [[1, 1], [14, 1], [1, 14], [14, 14]]) t.dot(x, y, tone(rgb, 0.45));
}

function roundLight(t, rgb, seed) {
  t.each((x, y) => {
    const d = Math.hypot(((x % 8) - 3.5), ((y % 8) - 3.5));
    return tone(rgb, d < 2.2 ? 0.16 : d < 3.6 ? 0.02 + rand(x, y, seed) * 0.05 : -0.2);
  });
}

const FACE = {
  mob_cave_spider_face(t) {
    t.grain([18, 56, 66], 71, { depth: 0.3 });
    for (const [x, y, w] of [[1, 6, 3], [12, 6, 3], [5, 7, 2], [9, 7, 2], [3, 3, 2], [11, 3, 2]]) t.rect(x, y, w, 2, '#c01420').dot(x, y, '#ff6a5a');
    t.rect(5, 12, 2, 4, '#0c2a32').rect(9, 12, 2, 4, '#0c2a32').dot(5, 15, '#c8d4d6').dot(10, 15, '#c8d4d6');
  },
  mob_cave_spider_body(t) { t.grain([16, 50, 60], 72, { layers: [[4, 8, 1], [16, 16, 0.8]], depth: 0.42 }); },
  /** A builder with goggles on a cap: this project's own player figure. */
  mob_player_face(t) {
    t.rect(0, 0, 16, 16, '#c98f6b').rect(0, 0, 16, 5, '#3f6f9e').rect(0, 5, 16, 1, '#2c527a');
    t.rect(0, 2, 16, 3, '#4a4038').rect(2, 1, 5, 5, '#d8b04a').rect(9, 1, 5, 5, '#d8b04a').rect(3, 2, 3, 3, '#9fe0ee').rect(10, 2, 3, 3, '#9fe0ee').dot(3, 2, '#fff').dot(10, 2, '#fff');
    t.rect(3, 8, 2, 2, '#2a2422').rect(11, 8, 2, 2, '#2a2422').rect(7, 9, 2, 3, '#b47a58').rect(5, 13, 6, 1, '#7c4636').rect(0, 6, 1, 10, '#b47a58').rect(15, 6, 1, 10, '#b47a58');
  },
  mob_player_head(t) { t.rect(0, 0, 16, 16, '#3f6f9e').rect(7, 0, 2, 16, '#355f8a').rect(0, 12, 16, 2, '#4a4038').rect(0, 14, 16, 2, '#c98f6b'); },
  mob_ghast_face(t) {
    t.grain([236, 236, 240], 31, { depth: 0.05 });
    for (const x of [1, 10]) t.rect(x, 6, 5, 1, '#8e8e9a').rect(x + 1, 7, 3, 1, '#4a4a56').rect(x + 2, 8, 1, 4, '#b9c6d8');
    t.rect(6, 12, 4, 2, '#5c5c68').rect(7, 13, 2, 1, '#34343e');
  },
  mob_ghast_shooting_face(t) {
    t.grain([236, 232, 234], 32, { depth: 0.05 });
    for (const x of [1, 10]) t.rect(x, 4, 5, 4, '#7a1218').rect(x + 1, 5, 3, 2, '#ff5a3c').dot(x + 2, 5, '#ffd9a0');
    t.rect(5, 10, 6, 5, '#3a1014').rect(6, 11, 4, 3, '#e0562a').rect(7, 12, 2, 1, '#ffc860');
  },
  mob_sheep_face(t) {
    t.rect(0, 0, 16, 16, '#d8b8a4').rect(0, 0, 16, 3, '#f0eee6');
    for (let x = 0; x < 16; x += 3) t.rect(x, 3, 2, 1, '#f0eee6');
    t.rect(1, 6, 3, 3, '#2a2628').rect(12, 6, 3, 3, '#2a2628').dot(1, 6, '#fff').dot(12, 6, '#fff').rect(5, 10, 6, 5, '#e6a8a4').rect(6, 11, 1, 2, '#8c5254').rect(9, 11, 1, 2, '#8c5254');
  },
  mob_enderman_body(t) { t.grain([24, 22, 30], 12, { layers: [[4, 2, 1], [16, 16, 0.6]], depth: 0.5 }); },
};

function golemFace(t, rgb, eye) {
  t.grain(rgb, 44, { depth: 0.07 }).bevel(rgb, 0, 0, 16, 16, 0.22);
  t.rect(1, 4, 14, 5, tone(rgb, -0.4));
  for (const x of [2, 10]) t.rect(x, 5, 4, 3, eye).rect(x + 1, 6, 2, 1, '#102020').dot(x, 5, '#f2fff8');
  t.rect(7, 9, 2, 4, tone(rgb, 0.24)).rect(4, 14, 8, 1, tone(rgb, -0.45));
}

const GOLEM = { '': [204, 116, 84], exposed_: [174, 134, 112], weathered_: [112, 156, 116], oxidized_: [88, 170, 140] };

/** Two-tone tile motifs; the colour picks which one, so no two glazes look alike. */
function glazed(t, rgb, seed) {
  const light = mix(rgb, [250, 244, 226], 0.72);
  const dark = tone3(rgb, -0.38);
  const motif = seed % 5;
  t.each((x, y) => {
    const u = Math.abs(x - 7.5);
    const v = Math.abs(y - 7.5);
    const pick = [
      () => (u + v < 4 ? light : u + v < 7 ? rgb : (x ^ y) & 4 ? dark : rgb),
      () => (Math.floor(Math.hypot(x, y) / 3) % 2 ? light : Math.hypot(x, y) > 15 ? dark : rgb),
      () => ((x + y) % 8 < 2 ? light : Math.max(u, v) > 6.4 ? dark : rgb),
      () => (Math.max(u, v) < 2.6 ? light : Math.min(u, v) < 1.2 ? dark : Math.max(u, v) > 6.4 ? light : rgb),
      () => (Math.abs(((x + 16) % 8) - 4) + Math.abs((y % 8) - 4) < 2.6 ? light : (x >> 3) ^ (y >> 3) ? dark : rgb),
    ][motif]();
    return tone(pick, (rand(x, y, seed) - 0.5) * 0.06);
  });
}

const FUNGI = {
  red_mushroom: [[206, 42, 36], [230, 220, 204]], brown_mushroom: [[146, 108, 78], [214, 194, 170]],
  crimson_fungus: [[172, 32, 34], [150, 58, 84]], warped_fungus: [[34, 150, 138], [196, 92, 60]],
};

function fungus(t, [cap, foot]) {
  t.clear().rect(7, 9, 3, 7, tone(foot, 0)).rect(7, 9, 1, 7, tone(foot, 0.14));
  t.each((x, y) => (y < 10 && y > 3 && Math.hypot((x - 8) * 0.95, (y - 9.4) * 1.25) < 5.6 ? tone(cap, 0.2 - (y - 4) * 0.07) : null));
  for (const [x, y] of [[6, 5], [10, 7], [4, 8]]) t.rect(x, y, 2, 1, tone(mix(cap, [255, 246, 226], 0.75), 0));
}

const ROOTS = { crimson_roots: [160, 24, 36], warped_roots: [30, 148, 138], nether_sprouts: [26, 156, 140], hanging_roots: [168, 124, 92] };

function hanging(t, rgb, seed, tip) {
  t.clear();
  for (const [x, phase] of [[4, 0], [8, 2.1], [11, 4.2]]) {
    const end = tip ? 8 + ((rand(x, 1, seed) * 7) | 0) : 16;
    for (let y = 0; y < end; y++) {
      const xx = Math.round(x + Math.sin(y * 0.55 + phase) * 1.2);
      t.dot(xx, y, tone(rgb, y % 3 === 0 ? 0.24 : -0.06));
      if (y % 4 === 1) t.dot(xx + (y % 8 === 1 ? 1 : -1), y, tone(rgb, 0.3));
    }
  }
}

const COLOR_RGB = {
  white: [236, 238, 238], orange: [238, 120, 24], magenta: [190, 70, 180], light_blue: [66, 176, 218], yellow: [246, 200, 46],
  lime: [116, 188, 30], pink: [238, 144, 174], gray: [66, 72, 76], light_gray: [146, 146, 140], cyan: [24, 142, 150],
  purple: [124, 46, 174], blue: [56, 62, 160], brown: [118, 74, 42], green: [88, 112, 30], red: [164, 42, 36], black: [26, 26, 32],
};

const FROGLIGHT = { ochre: [250, 236, 176], verdant: [212, 238, 206], pearlescent: [240, 222, 234] };

/** Leafy shrub that fills the tile, with blooms of `bloom` on it. Used for the lower half of tall plants. */
function shrub(t, leaf, bloom, seed, { stems = false } = {}) {
  t.clear();
  for (const [x, lean] of [[4, -1], [8, 0], [11, 1]]) for (let y = 0; y < 16; y++) t.dot(Math.round(x + (lean * (15 - y)) / 9), y, tone(leaf, -0.3));
  t.each((x, y) => (rand(x >> 1, y >> 1, seed) > (stems ? 0.74 : 0.42) ? tone(leaf, rand(x, y, seed + 1) * 0.5 - 0.24) : null));
  if (bloom) for (let i = 0; i < 7; i++) { const x = 1 + ((rand(i, 1, seed) * 13) | 0); const y = 1 + ((rand(i, 2, seed) * 12) | 0); t.rect(x, y, 2, 2, tone(bloom, 0)).dot(x, y, tone(bloom, 0.35)); }
  return true;
}

/** Interlaced ring links for chainmail. */
function rings(t, rgb) {
  t.clear().each((x, y) => { const u = (x + (y & 4 ? 2 : 0)) % 4; const v = y % 4; return (u === 0 || u === 3) !== (v === 0 || v === 3) ? tone(rgb, v === 0 ? 0.25 : u === 3 ? -0.3 : 0) : null; });
  return true;
}

/** Tangled roots: curved strands over an optional backing colour. */
function tangle(t, rgb, seed, back) {
  t.clear();
  if (back) t.grain(back, seed, { depth: 0.25 });
  for (let i = 0; i < 6; i++) {
    const p = rand(i, 1, seed) * TAU;
    for (let k = 0; k < 16; k++) {
      const off = Math.round(i * 2.8 + Math.sin((k / 16) * TAU + p) * 2);
      const x = ((i % 2 ? k : off) + 16) % 16;
      const y = ((i % 2 ? off : k) + 16) % 16;
      t.dot(x, y, tone(rgb, 0.16)).dot((x + (i % 2 ? 0 : 1)) % 16, (y + (i % 2 ? 1 : 0)) % 16, tone(rgb, -0.24));
    }
  }
  return !back;
}

const PLATE = { iron: [206, 208, 212], diamond: [92, 216, 210], gold: [240, 198, 62], leather: [150, 92, 58], netherite: [72, 66, 72] };

/** Blue pitchers hanging over broad leaves. */
function pitcher(t, top) {
  shrub(t, [70, 126, 74], null, 47, { stems: true });
  if (top) for (const [x, y] of [[4, 5], [11, 4], [8, 10]]) t.lump(x, y, 2.6, [98, 138, 196], x, 0.34).rect(x - 1, y - 2, 3, 1, '#e6d27a');
  return true;
}

const EXACT = {
  pitcher_crop_top: (t) => pitcher(t, true), pitcher_crop_bottom: (t) => pitcher(t, false), pitcher_plant_top: (t) => pitcher(t, true), pitcher_plant_bottom: (t) => pitcher(t, false),
  barrier: (t) => { t.clear().each((x, y) => (Math.min(x, y, 15 - x, 15 - y) < 2 ? ((x + y) % 6 < 3 ? '#d83a2e' : '#f0ece4') : null)); for (let i = 3; i < 13; i++) t.rect(i, i, 2, 1, '#d83a2e').rect(14 - i, i, 2, 1, '#b02a22'); return true; },
  lilac_bottom: (t) => shrub(t, [72, 130, 62], null, 31, { stems: true }), peony_bottom: (t) => shrub(t, [62, 120, 54], null, 32),
  rose_bush_bottom: (t) => shrub(t, [52, 110, 42], [206, 32, 36], 33), sunflower_bottom: (t) => shrub(t, [78, 138, 50], null, 34, { stems: true }),
  lilac_top: (t) => shrub(t, [72, 130, 62], [204, 132, 206], 35), peony_top: (t) => shrub(t, [62, 120, 54], [240, 178, 214], 36), rose_bush_top: (t) => shrub(t, [52, 110, 42], [206, 32, 36], 37),
  sweet_berry_bush: (t) => shrub(t, [50, 104, 60], [196, 28, 36], 38), sweet_berry_bush_stage3: (t) => shrub(t, [50, 104, 60], [196, 28, 36], 38),
  potted_azalea_bush_side: (t) => shrub(t, [110, 140, 60], null, 39), potted_azalea_bush_top: (t) => shrub(t, [110, 140, 60], null, 40),
  potted_flowering_azalea_bush_side: (t) => shrub(t, [110, 140, 60], [204, 106, 214], 39), potted_flowering_azalea_bush_top: (t) => shrub(t, [110, 140, 60], [204, 106, 214], 40),
  mangrove_roots: (t) => tangle(t, [96, 76, 48], 41), mangrove_roots_side: (t) => tangle(t, [96, 76, 48], 41), mangrove_roots_top: (t) => tangle(t, [96, 76, 48], 42),
  muddy_mangrove_roots: (t) => tangle(t, [96, 76, 48], 43, [62, 56, 56]), muddy_mangrove_roots_side: (t) => tangle(t, [96, 76, 48], 43, [62, 56, 56]), muddy_mangrove_roots_top: (t) => tangle(t, [96, 76, 48], 44, [62, 56, 56]),
  sculk_vein: (t) => tangle(t, [14, 92, 100], 45), vine: (t) => shrub(t, [66, 120, 40], null, 46),
  lever: (t) => { t.clear().rect(4, 12, 8, 4, '#77777c').rect(4, 12, 8, 1, '#a0a0a6').rect(4, 15, 8, 1, '#505056').rect(7, 3, 2, 10, '#85603a').rect(7, 3, 1, 10, '#a87e4e').rect(6, 2, 4, 2, '#5c4226'); return true; },
  bamboo_fence: (t) => { const c = [206, 186, 90]; t.clear(); for (const x of [1, 6, 11]) t.rect(x, 0, 3, 16, tone(c, 0)).rect(x, 0, 1, 16, tone(c, 0.2)).rect(x + 2, 0, 1, 16, tone(c, -0.25)); for (const y of [4, 11]) t.rect(0, y, 16, 2, tone(c, -0.12)).rect(0, y + 1, 16, 1, tone(c, -0.35)); return true; },
  glass: (t) => glass(t, [206, 230, 236], 0),
  tnt: (t) => tntSide(t, [206, 44, 32]), tnt_side: (t) => tntSide(t, [206, 44, 32]), tnt_top: (t) => tntEnd(t, [206, 44, 32], true), tnt_bottom: (t) => tntEnd(t, [206, 44, 32]),
  underwater_tnt: (t) => tntSide(t, [42, 120, 206]), tnt_underwater_side: (t) => tntSide(t, [42, 120, 206]),
  tnt_underwater_top: (t) => tntEnd(t, [42, 120, 206], true), tnt_underwater_bottom: (t) => tntEnd(t, [42, 120, 206]),
  stone_bricks: (t) => masonry(t, [124, 124, 126], 5), chiseled_stone_bricks: (t) => masonry(t, [122, 122, 124], 6, true),
  chiseled_deepslate: (t) => masonry(t, [62, 62, 66], 7, true), chiseled_polished_blackstone: (t) => masonry(t, [54, 48, 58], 8, true),
  furnace_side: (t) => casing(t, [118, 118, 120], 3), dispenser_vertical: (t) => casing(t, [120, 120, 122], 4), dropper_vertical: (t) => casing(t, [120, 120, 122], 5),
  sea_lantern: (t) => roundLight(t, [188, 222, 212], 14), powder_snow: (t) => t.grain([240, 246, 250], 15, { layers: [[5, 5, 1], [16, 16, 0.3]], depth: 0.06 }),
  dried_kelp_side: (t) => t.grain([52, 60, 36], 16, { layers: [[2, 8, 1], [16, 16, 0.4]], depth: 0.3 }).bevel([52, 60, 36], 0, 0, 16, 16, -0.3),
  dried_kelp_top: (t) => t.grain([54, 62, 38], 17, { layers: [[8, 2, 1], [16, 16, 0.4]], depth: 0.3 }).rect(7, 0, 2, 16, '#a48b52'),
  ancient_debris_side: (t) => t.grain([96, 68, 60], 18, { layers: [[3, 8, 1], [16, 16, 0.4]], depth: 0.3 }), ancient_debris_top: (t) => t.each((x, y) => tone([104, 78, 68], Math.floor((Math.hypot(x - 7.5, y - 7.5) + noise(x, y, 4, 4, 3) * 3) / 2) % 2 ? -0.26 : 0.1)),
  sculk: (t) => { t.grain([12, 32, 40], 19, { depth: 0.5 }); for (let i = 0; i < 12; i++) t.dot((rand(i, 1, 8) * 16) | 0, (rand(i, 2, 8) * 16) | 0, i % 3 ? '#0f6a72' : '#3adfe0'); },
  gilded_blackstone: (t) => { rock(t, 'blackstone'); for (let i = 0; i < 9; i++) t.lump(rand(i, 1, 5) * 15, rand(i, 2, 5) * 15, 0.9, [236, 178, 58], i, 0.3); },
  crying_obsidian: (t) => { t.grain([32, 14, 58], 20, { depth: 0.4 }); for (const [x, y, h] of [[2, 1, 6], [6, 7, 5], [10, 2, 8], [13, 9, 5]]) t.rect(x, y, 1, h, '#8a2be8').dot(x, y + h, '#d9a6ff'); },
  redstone_lamp: (t) => lamp(t, false), lamp_off: (t) => lamp(t, false), lamp_on: (t) => lamp(t, true), redstone_lamp_on: (t) => lamp(t, true),
  ladder: (t) => { t.clear(); const c = [150, 110, 62]; for (const x of [1, 12]) t.rect(x, 0, 3, 16, tone(c, -0.12)).rect(x, 0, 1, 16, tone(c, 0.2)).rect(x + 2, 0, 1, 16, tone(c, -0.35)); for (const y of [2, 7, 12]) t.rect(4, y, 8, 2, tone(c, 0.06)).rect(4, y + 2, 8, 1, tone(c, -0.4)).dot(2, y, '#4a4a50').dot(13, y, '#4a4a50'); return true; },
  iron_bars: (t) => { t.clear(); const c = [148, 152, 156]; for (const x of [1, 6, 11]) t.rect(x, 0, 2, 16, tone(c, 0)).rect(x, 0, 1, 16, tone(c, 0.25)); for (const y of [3, 12]) t.rect(0, y, 16, 1, tone(c, -0.3)); return true; },
  cobweb: (t) => { t.clear(); const c = '#e4e8ea'; for (const [x, y] of [[0, 2], [3, 0], [13, 0], [15, 5], [15, 14], [9, 15], [1, 13]]) t.line(8, 7, x, y, c); for (const r of [3, 6]) for (let a = 0; a < TAU; a += 0.24) if (rand(Math.round(a * 9), r, 4) > 0.22) t.dot(Math.round(8 + Math.cos(a) * r), Math.round(7 + Math.sin(a) * r * 0.9), '#c6ccd0'); return true; },
  short_grass: (t) => { blades(t, [94, 148, 58], 3); return true; }, grass: (t) => { blades(t, [94, 148, 58], 3); return true; }, seagrass: (t) => { blades(t, [42, 128, 52], 4, { curl: 3 }); return true; },
  fern: (t) => { fern(t, [92, 142, 62]); return true; },
  dead_bush: (t) => { t.clear(); const c = (v) => tone([122, 84, 40], v); t.line(8, 15, 7, 9, c(-0.1)).line(7, 10, 2, 4, c(0.1)).line(7, 9, 9, 2, c(0)).line(8, 12, 14, 6, c(-0.15)).line(4, 7, 1, 8, c(0.1)).line(11, 9, 12, 4, c(0.15)).line(8, 5, 5, 2, c(0.1)); return true; },
  sugar_cane: (t) => { t.clear(); for (const [x, o] of [[2, 0], [7, 3], [12, 1]]) for (let y = 0; y < 16; y++) { const knot = (y + o) % 6 === 0; t.dot(x, y, tone([132, 184, 86], knot ? -0.3 : 0.16)).dot(x + 1, y, tone([132, 184, 86], knot ? -0.4 : -0.1)); if (knot) t.dot(x + 2, y, tone([92, 160, 60], 0.1)); } return true; },
  lily_pad: (t) => { t.clear().each((x, y) => { const d = Math.hypot(x - 7.5, y - 7.5); const a = Math.atan2(y - 7.5, x - 7.5); return d < 7 && !(Math.abs(a + 0.8) < 0.3 && d > 1.5) ? tone([44, 124, 52], (Math.round(a * 3.2) % 2 ? 0.1 : -0.1) - (d > 6 ? 0.2 : 0)) : null; }); return true; },
  weeping_vines: (t) => { hanging(t, [158, 20, 22], 5, true); return true; }, weeping_vines_plant: (t) => { hanging(t, [158, 20, 22], 5); return true; },
  twisting_vines: (t) => { hanging(t, [22, 146, 130], 6, true); return true; }, twisting_vines_plant: (t) => { hanging(t, [22, 146, 130], 6); return true; },
  hanging_roots: (t) => { hanging(t, ROOTS.hanging_roots, 7, true); return true; },
  frogspawn: (t) => { t.clear(); for (const [x, y] of [[3, 4], [8, 3], [12, 6], [5, 9], [10, 11], [3, 13], [13, 12]]) t.lump(x, y, 2, [176, 168, 156], x, 0.16).rect(x, y, 1, 1, '#2e2a26'); return true; },
  mangrove_propagule: (t) => { t.clear(); t.rect(7, 0, 2, 4, '#6a8a3a').rect(7, 4, 2, 9, '#76a84a').rect(7, 4, 1, 9, '#94c464').rect(7, 13, 2, 3, '#5a6e34').rect(5, 2, 2, 2, '#4c7c34').rect(9, 1, 2, 2, '#4c7c34'); return true; },
  spawner: (t) => { t.clear(); const c = [44, 60, 74]; for (const x of [0, 5, 10, 14]) t.rect(x, 0, 2, 16, tone(c, 0)).rect(x, 0, 1, 16, tone(c, 0.3)); for (const y of [0, 5, 10, 14]) t.rect(0, y, 16, 2, tone(c, -0.1)).rect(0, y, 16, 1, tone(c, 0.22)); return true; },
  sniffer_egg_not_cracked_top: (t) => t.grain([150, 60, 50], 21, { layers: [[4, 4, 1]], depth: 0.35 }).rect(4, 4, 5, 4, '#4c9a80').rect(10, 9, 4, 4, '#4c9a80'),
  sniffer_egg_not_cracked_bottom: (t) => t.grain([150, 60, 50], 22, { layers: [[4, 4, 1]], depth: 0.35 }).rect(7, 5, 5, 5, '#4c9a80'),
  flowering_azalea_side: (t) => { bush(t, [110, 140, 60], 8); for (const [x, y] of [[3, 3], [9, 2], [13, 6], [6, 8]]) t.rect(x, y, 2, 2, '#c86ad6').dot(x, y, '#eeb2f4'); return true; },
  azalea_side: (t) => { bush(t, [110, 140, 60], 8); return true; },
  bee_nest_side: (t) => t.grain([202, 150, 72], 23, { layers: [[2, 8, 1], [16, 16, 0.4]], depth: 0.24 }).rect(0, 5, 16, 1, '#8a5c26').rect(0, 11, 16, 1, '#8a5c26'),
  medium_amethyst_bud: (t) => { t.clear(); for (const [x, h] of [[4, 4], [7, 7], [10, 5]]) for (let y = 0; y < h; y++) t.rect(x, 15 - y, y > h - 2 ? 1 : 2, 1, tone([158, 108, 214], y / h * 0.5 - 0.1)); return true; },
  chorus_plant: (t) => t.grain([96, 60, 98], 24, { layers: [[6, 6, 1], [16, 16, 0.5]], depth: 0.35 }),
  nether_wart_block: (t) => cobble(t, [120, 6, 8], 25, 5), warped_wart_block: (t) => cobble(t, [24, 122, 120], 26, 5),
  red_mushroom_block: (t) => { t.grain([198, 44, 42], 27, { depth: 0.1 }); for (const [x, y, r] of [[3, 4, 1.8], [11, 3, 1.3], [8, 10, 2.2], [14, 13, 1.2], [2, 13, 1.1]]) t.lump(x, y, r, [236, 226, 212], x, 0.1); },
  cauldron_inner: (t) => t.grain([56, 56, 60], 28, { layers: [[8, 2, 1], [16, 16, 0.4]], depth: 0.25 }),
  copper_grate: (t) => grate(t, [196, 108, 80]), exposed_copper_grate: (t) => grate(t, [166, 126, 106]), weathered_copper_grate: (t) => grate(t, [108, 152, 112]), oxidized_copper_grate: (t) => grate(t, [82, 162, 134]),
  tripwire_hook: (t) => { t.clear().rect(6, 8, 4, 8, '#8a6840').rect(6, 8, 1, 8, '#a98558').rect(7, 2, 2, 6, '#8e9298').rect(5, 1, 6, 1, '#b8bcc2').rect(5, 2, 1, 2, '#70747a').rect(10, 2, 1, 2, '#70747a'); return true; },
  entity_experience_orb: (t) => { t.clear().each((x, y) => { const d = Math.hypot(x - 7.5, y - 7.5); return d < 6.5 ? tone([150, 224, 48], d < 2.5 ? 0.5 : 0.25 - d * 0.1) : null; }).rect(4, 4, 2, 2, '#fbffe0'); return true; },
};

/** Nine small panes in a wooden lattice. */
function lamp(t, lit) {
  const frame = lit ? [150, 92, 46] : [84, 54, 34];
  const pane = lit ? [254, 214, 138] : [126, 78, 44];
  t.grain(frame, 61, { depth: 0.14 }).bevel(frame, 0, 0, 16, 16, 0.26);
  for (const y of [1, 6, 11]) for (const x of [1, 6, 11]) {
    const mid = x === 6 && y === 6;
    t.rect(x, y, 4, 4, tone(pane, lit ? (mid ? 0.24 : 0.04) : (mid ? 0.12 : -0.06))).dot(x, y, tone(pane, lit ? 0.3 : 0.28)).rect(x, y + 3, 4, 1, tone(pane, lit ? -0.14 : -0.24));
  }
}

function grate(t, rgb) {
  t.clear();
  t.each((x, y) => ((x + y) % 4 === 0 || (x - y + 64) % 4 === 0 ? tone(rgb, (x + y) % 8 === 0 ? 0.2 : -0.08) : null)).bevel(rgb, 0, 0, 16, 16, 0.25);
  return true;
}

function bush(t, leaf, seed) {
  t.clear().rect(7, 9, 2, 7, '#6c5638');
  t.each((x, y) => (y < 12 && Math.hypot((x - 7.5) * 0.82, y - 6) < 6 && rand(x, y, seed) > 0.16 ? tone(leaf, rand(x >> 1, y >> 1, seed + 1) * 0.5 - 0.22) : null));
}

/** Slabs, stairs, signs and the like take the look of the block they are cut from. */
function woodOrStone(t, base) {
  if (WOOD[base]) {
    const c = WOOD[base][1];
    return void t.each((x, y) => tone(c, (y % 4 === 3 ? -0.3 : 0) + (x === ((y >> 2) * 5 + 3) % 16 ? -0.24 : 0) + noise(x, y, 2, 16, seedOf(base)) * 0.24 - 0.1));
  }
  const rgb = base.includes('red_nether') ? [72, 10, 14] : base.includes('nether') ? [46, 24, 28] : base.includes('deepslate') ? [62, 62, 66] : [52, 46, 56];
  if (!/brick|tile/.test(base)) return void t.grain(rgb, seedOf(base), { depth: 0.2 }).bevel(rgb, 0, 0, 16, 16, 0.2);
  for (let y = 0; y < 16; y += 4) for (let x = (y / 4) % 2 ? -4 : 0; x < 16; x += 8) t.rect(Math.max(0, x), y, x < 0 ? 4 : 8, 4, tone(rgb, rand(x, y, 3) * 0.24 - 0.1)).bevel(rgb, Math.max(0, x), y, x < 0 ? 4 : 8, 4, 0.26);
}

function bench(t, name, part) {
  const smith = name === 'smithing_table';
  const body = smith ? [70, 46, 48] : [108, 78, 48];
  woodOrStone(t, 'dark_oak');
  t.each((x, y) => tone(body, (x % 5 === 4 ? -0.28 : 0) + noise(x, y, 8, 2, 3) * 0.24 - 0.1));
  if (part === 'bottom') return;
  if (part === 'top') {
    if (smith) t.grain([62, 64, 74], 51, { depth: 0.16 }).bevel([62, 64, 74], 0, 0, 16, 16, 0.3).rect(3, 6, 10, 4, '#3a3c46').rect(4, 7, 8, 1, '#8c90a0');
    else t.rect(1, 1, 14, 14, '#d8cba4').rect(3, 3, 5, 4, '#7ea2c0').rect(8, 6, 5, 6, '#86a866').rect(4, 10, 3, 2, '#b8956a').line(3, 13, 12, 3, '#9c4238');
    return;
  }
  t.rect(0, 0, 16, 3, smith ? '#4a4c58' : '#c9ba92').rect(0, 3, 16, 1, '#2c201c');
  if (smith) t.rect(4, 6, 2, 7, '#8a8e9a').rect(3, 6, 4, 2, '#a8acb8').rect(10, 6, 2, 7, '#7c5636').rect(9, 6, 4, 3, '#8a8e9a');
  else t.rect(3, 6, 4, 6, '#e0d4b0').rect(9, 7, 4, 4, '#5f86a6').rect(4, 7, 2, 1, '#9c4238');
}

const WOODS = Object.keys(WOOD).sort((a, b) => b.length - a.length).join('|');
const COLORS = Object.keys(COLOR_RGB).sort((a, b) => b.length - a.length).join('|');

/** Ordered families: [pattern, draw(tile, match, kind)]. A draw that returns true made a cutout tile. */
const FAMILIES = [
  [/^armor_chainmail_/, (t) => rings(t, [146, 150, 156])],
  [/^armor_(iron|diamond|gold|leather|netherite)_helm_(?:top|side)$/, (t, m) => t.grain(PLATE[m[1]], seedOf(m[0]), { layers: [[4, 4, 1]], depth: 0.08 }).rect(7, 0, 2, 16, tone(PLATE[m[1]], 0.24)).rect(9, 0, 1, 16, tone(PLATE[m[1]], -0.24)).rect(0, 14, 16, 2, tone(PLATE[m[1]], -0.3))],
  [/^potted_(\w+_sapling|\w+_roots|wither_rose|\w+_mangrove_propagule)$/, (t, m) => drawPixelArt(m[1], t.ctx)],
  [/^((?:polished_)?blackstone|(?:polished_)?blackstone_brick|deepslate_tile|(?:red_)?nether_brick|dark_oak|stripped_\w+|oak|spruce|jungle)_(?:slab|stairs|wall|fence|fence_gate|button|pressure_plate|sign|wall_sign|hanging_sign|wall_hanging_sign)$/, (t, m) => woodOrStone(t, m[1])],
  [/^(polished_blackstone|polished_deepslate)$/, (t, m) => woodOrStone(t, m[1])],
  [/^(smithing_table|cartography_table)(?:_(top|side\d?|front|bottom))?$/, (t, m) => bench(t, m[1], m[2] || 'top')],
  [new RegExp(`^(${WOODS})_sapling$`), (t, m) => { sapling(t, m[1]); return true; }],
  [/^(?:deepslate_|nether_)?(?:coal|iron|copper|gold|redstone|emerald|lapis|diamond|quartz)_ore$/, (t, m, k) => ore(t, k)],
  [new RegExp(`^(${WOODS})_(?:log|stem|wood|hyphae)$`), (t, m) => bark(t, WOOD[m[1]][0], seedOf(m[1]), m[1])],
  [new RegExp(`^(stripped_)?(${WOODS})_(?:log|stem)_top$`), (t, m) => logEnd(t, m[2], !!m[1])],
  [new RegExp(`^stripped_(${WOODS})_(?:log|stem|wood|hyphae)$`), (t, m) => bark(t, WOOD[m[1]][1], seedOf(m[1]) + 9, 'stripped')],
  [new RegExp(`^(${WOODS})_leaves$`), (t, m) => { const s = seedOf(m[1]); t.clear().each((x, y) => (noise(x, y, 8, 8, s) * 0.5 + rand(x, y, s) * 0.5 > 0.57 ? null : tone(WOOD[m[1]][2], noise(x, y, 5, 5, s + 2) * 0.7 - 0.36 + rand(x, y, s + 5) * 0.14))); return true; }],
  [new RegExp(`^(${COLORS})_stained_glass$`), (t, m) => glass(t, COLOR_RGB[m[1]], 0.42)],
  [new RegExp(`^(${COLORS})_wool$`), (t, m, k) => wool(t, COLOR_RGB[m[1]], seedOf(k))],
  [new RegExp(`^(${COLORS})_glazed_terracotta$`), (t, m, k) => glazed(t, COLOR_RGB[m[1]], seedOf(k))],
  [new RegExp(`^(${COLORS})_terracotta$`), (t, m, k) => t.grain(mix(COLOR_RGB[m[1]], [152, 92, 66], 0.52), seedOf(k), { layers: [[2, 8, 1], [16, 16, 0.3]], depth: 0.07 })],
  [new RegExp(`^(${COLORS})_concrete$`), (t, m, k) => t.grain(tone3(COLOR_RGB[m[1]], -0.08), seedOf(k), { layers: [[3, 3, 1], [16, 16, 0.5]], depth: 0.035 })],
  [new RegExp(`^(${COLORS})_shulker_box$`), (t, m) => { const c = COLOR_RGB[m[1]]; t.grain(c, 3, { depth: 0.06 }).bevel(c, 0, 0, 16, 16, 0.24); t.rect(0, 9, 16, 1, tone(c, -0.45)).rect(0, 10, 16, 1, tone(c, 0.2)); for (const x of [2, 7, 12]) t.rect(x, 7, 2, 5, tone(c, 0.12)).rect(x, 11, 2, 1, tone(c, -0.3)); }],
  [new RegExp(`^(?:(${COLORS})_)?candle$`), (t, m) => { candle(t, m[1] ? COLOR_RGB[m[1]] : [234, 212, 160]); return true; }],
  [/^(\w+_froglight)_(?:top|side)$/, (t, m, k) => roundLight(t, FROGLIGHT[m[1].split('_')[0]], seedOf(k))],
  [/^mob_copper_golem_(exposed_|weathered_|oxidized_)?face$/, (t, m) => golemFace(t, GOLEM[m[1] || ''], m[1] === 'oxidized_' ? '#2a5a52' : '#7ff0dc')],
  [/^((?:trapped_|ender_|(?:exposed_|weathered_|oxidized_)?copper_)?chest)(?:_(top|bottom|side|front))?$/, (t, m) => chest(t, ...CHESTS[m[1]], m[2] === 'bottom' ? 'top' : m[2] || 'front')],
  [/^(crimson_roots|warped_roots|nether_sprouts)(?:_pot)?$/, (t, m) => { blades(t, ROOTS[m[1]], 8, { count: 9, top: m[1] === 'nether_sprouts' ? 8 : 5, curl: 3 }); return true; }],
];

/**
 * Draw `kind` on a 16x16 context. Returns undefined when this module has no art for it, otherwise whether the
 * tile has see-through pixels.
 */
export function drawPixelArt(kind, ctx) {
  const t = new Tile(ctx);
  if (Object.hasOwn(EXACT, kind)) return EXACT[kind](t) === true;
  if (Object.hasOwn(FACE, kind)) { FACE[kind](t); return false; }
  if (Object.hasOwn(METALS, kind)) { metal(t, kind); return false; }
  if (Object.hasOwn(ROCK, kind)) { rock(t, kind); return false; }
  if (Object.hasOwn(SOIL, kind)) { soil(t, kind); return false; }
  if (Object.hasOwn(FLOWERS, kind)) return flower(t, kind);
  if (Object.hasOwn(FUNGI, kind)) { fungus(t, FUNGI[kind]); return true; }
  for (const [pattern, draw] of FAMILIES) {
    const m = pattern.exec(kind);
    if (m) return draw(t, m, kind) === true;
  }
  return undefined;
}
