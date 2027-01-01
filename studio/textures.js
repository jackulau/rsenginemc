/**
 * Original block, item and mob textures for RSEngineMC Studio, the optional resource pack reader, and the
 * hotbar / Creative browser icon renderer.
 *
 * Studio ships and downloads no Minecraft textures. Everything on screen is drawn in code: `pixelart.js` and
 * `drawTextureToCanvas` paint 16x16 tiles, `drawProceduralSheet` paints mob sheets, and `mc_catalog.json` gives each
 * of the 1,087 blocks a base colour. A user may open a resource pack `.zip` they have on their own computer
 * (`loadResourcePackZip`); it is read in the browser's memory and never uploaded or stored.
 */

import { drawPixelArt, pixelHash } from './pixelart.js';

// Exact Minecraft Java RedstoneWireBlock power 0..15 RGB table (normalized 0..255)
export const REDSTONE_POWER_RGB = [
  [75, 0, 0],     // 0
  [111, 0, 0],    // 1
  [121, 0, 0],    // 2
  [130, 0, 0],    // 3
  [140, 0, 0],    // 4
  [151, 0, 0],    // 5
  [161, 0, 0],    // 6
  [171, 0, 0],    // 7
  [181, 0, 0],    // 8
  [191, 0, 0],    // 9
  [202, 0, 0],    // 10
  [212, 0, 0],    // 11
  [222, 0, 0],    // 12
  [234, 4, 0],    // 13
  [246, 8, 0],    // 14
  [255, 14, 0],   // 15
];

const hash2d = (x, y, seed = 1) => pixelHash(x, y, seed);

function clampByte(v) {
  return Math.max(0, Math.min(255, Math.round(v)));
}

/** Upper half of a toothed blade centred on the bottom edge; `phase` advances the teeth along the rim. */
function drawSawBlade(ctx, phase) {
  for (let y = 9; y < 16; y++) {
    for (let x = 1; x < 15; x++) {
      const dx = x + 0.5 - 8;
      const dy = 16 - (y + 0.5);
      const d = Math.hypot(dx, dy);
      if (d > 7) continue;
      const tooth = (Math.floor((Math.atan2(dy, dx) / Math.PI) * 14) + phase) & 1;
      if (d > 5.6) px(ctx, x, y, tooth ? '#dce0e6' : '#8b919c');
      else px(ctx, x, y, d > 3.4 ? '#aeb4be' : '#7a808c');
    }
  }
}

/** Scattered cutout clumps for thin surface growths. `colors` = [base, dark, light, speck]. */
function drawDecalClumps(ctx, seed, count, colors) {
  let s = seed;
  const rnd = (n) => {
    s = (Math.imul(s, 1103515245) + 12345) & 0x7fffffff;
    return (s >> 12) % n;
  };
  for (let i = 0; i < count; i++) {
    const x = rnd(14);
    const y = rnd(14);
    px(ctx, x, y + 1, colors[1], 3, 1);
    px(ctx, x + rnd(2), y, colors[0], 2, 2);
    px(ctx, x + 1, y, colors[2]);
    if (i % 3 === 0) px(ctx, x + 1, y + 1, colors[3]);
  }
}

function px(ctx, x, y, color, w = 1, h = 1) {
  ctx.fillStyle = color;
  ctx.fillRect(x, y, w, h);
}

let _grainImgData = null;

function fillGrain(ctx, base, jitter, seed, horizBias = 0) {
  if (!_grainImgData) {
    _grainImgData = typeof ImageData !== 'undefined'
      ? new ImageData(16, 16)
      : ctx.createImageData(16, 16);
  }
  const data = _grainImgData.data;
  const r0 = base[0];
  const g0 = base[1];
  const b0 = base[2];
  let idx = 0;
  for (let y = 0; y < 16; y++) {
    const rowShift = horizBias ? (hash2d(0, y, seed + 99) - 0.5) * horizBias : 0;
    for (let x = 0; x < 16; x++) {
      const n = (hash2d(x, y, seed) - 0.5) * 2 * jitter + rowShift;
      data[idx++] = clampByte(r0 + n);
      data[idx++] = clampByte(g0 + n);
      data[idx++] = clampByte(b0 + n);
      data[idx++] = 255;
    }
  }
  ctx.putImageData(_grainImgData, 0, 0);
}

const WOOL_PALETTE = {
  white_wool: [233, 236, 236],
  orange_wool: [240, 118, 19],
  magenta_wool: [189, 68, 179],
  light_blue_wool: [58, 175, 217],
  yellow_wool: [248, 198, 39],
  lime_wool: [112, 185, 25],
  pink_wool: [237, 141, 172],
  gray_wool: [62, 68, 71],
  light_gray_wool: [142, 142, 134],
  cyan_wool: [21, 137, 145],
  purple_wool: [121, 42, 172],
  blue_wool: [53, 57, 157],
  brown_wool: [114, 71, 40],
  green_wool: [84, 109, 27],
  red_wool: [161, 39, 34],
  black_wool: [21, 21, 26],
};

function drawPistonSideHorizontal(ctx, headOnRight) {
  fillGrain(ctx, [120, 120, 120], 14, 13);
  if (headOnRight) {
    px(ctx, 4, 0, '#5a5a5a', 1, 16);
    px(ctx, 8, 0, '#5a5a5a', 1, 16);
    px(ctx, 0, 5, '#5a5a5a', 10, 1);
    px(ctx, 0, 11, '#5a5a5a', 10, 1);
    px(ctx, 10, 0, '#4c4c50', 2, 16);
    px(ctx, 10, 2, '#888890', 1, 3);
    px(ctx, 10, 11, '#888890', 1, 3);
    px(ctx, 12, 0, '#b8945f', 4, 16);
    px(ctx, 15, 0, '#caa873', 1, 16);
    px(ctx, 12, 0, '#7d6038', 1, 16);
  } else {
    px(ctx, 7, 0, '#5a5a5a', 1, 16);
    px(ctx, 11, 0, '#5a5a5a', 1, 16);
    px(ctx, 6, 5, '#5a5a5a', 10, 1);
    px(ctx, 6, 11, '#5a5a5a', 10, 1);
    px(ctx, 4, 0, '#4c4c50', 2, 16);
    px(ctx, 5, 2, '#888890', 1, 3);
    px(ctx, 5, 11, '#888890', 1, 3);
    px(ctx, 0, 0, '#b8945f', 4, 16);
    px(ctx, 0, 0, '#caa873', 1, 16);
    px(ctx, 3, 0, '#7d6038', 1, 16);
  }
}

function drawItemSprite(itemKey, ctx) {
  const k = String(itemKey || '').toLowerCase().replace(/^minecraft:/, '');
  ctx.clearRect(0, 0, 16, 16);

  if (k.includes('diamond_sword')) {
    // Classic Minecraft diagonal pixel-art diamond sword
    const blade = [
      [13, 1], [14, 1], [14, 2],
      [12, 2], [13, 2], [13, 3],
      [11, 3], [12, 3], [12, 4],
      [10, 4], [11, 4], [11, 5],
      [9, 5], [10, 5], [10, 6],
      [8, 6], [9, 6], [9, 7],
      [7, 7], [8, 7], [8, 8],
    ];
    for (const [x, y] of blade) px(ctx, x, y, '#29b6d6');
    for (let i = 0; i < 6; i++) px(ctx, 13 - i, 2 + i, '#6ff2ff');
    for (let i = 0; i < 6; i++) px(ctx, 12 - i, 1 + i, '#167d96');
    // Crossguard
    px(ctx, 4, 8, '#1a6678', 2, 2);
    px(ctx, 6, 9, '#238ca3', 2, 2);
    px(ctx, 7, 10, '#1a6678', 2, 2);
    // Wooden hilt & pommel
    px(ctx, 4, 10, '#6e4923', 2, 2);
    px(ctx, 3, 11, '#8c5e2e', 2, 2);
    px(ctx, 2, 12, '#543518', 2, 2);
    px(ctx, 1, 13, '#29b6d6', 2, 2);
    return true;
  }

  if (k.includes('diamond')) {
    // Iconic Minecraft faceted cyan diamond gem
    px(ctx, 5, 2, '#1c6d82', 6, 1);
    px(ctx, 4, 3, '#1c6d82', 8, 1);
    px(ctx, 3, 4, '#1c6d82', 10, 1);
    px(ctx, 2, 5, '#1c6d82', 12, 5);
    px(ctx, 3, 10, '#1c6d82', 10, 1);
    px(ctx, 4, 11, '#1c6d82', 8, 1);
    px(ctx, 5, 12, '#1c6d82', 6, 1);
    px(ctx, 6, 13, '#1c6d82', 4, 1);

    px(ctx, 5, 3, '#33d6e8', 6, 1);
    px(ctx, 4, 4, '#33d6e8', 8, 1);
    px(ctx, 3, 5, '#29bfd6', 10, 5);
    px(ctx, 4, 10, '#1ea2ba', 8, 1);
    px(ctx, 5, 11, '#1ea2ba', 6, 1);
    px(ctx, 6, 12, '#18889e', 4, 1);

    // Bright crystalline highlights
    px(ctx, 5, 4, '#aefbff', 3, 2);
    px(ctx, 4, 6, '#7af0ff', 2, 3);
    px(ctx, 7, 6, '#d9ffff', 2, 2);
    px(ctx, 9, 8, '#66e4f5', 2, 2);
    return true;
  }

  if (k.includes('ender_pearl') || k.includes('pearl')) {
    px(ctx, 5, 2, '#092e29', 6, 12);
    px(ctx, 3, 4, '#092e29', 10, 8);
    px(ctx, 2, 5, '#092e29', 12, 6);
    px(ctx, 4, 3, '#0e4d44', 8, 10);
    px(ctx, 3, 5, '#156e61', 10, 6);
    px(ctx, 5, 4, '#1f9987', 6, 8);
    px(ctx, 6, 5, '#4ee3cc', 4, 5);
    px(ctx, 6, 5, '#b8fff3', 2, 2);
    return true;
  }

  if (k.includes('stick') || k.includes('filter')) {
    // Classic diagonal Minecraft wooden stick
    for (let i = 0; i < 10; i++) {
      const x = 3 + i;
      const y = 12 - i;
      px(ctx, x, y, '#4e3317', 2, 2);
      px(ctx, x, y, '#8f6231', 1, 1);
      px(ctx, x + 1, y + 1, '#6b4720', 1, 1);
    }
    return true;
  }

  if (k.includes('redstone')) {
    px(ctx, 6, 4, '#ff3526', 4, 2);
    px(ctx, 4, 6, '#e01b10', 8, 3);
    px(ctx, 3, 8, '#b80e08', 10, 3);
    px(ctx, 5, 11, '#8a0804', 6, 2);
    px(ctx, 6, 6, '#ff7366', 2, 2);
    px(ctx, 9, 8, '#ff4d3d', 2, 2);
    return true;
  }

  if (k.includes('shulker')) {
    drawTextureToCanvas('shulker_box', ctx);
    return false;
  }

  if (k.includes('cobble')) {
    drawTextureToCanvas('cobblestone', ctx);
    return false;
  }

  if (k === 'iron_block') {
    fillGrain(ctx, [224, 224, 228], 5, 81, 4);
    px(ctx, 0, 0, '#9a9fa8', 16, 1); px(ctx, 0, 15, '#8c919a', 16, 1);
    px(ctx, 0, 0, '#9a9fa8', 1, 16); px(ctx, 15, 0, '#8c919a', 1, 16);
    px(ctx, 2, 2, '#f4f6fa', 6, 3);
    return false;
  }

  if (k.includes('iron_ingot') || k.includes('gold_ingot')) {
    const isGold = k.includes('gold');
    const cDark = isGold ? '#8f6210' : '#6c7078';
    const cMid = isGold ? '#f0c42a' : '#d2d6de';
    const cHi = isGold ? '#fff08a' : '#f8fafc';
    px(ctx, 2, 6, cDark, 12, 6);
    px(ctx, 3, 5, cDark, 10, 8);
    px(ctx, 3, 6, cMid, 10, 5);
    px(ctx, 4, 5, cHi, 7, 2);
    px(ctx, 4, 7, cHi, 4, 1);
    return true;
  }

  if (k.includes('wool')) {
    fillGrain(ctx, [238, 240, 242], 7, 52, 4);
    px(ctx, 0, 0, '#c6cbd2', 16, 1); px(ctx, 0, 15, '#b8bec7', 16, 1);
    px(ctx, 0, 0, '#c6cbd2', 1, 16); px(ctx, 15, 0, '#b8bec7', 1, 16);
    return false;
  }

  if (k.includes('bamboo') || k.includes('sugar_cane')) {
    const isBam = k.includes('bamboo');
    px(ctx, 6, 1, isBam ? '#4f8220' : '#5aa63c', 4, 14);
    px(ctx, 7, 1, isBam ? '#7eb839' : '#8fd45e', 2, 14);
    px(ctx, 6, 5, '#3b6318', 4, 1);
    px(ctx, 6, 10, '#3b6318', 4, 1);
    if (isBam) {
      px(ctx, 10, 3, '#6ea330', 3, 2);
      px(ctx, 3, 8, '#6ea330', 3, 2);
    }
    return true;
  }

  if (k === 'shears') {
    px(ctx, 3, 9, '#7a7e86', 4, 4); px(ctx, 9, 9, '#7a7e86', 4, 4);
    px(ctx, 4, 10, '#1e2128', 2, 2); px(ctx, 10, 10, '#1e2128', 2, 2);
    for (let i = 0; i < 6; i++) {
      px(ctx, 5 + i, 8 - i, '#c8ced8', 2, 2);
      px(ctx, 10 - i, 8 - i, '#e4e8f0', 2, 2);
    }
    return true;
  }

  if (k === 'bone_meal' || k === 'bone') {
    px(ctx, 5, 4, '#d8d4c8', 6, 8);
    px(ctx, 4, 6, '#efece2', 8, 5);
    px(ctx, 6, 5, '#ffffff', 3, 3);
    return true;
  }

  if (k === 'poppy') {
    px(ctx, 7, 8, '#3d7d28', 2, 6);
    px(ctx, 5, 4, '#d92121', 6, 5);
    px(ctx, 6, 3, '#f03e3e', 4, 4);
    px(ctx, 7, 5, '#2b1818', 2, 2);
    return true;
  }

  if (k === 'egg') {
    px(ctx, 5, 3, '#c8bfa4', 6, 10);
    px(ctx, 4, 5, '#e8e0c8', 8, 7);
    px(ctx, 5, 4, '#f5efe0', 5, 6);
    px(ctx, 6, 5, '#ffffff', 2, 2);
    return true;
  }

  if (k === 'feather') {
    for (let i = 0; i < 9; i++) {
      px(ctx, 3 + i, 12 - i, '#d4d8e0', 3, 2);
      px(ctx, 4 + i, 11 - i, '#ffffff', 2, 1);
    }
    px(ctx, 2, 13, '#9a9fa8', 2, 2);
    return true;
  }

  if (k.includes('bucket')) {
    px(ctx, 4, 5, '#686e78', 8, 8);
    px(ctx, 5, 6, '#a4aab6', 6, 6);
    if (k.includes('water')) px(ctx, 5, 5, '#3b82f6', 6, 3);
    else if (k.includes('lava')) px(ctx, 5, 5, '#f97316', 6, 3);
    return true;
  }

  if (k.includes('gunpowder')) {
    px(ctx, 5, 5, '#3b3e42', 6, 6);
    px(ctx, 4, 7, '#4f5359', 8, 4);
    px(ctx, 6, 6, '#6e737a', 4, 3);
    px(ctx, 7, 7, '#90969e', 2, 2);
    return true;
  }

  if (k.includes('wind_charge')) {
    px(ctx, 4, 4, '#93c5fd', 8, 8);
    px(ctx, 5, 3, '#dbeafe', 6, 10);
    px(ctx, 3, 5, '#dbeafe', 10, 6);
    px(ctx, 5, 5, '#ffffff', 6, 6);
    px(ctx, 6, 6, '#60a5fa', 4, 4);
    px(ctx, 7, 7, '#ffffff', 2, 2);
    return true;
  }

  if (k.includes('copper_ingot')) {
    px(ctx, 2, 6, '#7c3f24', 12, 6);
    px(ctx, 3, 5, '#7c3f24', 10, 8);
    px(ctx, 3, 6, '#d97848', 10, 5);
    px(ctx, 4, 5, '#f4a273', 7, 2);
    px(ctx, 9, 8, '#5ea88c', 2, 2);
    return true;
  }

  if (k.includes('cactus')) {
    px(ctx, 5, 2, '#3a6620', 6, 12);
    px(ctx, 6, 2, '#58822d', 4, 12);
    px(ctx, 4, 4, '#244214', 1, 1); px(ctx, 11, 6, '#244214', 1, 1);
    px(ctx, 4, 10, '#244214', 1, 1); px(ctx, 11, 11, '#244214', 1, 1);
    return true;
  }

  if (k.includes('blaze_rod')) {
    for (let i = 0; i < 10; i++) {
      px(ctx, 3 + i, 12 - i, '#b45309', 2, 2);
      px(ctx, 3 + i, 12 - i, '#facc15', 1, 1);
    }
    return true;
  }

  if (k.includes('slime_ball')) {
    px(ctx, 4, 4, '#4d8c34', 8, 8);
    px(ctx, 5, 5, '#74c65e', 6, 6);
    px(ctx, 6, 5, '#b8f4a2', 2, 2);
    return true;
  }

  if (k.includes('honey')) {
    px(ctx, 5, 3, '#b8c4cc', 6, 2);
    px(ctx, 4, 5, '#d97706', 8, 8);
    px(ctx, 5, 6, '#fbbf24', 6, 6);
    px(ctx, 6, 7, '#fef08a', 2, 3);
    return true;
  }

  if (k.includes('mace')) {
    for (let i = 0; i < 7; i++) px(ctx, 3 + i, 12 - i, '#93c5fd', 2, 2);
    px(ctx, 8, 2, '#374151', 6, 6);
    px(ctx, 9, 3, '#6b7280', 4, 4);
    px(ctx, 10, 4, '#9ca3af', 2, 2);
    return true;
  }

  // Generic Minecraft item cube/ingot
  px(ctx, 3, 5, '#595f6d', 10, 6);
  px(ctx, 4, 6, '#9ca3af', 8, 4);
  px(ctx, 5, 6, '#d1d5db', 4, 2);
  return true;
}

const CONCRETE_PALETTE = {
  white: [207, 213, 214],
  orange: [224, 97, 0],
  magenta: [169, 48, 159],
  light_blue: [35, 137, 198],
  yellow: [240, 175, 21],
  lime: [94, 168, 24],
  pink: [213, 101, 142],
  gray: [54, 57, 61],
  light_gray: [125, 125, 115],
  cyan: [21, 119, 136],
  purple: [100, 31, 156],
  blue: [44, 46, 143],
  brown: [96, 59, 31],
  green: [73, 91, 36],
  red: [142, 32, 32],
  black: [8, 10, 15],
};

const VILLAGER_PROF_STYLES = {
  farmer:        { base: [130, 88, 52],  belt: '#9c783c', buckle: '#e5c158', apron: '#6b4928', accent: '#d8b454' },
  librarian:     { base: [136, 94, 62],  belt: '#8a2222', buckle: '#f2c94c', apron: '#ece5d4', accent: '#b82a2a' },
  cleric:        { base: [112, 42, 138], belt: '#521a6e', buckle: '#f2c94c', apron: '#8e2ea8', accent: '#e8c44e' },
  armorer:       { base: [86, 62, 44],   belt: '#2f3238', buckle: '#b8c0cc', apron: '#434852', accent: '#7c8594' },
  weaponsmith:   { base: [90, 64, 46],   belt: '#28282c', buckle: '#d4d8de', apron: '#38383d', accent: '#5a5d66' },
  toolsmith:     { base: [96, 68, 48],   belt: '#342c28', buckle: '#c4cad4', apron: '#4c4644', accent: '#8c94a0' },
  butcher:       { base: [122, 82, 54],  belt: '#992020', buckle: '#d4d8de', apron: '#eaece8', accent: '#c93434' },
  cartographer:  { base: [126, 94, 60],  belt: '#4a321e', buckle: '#eab308', apron: '#5a8e9c', accent: '#78bfd0' },
  fletcher:      { base: [118, 96, 62],  belt: '#543820', buckle: '#d8b048', apron: '#7c6e46', accent: '#e4dec8' },
  fisherman:     { base: [104, 86, 64],  belt: '#3f5a78', buckle: '#c8a862', apron: '#566e80', accent: '#98b4c8' },
  leatherworker: { base: [112, 68, 42],  belt: '#462614', buckle: '#d49a4a', apron: '#7a3e22', accent: '#a85a32' },
  mason:         { base: [108, 76, 54],  belt: '#3c3e44', buckle: '#aeb4be', apron: '#5c5e64', accent: '#888c96' },
  shepherd:      { base: [118, 86, 58],  belt: '#523822', buckle: '#e0c060', apron: '#dfd8ca', accent: '#f4f0e8' },
  nitwit:        { base: [58, 122, 42],  belt: '#4a321e', buckle: '#8c6234', apron: '#4d9c38', accent: '#74bf56' },
};

const VILLAGER_BIOME_STYLES = {
  plains:  { base: [116, 80, 54],  trim: '#4a321e', accent: '#eab308' },
  desert:  { base: [204, 152, 92], trim: '#c86428', accent: '#28a09c' },
  jungle:  { base: [168, 120, 52], trim: '#527828', accent: '#3d2814' },
  savanna: { base: [188, 92, 44],  trim: '#e4d4a8', accent: '#9e381c' },
  snow:    { base: [78, 146, 168], trim: '#eaf2f8', accent: '#3c7a94' },
  swamp:   { base: [84, 72, 98],   trim: '#4a6e34', accent: '#769c4c' },
  taiga:   { base: [118, 60, 44],  trim: '#8c8a86', accent: '#543228' },
};

const VILLAGER_LEVEL_BADGE_HEX = {
  stone: '#9ca3af',
  iron: '#e2e8f0',
  gold: '#facc15',
  emerald: '#10b981',
  diamond: '#38bdf8',
};

const WOLF_COAT_STYLES = {
  pale:     { fur: [202, 198, 194], mane: [176, 172, 168], snout: '#d6d2cc' },
  woods:    { fur: [148, 108, 72],  mane: [116, 82, 54],   snout: '#c4986c' },
  ashen:    { fur: [144, 152, 162], mane: [112, 120, 130], snout: '#b8c0ca' },
  black:    { fur: [44, 44, 52],    mane: [30, 30, 38],    snout: '#52525b' },
  chestnut: { fur: [126, 76, 48],   mane: [94, 54, 34],    snout: '#9a6242' },
  rusty:    { fur: [176, 98, 52],   mane: [144, 72, 36],   snout: '#d48a54' },
  snowy:    { fur: [232, 238, 244], mane: [208, 218, 228], snout: '#f1f5f9' },
  spotted:  { fur: [188, 152, 106], mane: [132, 92, 56],   snout: '#d4b484' },
  striped:  { fur: [174, 134, 78],  mane: [124, 88, 46],   snout: '#cfa468' },
};

const AXOLOTL_COAT_STYLES = {
  lucy: { body: [242, 174, 202], belly: '#fce7f3', stripe: '#ec4899', mouth: '#be185d' },
  wild: { body: [132, 98, 72],   belly: '#c4a484', stripe: '#6b4c32', mouth: '#4a321e' },
  gold: { body: [246, 206, 82],  belly: '#fef3c7', stripe: '#d97706', mouth: '#b45309' },
  cyan: { body: [192, 230, 238], belly: '#ecfeff', stripe: '#38bdf8', mouth: '#0284c7' },
  blue: { body: [96, 108, 206],  belly: '#c7d2fe', stripe: '#ea580c', mouth: '#4338ca' },
};

// W20: Parrot 5 official 1.21.4 variants + Rabbit 6 coats & Killer Bunny (99 -> 'evil')
const PARROT_COAT_STYLES = {
  red_blue:    { body: [204, 34, 34],   head: [218, 42, 38],   wing: [38, 78, 198],   accent: '#facc15', cheek: '#f1f5f9' },
  blue:        { body: [34, 84, 208],   head: [42, 98, 224],   wing: [242, 200, 44],  accent: '#38bdf8', cheek: '#e2e8f0' },
  green:       { body: [96, 176, 38],   head: [112, 194, 48],  wing: [58, 134, 28],   accent: '#facc15', cheek: '#f8fafc' },
  yellow_blue: { body: [38, 166, 198],  head: [236, 198, 48],  wing: [34, 114, 196],  accent: '#fde047', cheek: '#f8fafc' },
  grey:        { body: [164, 168, 174], head: [186, 190, 196], wing: [118, 122, 128], accent: '#facc15', cheek: '#f97316' },
};

const RABBIT_COAT_STYLES = {
  brown:           { fur: [142, 108, 74],  belly: '#cbb194', patch: '#6b4d32', eye: '#3b2416', nose: '#e8a4a4' },
  white:           { fur: [236, 236, 238], belly: '#ffffff', patch: '#d4d4d8', eye: '#b91c1c', nose: '#f4a8b8' },
  black:           { fur: [34, 34, 38],    belly: '#4b4b52', patch: '#1c1c20', eye: '#18181b', nose: '#6b5558' },
  white_splotched: { fur: [232, 232, 234], belly: '#ffffff', patch: '#2b2b30', eye: '#1e1b24', nose: '#f4a8b8' },
  gold:            { fur: [224, 188, 118], belly: '#f6e3b8', patch: '#b88b42', eye: '#4a3216', nose: '#e8a4a4' },
  salt:            { fur: [138, 124, 108], belly: '#c6bab0', patch: '#5c5248', eye: '#27272a', nose: '#d89b9b' },
  evil:            { fur: [244, 244, 248], belly: '#ffffff', patch: '#e2e8f0', eye: '#dc2626', nose: '#b91c1c', killer: true },
};

function drawEndPortalVoidFrame(ctx, frameIdx = 0, dw = 16, dh = 16) {
  ctx.clearRect(0, 0, dw, dh);
  ctx.fillStyle = '#040d12';
  ctx.fillRect(0, 0, dw, dh);
  const f = (frameIdx | 0);
  // Subtle swirling teal-indigo void nebula bands
  for (let y = 0; y < dh; y++) {
    for (let x = 0; x < dw; x++) {
      const h = hash2d((x + f) & 15, (y + (f >> 1)) & 15, 911);
      if (h > 0.78) {
        ctx.fillStyle = h > 0.90 ? '#0c2330' : '#071822';
        ctx.fillRect(x, y, 1, 1);
      }
    }
  }
  // Twinkling cyan / violet / emerald / gold End stars
  const stars = [
    [2, 3, '#22d3ee', 0], [11, 2, '#a855f7', 2], [6, 7, '#34d399', 4],
    [13, 9, '#facc15', 1], [4, 12, '#38bdf8', 3], [9, 14, '#c084fc', 5],
    [14, 5, '#67e8f9', 6], [1, 9, '#e879f9', 7], [8, 4, '#5eead4', 2],
    [12, 13, '#fde047', 4],
  ];
  for (let i = 0; i < stars.length; i++) {
    const [sx0, sy0, col, ph] = stars[i];
    const sx = (sx0 + ((f + ph) >> 2)) % dw;
    const sy = (sy0 + ((f + ph) >> 3)) % dh;
    const twinkle = ((f + ph) % 6) < 4;
    ctx.fillStyle = twinkle ? col : '#0f3848';
    ctx.fillRect(sx, sy, 1, 1);
  }
}

const COPPER_GOLEM_STAGE_STYLES = {
  unaffected: { base: [202, 112, 68],  seam: '#7c3c22', patina: '#56a890', patinaCount: 1, hi: '#e28f5e', eyeBg: '#134e4a', eye: '#34d399', eyeHi: '#a7f3d0', nose: '#9a4e2c' },
  exposed:    { base: [162, 126, 102], seam: '#6a4432', patina: '#669e84', patinaCount: 2, hi: '#c89a7c', eyeBg: '#134e4a', eye: '#34d399', eyeHi: '#a7f3d0', nose: '#845842' },
  weathered:  { base: [104, 156, 124], seam: '#3b644e', patina: '#8e6850', patinaCount: 2, hi: '#7ec09a', eyeBg: '#114440', eye: '#2dd4bf', eyeHi: '#99f6e4', nose: '#527a66' },
  oxidized:   { base: [80, 162, 134],  seam: '#265c4c', patina: '#66c4a4', patinaCount: 3, hi: '#8ae0c2', eyeBg: '#0f3a36', eye: '#5eead4', eyeHi: '#ccfbf1', nose: '#3c7c68' },
};

function drawTextureToCanvas(kind, ctx) {
  ctx.clearRect(0, 0, 16, 16);

  if (kind.startsWith('item_')) {
    return drawItemSprite(kind.slice(5), ctx);
  }

  const art = drawPixelArt(kind, ctx);
  if (art !== undefined) return art;

  if (kind in WOOL_PALETTE) {
    const rgb = WOOL_PALETTE[kind];
    fillGrain(ctx, rgb, 11, kind.length * 13, 4);
    for (let y = 0; y < 16; y += 2) {
      for (let x = (y % 4 === 0 ? 0 : 1); x < 16; x += 2) {
        px(ctx, x, y, 'rgba(0,0,0,0.06)');
      }
    }
    return false;
  }
  if (kind.endsWith('_concrete_powder')) {
    const col = kind.slice(0, -'_concrete_powder'.length);
    const rgb = CONCRETE_PALETTE[col] || WOOL_PALETTE[`${col}_wool`] || [152, 156, 162];
    const bright = [clampByte(rgb[0] * 1.07 + 6), clampByte(rgb[1] * 1.07 + 6), clampByte(rgb[2] * 1.07 + 6)];
    fillGrain(ctx, bright, 16, hashStr(kind));
    // Borderless fine sand-grain quartz speckles (zero dark border)
    const lightSpec = `rgb(${clampByte(bright[0] + 24)},${clampByte(bright[1] + 24)},${clampByte(bright[2] + 24)})`;
    const darkSpec = `rgb(${clampByte(bright[0] - 24)},${clampByte(bright[1] - 24)},${clampByte(bright[2] - 24)})`;
    for (let y = 0; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        const h = hash2d(x, y, hashStr(kind) + 31);
        if (h > 0.84) px(ctx, x, y, lightSpec);
        else if (h < 0.14) px(ctx, x, y, darkSpec);
      }
    }
    return false;
  }
  if (kind.endsWith('_concrete')) {
    const col = kind.slice(0, -'_concrete'.length);
    const rgb = CONCRETE_PALETTE[col] || WOOL_PALETTE[`${col}_wool`] || [130, 134, 140];
    // Borderless matte concrete (ultra-fine subtle matte variation, zero seam lines)
    fillGrain(ctx, rgb, 2.2, hashStr(kind));
    return false;
  }
  if (kind === 'dragon_egg') {
    // Deep obsidian black egg with vibrant Ender magenta/violet speckles
    fillGrain(ctx, [16, 12, 22], 6, 409);
    const spots = [
      [2, 2, '#4a1568'], [3, 2, '#7b1fa2'], [11, 3, '#5e1a80'], [12, 4, '#a832c4'],
      [6, 5, '#3b1054'], [7, 6, '#8e24aa'], [1, 8, '#6a1b9a'], [13, 9, '#9c27b0'],
      [4, 11, '#521470'], [5, 11, '#ba38d8'], [9, 12, '#7b1fa2'], [10, 13, '#4a1568'],
      [2, 14, '#8e24aa'], [8, 2, '#3d1254'], [14, 13, '#6a1b9a'], [6, 9, '#a832c4'],
    ];
    for (const [sx, sy, sc] of spots) px(ctx, sx, sy, sc, 2, 1);
    px(ctx, 4, 4, '#2a1238', 1, 1);
    px(ctx, 10, 7, '#c842e8', 1, 1);
    px(ctx, 3, 12, '#c842e8', 1, 1);
    return false;
  }
  if (kind.startsWith('mob_villager_prof_') || kind.startsWith('mob_zombie_villager_prof_')) {
    const isZomb = kind.startsWith('mob_zombie_villager_prof_');
    const rest = kind.slice(isZomb ? 'mob_zombie_villager_prof_'.length : 'mob_villager_prof_'.length);
    const lvlM = /^(.*)_lvl_(stone|iron|gold|emerald|diamond)$/.exec(rest);
    const prof = lvlM ? lvlM[1] : rest;
    const lvl = lvlM ? lvlM[2] : '';
    const st = VILLAGER_PROF_STYLES[prof] || VILLAGER_PROF_STYLES.farmer;
    const baseRgb = isZomb ? [Math.max(40, st.base[0] - 26), Math.min(220, st.base[1] + 18), Math.max(30, st.base[2] - 12)] : st.base;
    fillGrain(ctx, baseRgb, 9, hashStr(kind));
    // Profession apron / vest / sash
    px(ctx, 2, 1, st.apron, 12, 13);
    px(ctx, 4, 0, st.accent, 8, 2);
    px(ctx, 0, 9, st.belt, 16, 2);
    px(ctx, 6, 9, lvl ? (VILLAGER_LEVEL_BADGE_HEX[lvl] || st.buckle) : st.buckle, 4, 2);
    if (prof === 'librarian' || prof === 'cleric' || prof === 'butcher') {
      px(ctx, 7, 2, st.accent, 2, 7);
    } else if (prof === 'cartographer' || prof === 'fletcher' || prof === 'fisherman') {
      for (let i = 0; i < 8; i++) px(ctx, 2 + i, 1 + i, st.accent, 2, 1);
    }
    if (isZomb) {
      px(ctx, 2, 5, '#567844', 3, 3);
      px(ctx, 11, 11, '#567844', 3, 3);
    }
    return false;
  }
  if (
    kind.startsWith('mob_villager_biome_') || kind.startsWith('mob_villager_legs_') ||
    kind.startsWith('mob_zombie_villager_biome_') || kind.startsWith('mob_zombie_villager_legs_')
  ) {
    const isZomb = kind.startsWith('mob_zombie_villager_');
    const isLegs = kind.includes('_legs_');
    const biome = kind.replace(/^mob_(?:zombie_)?villager_(?:biome|legs)_/, '');
    const st = VILLAGER_BIOME_STYLES[biome] || VILLAGER_BIOME_STYLES.plains;
    const baseRgb = isZomb ? [Math.max(40, st.base[0] - 24), Math.min(220, st.base[1] + 16), Math.max(30, st.base[2] - 10)] : st.base;
    fillGrain(ctx, baseRgb, 9, hashStr(kind));
    px(ctx, 0, 12, st.trim, 16, 2);
    if (!isLegs) {
      px(ctx, 0, 10, st.trim, 16, 2);
      px(ctx, 6, 10, st.accent, 4, 2);
      px(ctx, 3, 2, st.accent, 10, 2);
    }
    if (isZomb) px(ctx, 3, 4, '#567844', 3, 3);
    return false;
  }
  if (kind === 'mob_villager_hat_straw') {
    fillGrain(ctx, [218, 184, 92], 12, 701, 6);
    px(ctx, 0, 12, '#9e3824', 16, 2);
    px(ctx, 0, 0, '#a88438', 16, 1);
    return false;
  }
  if (kind === 'mob_villager_hat_book') {
    fillGrain(ctx, [156, 36, 36], 8, 702);
    px(ctx, 0, 0, '#e5c158', 16, 2);
    px(ctx, 0, 14, '#e5c158', 16, 2);
    px(ctx, 1, 12, '#f2ead8', 14, 2);
    return false;
  }
  if (kind === 'mob_villager_hat_fisherman') {
    fillGrain(ctx, [168, 142, 98], 10, 703);
    px(ctx, 0, 10, '#5a6e4a', 16, 2);
    px(ctx, 4, 9, '#d8c89c', 2, 3);
    return false;
  }
  if (kind === 'mob_villager_hat_shepherd') {
    fillGrain(ctx, [224, 214, 196], 11, 704);
    px(ctx, 0, 11, '#7a5a3a', 16, 3);
    return false;
  }
  if (kind === 'mob_villager_hat_armorer') {
    fillGrain(ctx, [82, 88, 96], 9, 705);
    px(ctx, 2, 6, '#1e2228', 12, 4);
    px(ctx, 0, 0, '#aeb6c2', 16, 2);
    return false;
  }
  if (kind === 'mob_villager_hat_desert') {
    fillGrain(ctx, [232, 216, 178], 8, 706, 4);
    px(ctx, 0, 11, '#28a09c', 16, 3);
    px(ctx, 6, 10, '#eab308', 4, 3);
    return false;
  }
  if (kind === 'mob_villager_hat_swamp') {
    fillGrain(ctx, [72, 118, 46], 12, 707);
    px(ctx, 2, 2, '#528a34', 12, 12);
    px(ctx, 7, 0, '#3a6624', 2, 16);
    px(ctx, 0, 7, '#3a6624', 16, 2);
    return false;
  }
  if (kind === 'mob_villager_hat_butcher') {
    fillGrain(ctx, [178, 34, 34], 8, 708);
    px(ctx, 0, 11, '#f1f5f9', 16, 2);
    px(ctx, 6, 5, '#fca5a5', 4, 4);
    return false;
  }
  if (kind === 'mob_villager_hat_fletcher') {
    fillGrain(ctx, [122, 92, 54], 10, 709);
    px(ctx, 0, 12, '#6b4c28', 16, 3);
    px(ctx, 11, 2, '#e2e8f0', 2, 8);
    px(ctx, 12, 1, '#dc2626', 2, 3);
    return false;
  }
  if (kind === 'end_portal_void') {
    drawEndPortalVoidFrame(ctx, 0, 16, 16);
    return false;
  }
  if (kind === 'end_crystal_glass') {
    ctx.clearRect(0, 0, 16, 16);
    px(ctx, 0, 0, 'rgba(248, 224, 255, 0.88)', 16, 2);
    px(ctx, 0, 14, 'rgba(248, 224, 255, 0.88)', 16, 2);
    px(ctx, 0, 2, 'rgba(244, 180, 248, 0.84)', 2, 12);
    px(ctx, 14, 2, 'rgba(244, 180, 248, 0.84)', 2, 12);
    px(ctx, 2, 2, 'rgba(217, 70, 239, 0.16)', 12, 12);
    px(ctx, 2, 2, 'rgba(255, 255, 255, 0.72)', 3, 1);
    return true;
  }
  if (kind === 'end_crystal_core') {
    fillGrain(ctx, [186, 34, 198], 18, 712);
    px(ctx, 0, 0, '#701a75', 16, 1); px(ctx, 0, 15, '#701a75', 16, 1);
    px(ctx, 0, 0, '#701a75', 1, 16); px(ctx, 15, 0, '#701a75', 1, 16);
    px(ctx, 4, 4, '#f0abfc', 8, 8);
    px(ctx, 6, 6, '#ffffff', 4, 4);
    return false;
  }
  if (kind === 'mob_slime_outer') {
    ctx.clearRect(0, 0, 16, 16);
    px(ctx, 0, 0, 'rgba(128, 206, 94, 0.62)', 16, 16);
    px(ctx, 1, 1, 'rgba(156, 226, 120, 0.56)', 14, 14);
    px(ctx, 2, 2, 'rgba(196, 248, 164, 0.42)', 4, 3);
    return true;
  }
  if (kind === 'mob_slime_inner') {
    fillGrain(ctx, [98, 184, 72], 12, 714);
    px(ctx, 2, 2, '#78c858', 5, 4);
    return false;
  }
  if (/^(?:attached_)?(melon|pumpkin)_stem(?:_age(\d))?$/.test(kind)) {
    const sm = /^(attached_)?(melon|pumpkin)_stem(?:_age(\d))?$/.exec(kind);
    const isAtt = !!sm[1];
    const age = sm[3] !== undefined ? Math.max(0, Math.min(7, Number(sm[3]))) : (isAtt ? 7 : 5);
    const tr = Math.min(255, age * 32);
    const tg = Math.max(0, 255 - age * 8);
    const tb = Math.min(255, age * 4);
    const colMain = `rgb(${tr},${tg},${tb})`;
    const colDark = `rgb(${Math.round(tr * 0.72)},${Math.round(tg * 0.72)},${Math.round(tb * 0.72)})`;
    ctx.clearRect(0, 0, 16, 16);
    if (isAtt) {
      px(ctx, 7, 7, colMain, 2, 9);
      px(ctx, 7, 6, colMain, 9, 2);
      px(ctx, 5, 10, colDark, 2, 2);
      px(ctx, 9, 4, colDark, 3, 2);
    } else {
      const h = (age + 1) * 2;
      px(ctx, 7, 16 - h, colMain, 2, h);
      if (age >= 2) { px(ctx, 4, 16 - Math.floor(h * 0.65), colDark, 3, 2); px(ctx, 9, 16 - Math.floor(h * 0.45), colDark, 3, 2); }
      if (age >= 5) { px(ctx, 5, 16 - Math.floor(h * 0.9), colMain, 6, 2); }
    }
    return true;
  }
  const wolfDynM = /^mob_wolf(?:_(woods|ashen|black|chestnut|rusty|snowy|spotted|striped))?(?:_(tame|angry))?_(face|fur|mane)$/.exec(kind);
  if (wolfDynM) {
    const [, vName, mood, part] = wolfDynM;
    const st = WOLF_COAT_STYLES[vName || 'pale'] || WOLF_COAT_STYLES.pale;
    if (part === 'mane') {
      fillGrain(ctx, st.mane, 12, hashStr(kind));
      px(ctx, 0, 12, st.snout, 16, 4);
      return false;
    }
    fillGrain(ctx, st.fur, 10, hashStr(kind));
    if (vName === 'spotted') {
      px(ctx, 2, 3, '#4a321e', 4, 3); px(ctx, 10, 9, '#4a321e', 4, 4);
    } else if (vName === 'striped') {
      px(ctx, 0, 4, '#5c3c1e', 16, 2); px(ctx, 0, 10, '#5c3c1e', 16, 2);
    }
    if (part === 'face') {
      const eyeBg = mood === 'angry' ? '#ef4444' : '#f8fafc';
      const pupil = mood === 'angry' ? '#7f1d1d' : '#18181b';
      px(ctx, 2, 5, eyeBg, 3, 2); px(ctx, 3, 5, pupil, 2, 2);
      px(ctx, 11, 5, eyeBg, 3, 2); px(ctx, 11, 5, pupil, 2, 2);
      px(ctx, 5, 9, st.snout, 6, 5); px(ctx, 6, 10, '#27272a', 4, 2);
    }
    return false;
  }
  const axoDynM = /^mob_axolotl_(lucy|wild|gold|cyan|blue)_(face|body)$/.exec(kind);
  if (axoDynM) {
    const [, vName, part] = axoDynM;
    const st = AXOLOTL_COAT_STYLES[vName] || AXOLOTL_COAT_STYLES.lucy;
    fillGrain(ctx, st.body, 8, hashStr(kind));
    if (part === 'body') {
      px(ctx, 0, 11, st.belly, 16, 5);
      px(ctx, 5, 2, st.stripe, 6, 2);
    } else {
      px(ctx, 3, 6, '#1e1b2e', 2, 2); px(ctx, 11, 6, '#1e1b2e', 2, 2);
      px(ctx, 5, 10, st.mouth, 6, 1);
    }
    return false;
  }
  const parrotDynM = /^mob_parrot_(red_blue|blue|green|yellow_blue|grey)_(face|head|body|wing)$/.exec(kind);
  if (parrotDynM) {
    const [, vName, part] = parrotDynM;
    const st = PARROT_COAT_STYLES[vName] || PARROT_COAT_STYLES.red_blue;
    if (part === 'wing') {
      fillGrain(ctx, st.wing, 9, hashStr(kind));
      px(ctx, 0, 0, st.accent, 16, 3);
      return false;
    }
    if (part === 'body') {
      fillGrain(ctx, st.body, 9, hashStr(kind));
      px(ctx, 3, 10, st.accent, 10, 4);
      return false;
    }
    fillGrain(ctx, st.head, 8, hashStr(kind));
    if (part === 'face') {
      px(ctx, 1, 5, st.cheek, 5, 5); px(ctx, 10, 5, st.cheek, 5, 5);
      px(ctx, 2, 6, '#18181b', 3, 3); px(ctx, 11, 6, '#18181b', 3, 3);
      px(ctx, 2, 6, '#f8fafc', 1, 1); px(ctx, 11, 6, '#f8fafc', 1, 1);
      px(ctx, 6, 7, '#3f3f46', 4, 6);
    }
    return false;
  }
  const rabbitDynM = /^mob_rabbit_(brown|white|black|white_splotched|gold|salt|evil)_(face|fur)$/.exec(kind);
  if (rabbitDynM) {
    const [, vName, part] = rabbitDynM;
    const st = RABBIT_COAT_STYLES[vName] || RABBIT_COAT_STYLES.brown;
    fillGrain(ctx, st.fur, 8, hashStr(kind));
    if (vName === 'white_splotched' || vName === 'salt') {
      px(ctx, 2, 2, st.patch, 4, 4); px(ctx, 10, 8, st.patch, 5, 5); px(ctx, 4, 11, st.patch, 4, 3);
    }
    if (part === 'fur') {
      px(ctx, 0, 12, st.belly, 16, 4);
    } else {
      px(ctx, 2, 5, st.eye, 3, 3); px(ctx, 11, 5, st.eye, 3, 3);
      if (st.killer) {
        px(ctx, 1, 4, '#ef4444', 5, 1); px(ctx, 10, 4, '#ef4444', 5, 1);
        px(ctx, 3, 6, '#fca5a5', 1, 1); px(ctx, 12, 6, '#fca5a5', 1, 1);
        px(ctx, 5, 11, '#b91c1c', 6, 3);
      } else {
        px(ctx, 6, 9, st.nose, 4, 2);
        px(ctx, 5, 12, st.belly, 6, 2);
      }
    }
    return false;
  }
  if (kind === 'mob_creeper_armor') {
    ctx.clearRect(0, 0, 16, 16);
    // Electric cyan crackling arcs for charged creeper scrolling lightning shell
    px(ctx, 1, 2, 'rgba(56,189,248,0.55)', 3, 2); px(ctx, 3, 4, 'rgba(186,230,253,0.92)', 2, 3);
    px(ctx, 5, 6, 'rgba(56,189,248,0.75)', 4, 2); px(ctx, 8, 8, 'rgba(224,242,254,0.95)', 2, 3);
    px(ctx, 10, 10, 'rgba(56,189,248,0.65)', 4, 2); px(ctx, 12, 12, 'rgba(186,230,253,0.88)', 3, 2);
    px(ctx, 11, 1, 'rgba(56,189,248,0.58)', 2, 4); px(ctx, 9, 4, 'rgba(186,230,253,0.82)', 3, 2);
    px(ctx, 2, 11, 'rgba(56,189,248,0.55)', 4, 2); px(ctx, 5, 13, 'rgba(224,242,254,0.85)', 2, 2);
    return true;
  }
  if (kind === 'mob_shield_face') {
    // Classic oak plank shield with riveted iron rim
    fillGrain(ctx, [164, 126, 76], 8, 521);
    for (const x of [4, 8, 12]) px(ctx, x, 2, '#6b4d28', 1, 12);
    px(ctx, 0, 0, '#9ca3af', 16, 2); px(ctx, 0, 14, '#9ca3af', 16, 2);
    px(ctx, 0, 0, '#9ca3af', 2, 16); px(ctx, 14, 0, '#9ca3af', 2, 16);
    px(ctx, 1, 1, '#e2e8f0', 14, 1); px(ctx, 1, 1, '#e2e8f0', 1, 14);
    px(ctx, 6, 6, '#94a3b8', 4, 4); px(ctx, 7, 7, '#cbd5e1', 2, 2);
    return false;
  }
  if (kind.startsWith('mob_copper_golem_') && (kind.endsWith('_body') || kind.endsWith('_face'))) {
    const isFace = kind.endsWith('_face');
    const stageRaw = kind.replace(/^mob_copper_golem_/, '').replace(/_(body|face)$/, '');
    const stage = (stageRaw && stageRaw in COPPER_GOLEM_STAGE_STYLES) ? stageRaw : 'unaffected';
    const st = COPPER_GOLEM_STAGE_STYLES[stage];
    fillGrain(ctx, st.base, 10, hashStr(kind));
    px(ctx, 0, 0, st.seam, 16, 1); px(ctx, 0, 15, st.seam, 16, 1);
    px(ctx, 2, 2, st.patina, 4, 3);
    if (st.patinaCount >= 2) px(ctx, 10, 9, st.patina, 4, 4);
    if (st.patinaCount >= 3) { px(ctx, 8, 2, st.patina, 5, 3); px(ctx, 1, 10, st.patina, 5, 4); }
    px(ctx, 6, 6, st.hi, 4, 3);
    if (isFace) {
      px(ctx, 1, 3, st.seam, 14, 2);
      px(ctx, 2, 5, st.eyeBg, 4, 3); px(ctx, 10, 5, st.eyeBg, 4, 3);
      px(ctx, 3, 6, st.eye, 2, 2); px(ctx, 11, 6, st.eye, 2, 2);
      px(ctx, 3, 6, st.eyeHi, 1, 1); px(ctx, 11, 6, st.eyeHi, 1, 1);
      px(ctx, 6, 9, st.nose, 4, 5);
    }
    return false;
  }
  if (kind === 'mob_breeze_wind') {
    ctx.clearRect(0, 0, 16, 16);
    // Seamless wrapping swirling cyan-white wind vortex ribbons with open alpha gaps
    const bands = [
      [0, 1, 9, 2, 'rgba(218, 240, 255, 0.85)'],
      [6, 2, 10, 2, 'rgba(170, 212, 248, 0.68)'],
      [11, 4, 5, 2, 'rgba(235, 248, 255, 0.82)'],
      [0, 4, 4, 2, 'rgba(235, 248, 255, 0.82)'],
      [2, 7, 11, 2, 'rgba(196, 228, 255, 0.78)'],
      [9, 10, 7, 2, 'rgba(164, 198, 246, 0.65)'],
      [0, 10, 5, 2, 'rgba(164, 198, 246, 0.65)'],
      [4, 13, 10, 2, 'rgba(226, 244, 255, 0.88)'],
    ];
    for (const [bx, by, bw, bh, bc] of bands) px(ctx, bx, by, bc, bw, bh);
    // Bright crisp wind highlights
    px(ctx, 2, 1, 'rgba(255, 255, 255, 0.92)', 4, 1);
    px(ctx, 5, 7, 'rgba(255, 255, 255, 0.90)', 5, 1);
    px(ctx, 7, 13, 'rgba(255, 255, 255, 0.92)', 4, 1);
    return true;
  }
  if (kind === 'mob_breeze_eyes') {
    ctx.clearRect(0, 0, 16, 16);
    // Fullbright golden-yellow Breeze eyes matching official 8x8 breeze_eyes UV layout
    px(ctx, 2, 8, '#facc15', 4, 3);
    px(ctx, 10, 8, '#facc15', 4, 3);
    px(ctx, 3, 8, '#fef08a', 2, 2);
    px(ctx, 11, 8, '#fef08a', 2, 2);
    px(ctx, 3, 8, '#ffffff', 1, 1);
    px(ctx, 11, 8, '#ffffff', 1, 1);
    return true;
  }

  switch (kind) {
    case 'smooth_stone':
    case 'solid': {
      // Authentic Minecraft Smooth Stone: clean bright matte grey with subtle 1px recessed slab seam
      fillGrain(ctx, [164, 164, 164], 5, 1, 5);
      px(ctx, 0, 0, '#9a9a9a', 16, 1);
      px(ctx, 0, 15, '#8c8c8c', 16, 1);
      px(ctx, 0, 0, '#9e9e9e', 1, 16);
      px(ctx, 15, 0, '#8a8a8a', 1, 16);
      px(ctx, 1, 1, '#b8b8b8', 14, 1);
      px(ctx, 1, 1, '#b4b4b4', 1, 14);
      px(ctx, 1, 14, '#9a9a9a', 14, 1);
      px(ctx, 14, 1, '#989898', 1, 14);
      return false;
    }
    case 'stone_bricks':
    case 'cracked_stone_bricks':
    case 'mossy_stone_bricks': {
      // Authentic Minecraft Stone Bricks: 2 LARGE 8px courses in neutral light stone grey with crisp top bevels!
      fillGrain(ctx, [142, 142, 142], 8, 21, 5);
      const mortar = '#5a5a5a';
      const darkRim = '#6d6d6d';
      const hi = '#acacac';
      const hi2 = '#9c9c9c';
      // Horizontal mortar separating the 2 big 8px courses (y=7 and y=15)
      px(ctx, 0, 7, mortar, 16, 1);
      px(ctx, 0, 15, mortar, 16, 1);
      // Staggered vertical seams (only 1 per course, exactly like vanilla Minecraft!)
      px(ctx, 7, 0, mortar, 1, 8);
      px(ctx, 15, 8, mortar, 1, 8);
      // Soft stone top-left bevel highlights along each big course
      px(ctx, 0, 0, hi, 7, 1); px(ctx, 8, 0, hi, 8, 1);
      px(ctx, 0, 1, hi2, 7, 1); px(ctx, 8, 1, hi2, 8, 1);
      px(ctx, 8, 0, hi, 1, 7);
      px(ctx, 0, 8, hi, 15, 1);
      px(ctx, 0, 9, hi2, 15, 1);
      px(ctx, 0, 8, hi, 1, 7);
      // Subtle lower bevel shadow right above mortar
      px(ctx, 0, 6, darkRim, 7, 1); px(ctx, 8, 6, darkRim, 8, 1);
      px(ctx, 0, 14, darkRim, 15, 1);
      if (kind === 'cracked_stone_bricks') {
        px(ctx, 3, 2, '#484848', 1, 3); px(ctx, 4, 4, '#484848', 2, 1);
        px(ctx, 11, 10, '#484848', 1, 3); px(ctx, 10, 12, '#484848', 2, 1);
      } else if (kind === 'mossy_stone_bricks') {
        px(ctx, 5, 6, '#5c7c3a', 4, 2); px(ctx, 6, 5, '#6e9445', 2, 2);
        px(ctx, 1, 13, '#5c7c3a', 3, 2); px(ctx, 12, 7, '#6e9445', 3, 2);
      }
      return false;
    }
    case 'chiseled_stone_bricks': {
      fillGrain(ctx, [138, 138, 138], 7, 22, 4);
      px(ctx, 0, 0, '#a8a8a8', 16, 1); px(ctx, 0, 15, '#585858', 16, 1);
      px(ctx, 0, 0, '#a8a8a8', 1, 16); px(ctx, 15, 0, '#585858', 1, 16);
      px(ctx, 2, 2, '#5a5a5a', 12, 1); px(ctx, 2, 13, '#a4a4a4', 12, 1);
      px(ctx, 2, 2, '#5a5a5a', 1, 12); px(ctx, 13, 2, '#a4a4a4', 1, 12);
      px(ctx, 5, 5, '#5a5a5a', 6, 1); px(ctx, 5, 10, '#a4a4a4', 6, 1);
      px(ctx, 5, 5, '#5a5a5a', 1, 6); px(ctx, 10, 5, '#a4a4a4', 1, 6);
      return false;
    }
    case 'deepslate_bricks':
    case 'cracked_deepslate_bricks': {
      fillGrain(ctx, [86, 87, 92], 7, 23, 5);
      const mortar = '#36373b';
      const hi = '#6f7178';
      px(ctx, 0, 7, mortar, 16, 1); px(ctx, 0, 15, mortar, 16, 1);
      px(ctx, 7, 0, mortar, 1, 8); px(ctx, 15, 8, mortar, 1, 8);
      px(ctx, 0, 0, hi, 7, 1); px(ctx, 8, 0, hi, 8, 1);
      px(ctx, 0, 8, hi, 15, 1);
      if (kind === 'cracked_deepslate_bricks') {
        px(ctx, 4, 2, '#28292c', 1, 3); px(ctx, 11, 10, '#28292c', 1, 3);
      }
      return false;
    }
    case 'bricks': {
      // Classic Minecraft terracotta red clay bricks with light beige lime mortar!
      fillGrain(ctx, [156, 94, 78], 10, 24, 3);
      const mortar = '#c5beb4';
      const hi = '#b4725e';
      for (const y of [0, 4, 8, 12]) px(ctx, 0, y, mortar, 16, 1);
      for (let row = 0; row < 4; row++) {
        const off = (row % 2) * 4;
        px(ctx, (off + 0) % 16, row * 4, mortar, 1, 4);
        px(ctx, (off + 8) % 16, row * 4, mortar, 1, 4);
        px(ctx, (off + 1) % 16, row * 4 + 1, hi, 6, 1);
        px(ctx, (off + 9) % 16, row * 4 + 1, hi, 6, 1);
      }
      return false;
    }
    case 'stone': {
      fillGrain(ctx, [126, 126, 126], 9, 2, 12);
      px(ctx, 2, 4, '#6e6e6e', 5, 1);
      px(ctx, 9, 10, '#6a6a6a', 5, 1);
      px(ctx, 4, 13, '#949494', 4, 1);
      return false;
    }
    case 'cobblestone': {
      // Classic organic irregular Minecraft cobblestone pebbles (distinct from straight stone_bricks!)
      fillGrain(ctx, [132, 132, 132], 12, 3);
      const crevice = '#4d4d4d';
      const midDark = '#6b6b6b';
      const light = '#b4b4b4';
      const hi = '#cccccc';
      // Irregular organic stone crevices
      px(ctx, 0, 4, crevice, 5, 1); px(ctx, 5, 3, crevice, 5, 1); px(ctx, 10, 5, crevice, 6, 1);
      px(ctx, 0, 10, crevice, 6, 1); px(ctx, 6, 9, crevice, 5, 1); px(ctx, 11, 11, crevice, 5, 1);
      px(ctx, 2, 15, crevice, 8, 1); px(ctx, 11, 14, crevice, 5, 1);
      px(ctx, 4, 0, crevice, 1, 5); px(ctx, 10, 0, crevice, 1, 6);
      px(ctx, 1, 5, crevice, 1, 5); px(ctx, 6, 4, crevice, 1, 6); px(ctx, 13, 5, crevice, 1, 6);
      px(ctx, 3, 10, crevice, 1, 5); px(ctx, 9, 10, crevice, 1, 5); px(ctx, 14, 11, crevice, 1, 4);
      // Pebble bevel highlights & mid-shadows
      px(ctx, 1, 1, hi, 2, 1); px(ctx, 1, 2, light, 3, 1);
      px(ctx, 6, 1, hi, 3, 1); px(ctx, 6, 2, light, 3, 1);
      px(ctx, 12, 1, light, 3, 2);
      px(ctx, 2, 6, hi, 3, 1); px(ctx, 2, 7, light, 3, 2);
      px(ctx, 8, 5, light, 4, 2); px(ctx, 9, 6, hi, 2, 1);
      px(ctx, 0, 11, light, 2, 2); px(ctx, 5, 11, hi, 3, 1); px(ctx, 5, 12, light, 3, 2);
      px(ctx, 11, 12, light, 3, 2);
      px(ctx, 3, 3, midDark, 1, 1); px(ctx, 9, 3, midDark, 1, 1); px(ctx, 5, 8, midDark, 2, 1);
      px(ctx, 12, 9, midDark, 2, 1); px(ctx, 8, 13, midDark, 2, 1);
      return false;
    }
    case 'deepslate': {
      fillGrain(ctx, [80, 80, 84], 10, 4, 10);
      px(ctx, 1, 5, '#3b3b40', 14, 1);
      px(ctx, 2, 11, '#3b3b40', 12, 1);
      return false;
    }
    case 'oak_planks': {
      fillGrain(ctx, [162, 130, 78], 8, 5, 8);
      for (const y of [0, 4, 8, 12]) {
        px(ctx, 0, y, '#6b512e', 16, 1);
        px(ctx, 0, y + 1, 'rgba(255, 240, 200, 0.14)', 16, 1);
      }
      px(ctx, 7, 0, '#6b512e', 1, 4);
      px(ctx, 12, 4, '#6b512e', 1, 4);
      px(ctx, 4, 8, '#6b512e', 1, 4);
      px(ctx, 10, 12, '#6b512e', 1, 4);
      return false;
    }
    case 'obsidian': {
      fillGrain(ctx, [20, 18, 30], 9, 6);
      const accents = [
        [2, 2, '#3b2754'], [3, 3, '#4c326e'], [9, 1, '#312046'], [12, 4, '#4c326e'],
        [5, 8, '#3b2754'], [6, 9, '#573a7e'], [11, 11, '#3b2754'], [2, 13, '#4c326e'],
        [13, 13, '#312046'], [8, 6, '#2b1b3e'], [10, 9, '#4c326e'],
      ];
      for (const [x, y, c] of accents) px(ctx, x, y, c, 2, 1);
      return false;
    }
    case 'redstone_block': {
      fillGrain(ctx, [172, 24, 14], 16, 7);
      px(ctx, 0, 0, '#780e08', 16, 1);
      px(ctx, 0, 15, '#780e08', 16, 1);
      px(ctx, 0, 0, '#780e08', 1, 16);
      px(ctx, 15, 0, '#780e08', 1, 16);
      px(ctx, 2, 2, '#e62e1e', 5, 4);
      px(ctx, 3, 3, '#ff5947', 2, 2);
      px(ctx, 9, 8, '#e62e1e', 5, 5);
      px(ctx, 10, 9, '#ff5947', 2, 2);
      px(ctx, 2, 9, '#d62214', 4, 4);
      return false;
    }
    case 'lamp_off': {
      fillGrain(ctx, [98, 62, 34], 8, 8);
      px(ctx, 2, 2, '#7d4f2a', 12, 12);
      px(ctx, 4, 4, '#925e34', 8, 8);
      px(ctx, 0, 0, '#3a2212', 16, 1);
      px(ctx, 0, 15, '#3a2212', 16, 1);
      px(ctx, 0, 0, '#3a2212', 1, 16);
      px(ctx, 15, 0, '#3a2212', 1, 16);
      for (let i = 0; i < 8; i++) {
        px(ctx, 7 - i, i, '#4a2c17', 2, 1);
        px(ctx, 7 + i, i, '#4a2c17', 2, 1);
        px(ctx, i, 7 + i, '#4a2c17', 2, 1);
        px(ctx, 14 - i, 7 + i, '#4a2c17', 2, 1);
      }
      px(ctx, 1, 1, '#5d391e', 2, 2);
      px(ctx, 13, 1, '#5d391e', 2, 2);
      px(ctx, 1, 13, '#5d391e', 2, 2);
      px(ctx, 13, 13, '#5d391e', 2, 2);
      return false;
    }
    case 'lamp_on': {
      fillGrain(ctx, [238, 190, 102], 10, 9);
      px(ctx, 2, 2, '#f9d878', 12, 12);
      px(ctx, 4, 4, '#fff2b8', 8, 8);
      px(ctx, 6, 6, '#fffbe0', 4, 4);
      px(ctx, 0, 0, '#784820', 16, 1);
      px(ctx, 0, 15, '#784820', 16, 1);
      px(ctx, 0, 0, '#784820', 1, 16);
      px(ctx, 15, 0, '#784820', 1, 16);
      for (let i = 0; i < 8; i++) {
        px(ctx, 7 - i, i, '#9a602a', 2, 1);
        px(ctx, 7 + i, i, '#9a602a', 2, 1);
        px(ctx, i, 7 + i, '#9a602a', 2, 1);
        px(ctx, 14 - i, 7 + i, '#9a602a', 2, 1);
      }
      return false;
    }
    case 'copper_bulb':
    case 'copper_bulb_off':
    case 'copper_bulb_lit':
    case 'copper_bulb_on':
    case 'copper_bulb_powered':
    case 'copper_bulb_lit_powered':
    case 'exposed_copper_bulb':
    case 'exposed_copper_bulb_lit':
    case 'exposed_copper_bulb_powered':
    case 'exposed_copper_bulb_lit_powered':
    case 'weathered_copper_bulb':
    case 'weathered_copper_bulb_lit':
    case 'weathered_copper_bulb_powered':
    case 'weathered_copper_bulb_lit_powered':
    case 'oxidized_copper_bulb':
    case 'oxidized_copper_bulb_lit':
    case 'oxidized_copper_bulb_powered':
    case 'oxidized_copper_bulb_lit_powered': {
      const lit = kind.endsWith('_on') || kind.includes('_lit');
      const pow = kind.includes('_powered');
      const stage = kind.startsWith('exposed_') ? 1
        : kind.startsWith('weathered_') ? 2
        : kind.startsWith('oxidized_') ? 3 : 0;
      const baseRgb = [[186, 102, 70], [160, 126, 106], [108, 152, 114], [82, 162, 134]][stage];
      const frameCol = ['#6e3826', '#6b5142', '#3f6a4d', '#2b6a58'][stage];
      const barCol = ['#884733', '#7f6252', '#528062', '#3a8470'][stage];
      const seed = 10 + stage * 4 + (lit ? 1 : 0) + (pow ? 2 : 0);
      fillGrain(ctx, baseRgb, 10, seed);
      px(ctx, 0, 0, frameCol, 16, 1); px(ctx, 0, 15, frameCol, 16, 1);
      px(ctx, 0, 0, frameCol, 1, 16); px(ctx, 15, 0, frameCol, 1, 16);
      if (lit) {
        const glowOuter = ['#e89535', '#d98932', '#be7c34', '#9c6e38'][stage];
        const glowMid = ['#ffd264', '#f2c15a', '#d6aa50', '#b59448'][stage];
        const glowCore = ['#fff6cc', '#fcebb6', '#ebd698', '#d4be82'][stage];
        px(ctx, 3, 3, glowOuter, 10, 10);
        px(ctx, 4, 4, glowMid, 8, 8);
        px(ctx, 6, 6, glowCore, 4, 4);
      } else {
        px(ctx, 3, 3, '#3b241c', 10, 10);
        px(ctx, 4, 4, '#241612', 8, 8);
        px(ctx, 6, 6, '#4d3026', 4, 4);
      }
      px(ctx, 7, 3, barCol, 2, 10);
      px(ctx, 3, 7, barCol, 10, 2);
      if (pow) {
        // Authentic 1.21 Copper Bulb central redstone powered indicator dot
        px(ctx, 6, 6, '#8b1010', 4, 4);
        px(ctx, 7, 7, '#ff2620', 2, 2);
      }
      return false;
    }
    case 'repeater_top_off':
    case 'repeater_top_on': {
      const lit = kind === 'repeater_top_on';
      fillGrain(ctx, [164, 164, 164], 5, 41);
      px(ctx, 0, 0, '#787878', 16, 1); px(ctx, 0, 15, '#6e6e6e', 16, 1);
      px(ctx, 0, 0, '#808080', 1, 16); px(ctx, 15, 0, '#6e6e6e', 1, 16);
      px(ctx, 1, 1, '#c4c4c4', 14, 1); px(ctx, 1, 1, '#bcbcbc', 1, 14);
      px(ctx, 1, 6, '#5c5c5c', 14, 4);
      px(ctx, 2, 7, lit ? '#d81b14' : '#4a1212', 12, 2);
      for (const nx of [4, 7, 10]) {
        px(ctx, nx, 5, '#6e6e6e', 1, 6);
      }
      px(ctx, 9, 4, '#606060', 2, 1);
      px(ctx, 11, 5, '#606060', 2, 1);
      px(ctx, 9, 11, '#606060', 2, 1);
      px(ctx, 11, 10, '#606060', 2, 1);
      return false;
    }
    case 'comparator_top_off':
    case 'comparator_top_on': {
      const lit = kind === 'comparator_top_on';
      fillGrain(ctx, [164, 164, 164], 5, 42);
      px(ctx, 0, 0, '#787878', 16, 1); px(ctx, 0, 15, '#6e6e6e', 16, 1);
      px(ctx, 0, 0, '#808080', 1, 16); px(ctx, 15, 0, '#6e6e6e', 1, 16);
      px(ctx, 1, 1, '#c4c4c4', 14, 1); px(ctx, 1, 1, '#bcbcbc', 1, 14);
      const groove = '#5c5c5c';
      const wire = lit ? '#d81b14' : '#4a1212';
      px(ctx, 3, 3, groove, 2, 10);
      px(ctx, 5, 4, groove, 2, 8);
      px(ctx, 7, 5, groove, 2, 6);
      px(ctx, 9, 6, groove, 3, 4);
      px(ctx, 12, 7, groove, 3, 2);
      px(ctx, 4, 4, wire, 1, 8);
      px(ctx, 5, 7, wire, 9, 2);
      px(ctx, 7, 1, groove, 2, 3);
      px(ctx, 7, 12, groove, 2, 3);
      return false;
    }
    case 'diode_side': {
      fillGrain(ctx, [138, 138, 138], 7, 43);
      px(ctx, 0, 0, '#bababa', 16, 1);
      px(ctx, 0, 15, '#5e5e5e', 16, 1);
      return false;
    }
    case 'redstone_dust_dot': {
      const mask = [
        [6, 6, 4, 4], [5, 7, 6, 2], [7, 5, 2, 6],
        [6, 5, 1, 1], [9, 10, 1, 1], [5, 9, 1, 1],
      ];
      for (const [x, y, w, h] of mask) px(ctx, x, y, '#ffffff', w, h);
      px(ctx, 7, 7, '#dcdcdc', 2, 2);
      return true;
    }
    case 'redstone_dust_arm': {
      px(ctx, 8, 7, '#ffffff', 8, 2);
      px(ctx, 9, 6, '#e6e6e6', 2, 1);
      px(ctx, 12, 9, '#e6e6e6', 3, 1);
      px(ctx, 14, 6, '#d0d0d0', 2, 1);
      px(ctx, 10, 9, '#cfcfcf', 1, 1);
      return true;
    }
    case 'torch_wood': {
      fillGrain(ctx, [118, 85, 48], 10, 44);
      px(ctx, 0, 0, '#593d1e', 1, 16);
      px(ctx, 15, 0, '#593d1e', 1, 16);
      return false;
    }
    case 'torch_head_on': {
      // Authentic Minecraft pixel-art lit redstone torch head (rich crimson + bright core)
      px(ctx, 0, 0, '#a30f0a', 16, 16);
      px(ctx, 2, 2, '#d91a12', 12, 12);
      px(ctx, 4, 4, '#ff2e22', 8, 8);
      px(ctx, 6, 6, '#ff8f7d', 4, 4);
      px(ctx, 7, 7, '#ffe0d6', 2, 2);
      return false;
    }
    case 'torch_head_off': {
      px(ctx, 0, 0, '#2e0d0c', 16, 16);
      px(ctx, 2, 2, '#471512', 12, 12);
      px(ctx, 5, 5, '#5e1d18', 6, 6);
      return false;
    }
    case 'piston_side': {
      fillGrain(ctx, [120, 120, 120], 14, 13);
      px(ctx, 0, 9, '#5a5a5a', 16, 1);
      px(ctx, 0, 13, '#5a5a5a', 16, 1);
      px(ctx, 5, 6, '#5a5a5a', 1, 4);
      px(ctx, 11, 6, '#5a5a5a', 1, 4);
      px(ctx, 8, 10, '#5a5a5a', 1, 4);
      px(ctx, 0, 4, '#4c4c50', 16, 2);
      px(ctx, 2, 4, '#888890', 3, 1);
      px(ctx, 11, 4, '#888890', 3, 1);
      // Vanilla 4px wooden piston head band (y=0..4)
      px(ctx, 0, 0, '#b8945f', 16, 4);
      px(ctx, 0, 0, '#caa873', 16, 1);
      px(ctx, 0, 3, '#7d6038', 16, 1);
      return false;
    }
    case 'piston_side_x': {
      drawPistonSideHorizontal(ctx, true);
      return false;
    }
    case 'piston_side_x_flip': {
      drawPistonSideHorizontal(ctx, false);
      return false;
    }
    case 'piston_inner': {
      // Exposed piston inner cavity when piston is extended!
      fillGrain(ctx, [72, 72, 76], 10, 45);
      px(ctx, 0, 0, '#444448', 16, 2); px(ctx, 0, 14, '#444448', 16, 2);
      px(ctx, 0, 0, '#444448', 2, 16); px(ctx, 14, 0, '#444448', 2, 16);
      px(ctx, 2, 2, '#3a3a40', 12, 12);
      px(ctx, 6, 6, '#1f1f24', 4, 4);
      return false;
    }
    case 'piston_face':
    case 'piston_top': {
      fillGrain(ctx, [178, 144, 92], 10, 14, 6);
      px(ctx, 0, 0, '#7c5d32', 16, 1); px(ctx, 0, 15, '#7c5d32', 16, 1);
      px(ctx, 0, 0, '#7c5d32', 1, 16); px(ctx, 15, 0, '#7c5d32', 1, 16);
      px(ctx, 4, 4, '#9e7a48', 8, 8);
      px(ctx, 5, 5, '#bd965e', 6, 6);
      return false;
    }
    case 'sticky_piston_face':
    case 'piston_top_sticky': {
      drawTextureToCanvas('piston_face', ctx);
      px(ctx, 3, 3, '#69b34c', 10, 10);
      px(ctx, 2, 5, '#69b34c', 12, 6);
      px(ctx, 5, 2, '#69b34c', 6, 12);
      px(ctx, 4, 4, '#88d466', 7, 6);
      px(ctx, 5, 5, '#a6ea84', 3, 3);
      px(ctx, 10, 9, '#55963b', 2, 2);
      return false;
    }
    case 'piston_back':
    case 'piston_bottom': {
      fillGrain(ctx, [96, 96, 98], 12, 15);
      px(ctx, 0, 0, '#444448', 16, 2); px(ctx, 0, 14, '#444448', 16, 2);
      px(ctx, 0, 0, '#444448', 2, 16); px(ctx, 14, 0, '#444448', 2, 16);
      px(ctx, 3, 3, '#646468', 10, 10);
      return false;
    }
    case 'observer_face':
    case 'observer_front': {
      fillGrain(ctx, [96, 96, 100], 11, 16);
      px(ctx, 0, 0, '#48484c', 16, 1); px(ctx, 0, 15, '#48484c', 16, 1);
      px(ctx, 0, 0, '#48484c', 1, 16); px(ctx, 15, 0, '#48484c', 1, 16);
      px(ctx, 2, 3, '#38383c', 12, 1);
      px(ctx, 3, 4, '#1b1b1e', 3, 3);
      px(ctx, 10, 4, '#1b1b1e', 3, 3);
      px(ctx, 4, 5, '#d4d8dc', 1, 1);
      px(ctx, 11, 5, '#d4d8dc', 1, 1);
      px(ctx, 4, 10, '#1b1b1e', 8, 3);
      px(ctx, 5, 11, '#2b2b30', 6, 1);
      return false;
    }
    case 'observer_back':
    case 'observer_back_off':
    case 'observer_back_on': {
      const lit = kind === 'observer_back_on';
      fillGrain(ctx, [86, 86, 90], 10, 17);
      px(ctx, 0, 0, '#444448', 16, 1); px(ctx, 0, 15, '#444448', 16, 1);
      px(ctx, 0, 0, '#444448', 1, 16); px(ctx, 15, 0, '#444448', 1, 16);
      px(ctx, 5, 5, '#3a3a3e', 6, 6);
      px(ctx, 6, 6, lit ? '#ff2a1f' : '#6e1612', 4, 4);
      if (lit) px(ctx, 7, 7, '#ff9888', 2, 2);
      return false;
    }
    case 'observer_side': {
      fillGrain(ctx, [94, 94, 98], 11, 171);
      px(ctx, 0, 0, '#46464a', 16, 1); px(ctx, 0, 15, '#46464a', 16, 1);
      px(ctx, 0, 0, '#46464a', 1, 16); px(ctx, 15, 0, '#46464a', 1, 16);
      px(ctx, 1, 5, '#545458', 14, 1);
      px(ctx, 1, 10, '#545458', 14, 1);
      px(ctx, 2, 6, '#3c3c40', 12, 4);
      px(ctx, 3, 7, '#76767c', 10, 2);
      return false;
    }
    case 'observer_top': {
      // Exact Minecraft Java: top arrow points toward -X (the redstone OUTPUT dot!)
      fillGrain(ctx, [104, 104, 108], 9, 18);
      px(ctx, 0, 0, '#4c4c50', 16, 1); px(ctx, 0, 15, '#4c4c50', 16, 1);
      px(ctx, 0, 0, '#4c4c50', 1, 16); px(ctx, 15, 0, '#4c4c50', 1, 16);
      px(ctx, 6, 7, '#d8dde2', 7, 2);
      px(ctx, 6, 4, '#d8dde2', 2, 8);
      px(ctx, 4, 5, '#d8dde2', 2, 6);
      px(ctx, 2, 6, '#d8dde2', 2, 4);
      return false;
    }
    case 'slime':
    case 'slime_block': {
      px(ctx, 0, 0, 'rgba(116, 198, 94, 0.72)', 16, 16);
      px(ctx, 2, 2, 'rgba(134, 214, 110, 0.88)', 12, 12);
      px(ctx, 4, 4, 'rgba(162, 234, 138, 0.94)', 8, 8);
      px(ctx, 5, 5, 'rgba(196, 248, 174, 0.95)', 3, 3);
      px(ctx, 0, 0, 'rgba(84, 156, 66, 0.92)', 16, 1);
      px(ctx, 0, 15, 'rgba(84, 156, 66, 0.92)', 16, 1);
      px(ctx, 0, 0, 'rgba(84, 156, 66, 0.92)', 1, 16);
      px(ctx, 15, 0, 'rgba(84, 156, 66, 0.92)', 1, 16);
      return true;
    }
    case 'honey':
    case 'honey_block_side':
    case 'honey_block_top':
    case 'honey_block_bottom': {
      px(ctx, 0, 0, 'rgba(235, 164, 34, 0.78)', 16, 16);
      px(ctx, 2, 2, 'rgba(250, 196, 56, 0.90)', 12, 12);
      px(ctx, 4, 4, 'rgba(255, 224, 112, 0.94)', 8, 7);
      if (kind === 'honey_block_side') {
        px(ctx, 2, 1, 'rgba(255, 242, 168, 0.92)', 12, 2);
        px(ctx, 3, 3, 'rgba(255, 232, 132, 0.85)', 3, 3);
        px(ctx, 10, 3, 'rgba(255, 232, 132, 0.85)', 2, 4);
      } else if (kind === 'honey_block_top') {
        px(ctx, 3, 3, 'rgba(255, 242, 168, 0.92)', 10, 10);
        px(ctx, 5, 5, 'rgba(244, 178, 40, 0.88)', 6, 6);
      }
      px(ctx, 0, 0, 'rgba(186, 116, 18, 0.94)', 16, 1);
      px(ctx, 0, 15, 'rgba(186, 116, 18, 0.94)', 16, 1);
      px(ctx, 0, 0, 'rgba(186, 116, 18, 0.94)', 1, 16);
      px(ctx, 15, 0, 'rgba(186, 116, 18, 0.94)', 1, 16);
      return true;
    }
    case 'glass': {
      // Clean modern Minecraft 1.14+ Glass: crisp light-blue edge + delicate 1px diagonal corner glints
      px(ctx, 0, 0, 'rgba(205, 232, 248, 0.10)', 16, 16);
      px(ctx, 0, 0, 'rgba(218, 240, 252, 0.62)', 16, 1);
      px(ctx, 0, 15, 'rgba(186, 218, 238, 0.62)', 16, 1);
      px(ctx, 0, 0, 'rgba(218, 240, 252, 0.62)', 1, 16);
      px(ctx, 15, 0, 'rgba(186, 218, 238, 0.62)', 1, 16);
      px(ctx, 2, 2, 'rgba(255, 255, 255, 0.62)', 1, 1);
      px(ctx, 3, 2, 'rgba(255, 255, 255, 0.42)', 1, 1);
      px(ctx, 2, 3, 'rgba(255, 255, 255, 0.42)', 1, 1);
      px(ctx, 13, 13, 'rgba(255, 255, 255, 0.45)', 1, 1);
      px(ctx, 12, 13, 'rgba(255, 255, 255, 0.30)', 1, 1);
      return true;
    }
    case 'tinted_glass': {
      // Authentic Minecraft Tinted Glass: translucent smoky amethyst tint + subtle purple-slate border + fine 1px glint
      px(ctx, 0, 0, 'rgba(46, 36, 58, 0.48)', 16, 16);
      px(ctx, 0, 0, 'rgba(92, 76, 114, 0.88)', 16, 1);
      px(ctx, 0, 15, 'rgba(64, 52, 82, 0.88)', 16, 1);
      px(ctx, 0, 0, 'rgba(92, 76, 114, 0.88)', 1, 16);
      px(ctx, 15, 0, 'rgba(64, 52, 82, 0.88)', 1, 16);
      px(ctx, 2, 2, 'rgba(186, 164, 216, 0.46)', 1, 1);
      px(ctx, 3, 2, 'rgba(164, 142, 196, 0.28)', 1, 1);
      px(ctx, 2, 3, 'rgba(164, 142, 196, 0.28)', 1, 1);
      px(ctx, 13, 13, 'rgba(164, 142, 196, 0.30)', 1, 1);
      return true;
    }
    case 'glowstone': {
      fillGrain(ctx, [218, 174, 88], 26, 12);
      px(ctx, 2, 2, '#fff0b2', 4, 3);
      px(ctx, 9, 4, '#fff5cc', 4, 4);
      px(ctx, 4, 10, '#fff0b2', 5, 4);
      px(ctx, 0, 7, '#8c6228', 16, 1);
      px(ctx, 7, 0, '#8c6228', 1, 16);
      return false;
    }
    case 'target':
    case 'target_side':
    case 'target_top': {
      px(ctx, 0, 0, '#e6dcd0', 16, 16);
      px(ctx, 2, 2, '#c8342a', 12, 12);
      px(ctx, 4, 4, '#efe7dc', 8, 8);
      px(ctx, 6, 6, '#c8342a', 4, 4);
      px(ctx, 0, 0, '#b5a898', 16, 1); px(ctx, 0, 15, '#b5a898', 16, 1);
      px(ctx, 0, 0, '#b5a898', 1, 16); px(ctx, 15, 0, '#b5a898', 1, 16);
      return false;
    }
    case 'barrel': {
      fillGrain(ctx, [138, 104, 64], 10, 19, 4);
      for (const x of [3, 7, 11, 15]) px(ctx, x, 0, '#6e4e2d', 1, 16);
      px(ctx, 0, 0, '#593e22', 16, 1);
      px(ctx, 0, 15, '#593e22', 16, 1);
      px(ctx, 0, 2, '#3d3e44', 16, 2);
      px(ctx, 0, 12, '#3d3e44', 16, 2);
      px(ctx, 0, 2, '#62646e', 16, 1);
      px(ctx, 0, 12, '#62646e', 16, 1);
      return false;
    }
    case 'barrel_top': {
      fillGrain(ctx, [134, 100, 62], 9, 46, 4);
      for (const y of [4, 8, 12]) px(ctx, 1, y, '#6e4e2d', 14, 1);
      px(ctx, 0, 0, '#4f371e', 16, 1); px(ctx, 0, 15, '#4f371e', 16, 1);
      px(ctx, 0, 0, '#4f371e', 1, 16); px(ctx, 15, 0, '#4f371e', 1, 16);
      px(ctx, 1, 1, '#6c4d2d', 14, 1); px(ctx, 1, 14, '#6c4d2d', 14, 1);
      // Recessed lid handle
      px(ctx, 5, 6, '#3b2816', 6, 4);
      px(ctx, 6, 7, '#26190d', 4, 2);
      return false;
    }
    case 'barrel_top_open': {
      fillGrain(ctx, [134, 100, 62], 9, 46, 4);
      px(ctx, 0, 0, '#4f371e', 16, 1); px(ctx, 0, 15, '#4f371e', 16, 1);
      px(ctx, 0, 0, '#4f371e', 1, 16); px(ctx, 15, 0, '#4f371e', 1, 16);
      // Deep open hollow interior cavity
      px(ctx, 2, 2, '#3d2815', 12, 12);
      px(ctx, 3, 3, '#26180c', 10, 10);
      px(ctx, 4, 4, '#1b1108', 8, 8);
      px(ctx, 2, 13, '#583b1e', 12, 1);
      return false;
    }
    case 'barrel_bottom': {
      fillGrain(ctx, [126, 94, 58], 9, 53, 4);
      for (const y of [4, 8, 12]) px(ctx, 1, y, '#6e4e2d', 14, 1);
      px(ctx, 0, 0, '#4f371e', 16, 1); px(ctx, 0, 15, '#4f371e', 16, 1);
      px(ctx, 0, 0, '#4f371e', 1, 16); px(ctx, 15, 0, '#4f371e', 1, 16);
      return false;
    }
    case 'chiseled_bookshelf_top': {
      fillGrain(ctx, [172, 138, 86], 7, 54, 4);
      px(ctx, 0, 0, '#6e522c', 16, 1); px(ctx, 0, 15, '#6e522c', 16, 1);
      px(ctx, 0, 0, '#6e522c', 1, 16); px(ctx, 15, 0, '#6e522c', 1, 16);
      px(ctx, 5, 1, '#8c693a', 1, 14); px(ctx, 10, 1, '#8c693a', 1, 14);
      px(ctx, 1, 5, '#8c693a', 14, 1); px(ctx, 1, 10, '#8c693a', 14, 1);
      return false;
    }
    case 'chiseled_bookshelf_side': {
      fillGrain(ctx, [166, 132, 82], 7, 55, 6);
      px(ctx, 0, 0, '#6e522c', 16, 1); px(ctx, 0, 15, '#6e522c', 16, 1);
      px(ctx, 0, 0, '#6e522c', 1, 16); px(ctx, 15, 0, '#6e522c', 1, 16);
      px(ctx, 1, 7, '#6e522c', 14, 2);
      px(ctx, 5, 1, '#8a6638', 1, 14); px(ctx, 10, 1, '#8a6638', 1, 14);
      return false;
    }
    case 'chiseled_bookshelf_empty': {
      fillGrain(ctx, [166, 132, 82], 6, 56);
      px(ctx, 0, 0, '#6e522c', 16, 1); px(ctx, 0, 15, '#6e522c', 16, 1);
      px(ctx, 0, 0, '#6e522c', 1, 16); px(ctx, 15, 0, '#6e522c', 1, 16);
      px(ctx, 1, 1, '#261b0e', 14, 6);
      px(ctx, 1, 7, '#a8844c', 14, 2);
      px(ctx, 1, 9, '#261b0e', 14, 6);
      px(ctx, 5, 1, '#3b2b18', 1, 6); px(ctx, 10, 1, '#3b2b18', 1, 6);
      px(ctx, 5, 9, '#3b2b18', 1, 6); px(ctx, 10, 9, '#3b2b18', 1, 6);
      return false;
    }
    case 'chiseled_bookshelf_occupied': {
      drawTextureToCanvas('chiseled_bookshelf_empty', ctx);
      const books = [
        [1, 2, 4, 5, '#1e8a96', '#d8a62a'],
        [6, 1, 4, 6, '#3f8a34', '#d8a62a'],
        [11, 1, 4, 6, '#7b2ca8', '#a852d6'],
        [1, 9, 4, 6, '#c4346a', '#e6c24a'],
        [6, 10, 4, 5, '#9e5642', '#d8a62a'],
        [11, 9, 4, 6, '#28529e', '#d8a62a'],
      ];
      for (const [bx, by, bw, bh, c1, c2] of books) {
        px(ctx, bx, by, c1, bw, bh);
        px(ctx, bx, by + 2, c2, bw, 1);
      }
      return false;
    }
    case 'ender_chest':
    case 'ender_chest_front': {
      fillGrain(ctx, [28, 44, 48], 8, 57);
      px(ctx, 0, 0, '#10181c', 16, 1); px(ctx, 0, 15, '#10181c', 16, 1);
      px(ctx, 0, 0, '#10181c', 1, 16); px(ctx, 15, 0, '#10181c', 1, 16);
      px(ctx, 0, 5, '#0b1214', 16, 1);
      px(ctx, 7, 4, '#24a890', 2, 4);
      px(ctx, 7, 6, '#146858', 2, 2);
      return false;
    }
    case 'ender_chest_side':
    case 'ender_chest_top':
    case 'ender_chest_bottom': {
      fillGrain(ctx, [28, 44, 48], 8, 58);
      px(ctx, 0, 0, '#10181c', 16, 1); px(ctx, 0, 15, '#10181c', 16, 1);
      px(ctx, 0, 0, '#10181c', 1, 16); px(ctx, 15, 0, '#10181c', 1, 16);
      if (kind === 'ender_chest_side') px(ctx, 0, 5, '#0b1214', 16, 1);
      return false;
    }
    case 'chest_latch': {
      px(ctx, 0, 0, '#c8ccd2', 16, 16);
      px(ctx, 0, 8, '#7c8088', 16, 8);
      return false;
    }
    case 'ender_chest_latch': {
      px(ctx, 0, 0, '#30c4a8', 16, 16);
      px(ctx, 0, 8, '#1a7a68', 16, 8);
      return false;
    }
    case 'chest':
    case 'chest_front':
    case 'trapped_chest_front': {
      // Front face with latch
      fillGrain(ctx, [166, 114, 42], 9, 20, 4);
      px(ctx, 0, 0, '#5e3c14', 16, 1); px(ctx, 0, 15, '#5e3c14', 16, 1);
      px(ctx, 0, 0, '#5e3c14', 1, 16); px(ctx, 15, 0, '#5e3c14', 1, 16);
      px(ctx, 0, 5, '#2b1b0a', 16, 1);
      px(ctx, 7, 4, '#d4d8de', 2, 4);
      px(ctx, 7, 6, '#7a7e86', 2, 2);
      return false;
    }
    case 'chest_side':
    case 'trapped_chest_side': {
      fillGrain(ctx, [166, 114, 42], 9, 47, 4);
      px(ctx, 0, 0, '#5e3c14', 16, 1); px(ctx, 0, 15, '#5e3c14', 16, 1);
      px(ctx, 0, 0, '#5e3c14', 1, 16); px(ctx, 15, 0, '#5e3c14', 1, 16);
      px(ctx, 0, 5, '#2b1b0a', 16, 1);
      return false;
    }
    case 'chest_top':
    case 'chest_bottom':
    case 'trapped_chest_top':
    case 'trapped_chest_bottom': {
      fillGrain(ctx, [172, 120, 46], 8, 48, 4);
      px(ctx, 0, 0, '#5e3c14', 16, 1); px(ctx, 0, 15, '#5e3c14', 16, 1);
      px(ctx, 0, 0, '#5e3c14', 1, 16); px(ctx, 15, 0, '#5e3c14', 1, 16);
      px(ctx, 2, 2, '#9e6b22', 12, 1); px(ctx, 2, 13, '#9e6b22', 12, 1);
      return false;
    }
    case 'shulker_box':
    case 'shulker_side': {
      fillGrain(ctx, [146, 100, 164], 7, 21);
      px(ctx, 0, 0, '#68407a', 16, 1); px(ctx, 0, 15, '#68407a', 16, 1);
      px(ctx, 0, 0, '#68407a', 1, 16); px(ctx, 15, 0, '#68407a', 1, 16);
      px(ctx, 0, 7, '#583368', 16, 2);
      px(ctx, 3, 2, '#b882ce', 10, 3);
      px(ctx, 5, 11, '#7a4f8e', 6, 2);
      return false;
    }
    case 'shulker_top':
    case 'shulker_bottom': {
      fillGrain(ctx, [152, 106, 170], 6, 49);
      px(ctx, 0, 0, '#68407a', 16, 1); px(ctx, 0, 15, '#68407a', 16, 1);
      px(ctx, 0, 0, '#68407a', 1, 16); px(ctx, 15, 0, '#68407a', 1, 16);
      px(ctx, 3, 3, '#c490da', 10, 10);
      px(ctx, 5, 5, '#9662ad', 6, 6);
      return false;
    }
    case 'hopper':
    case 'hopper_top': {
      fillGrain(ctx, [72, 74, 78], 8, 22);
      px(ctx, 0, 0, '#36383d', 16, 1); px(ctx, 0, 15, '#36383d', 16, 1);
      px(ctx, 0, 0, '#36383d', 1, 16); px(ctx, 15, 0, '#36383d', 1, 16);
      px(ctx, 1, 1, '#5e6068', 14, 1);
      if (kind === 'hopper_top') {
        px(ctx, 2, 2, '#34363b', 12, 12);
      }
      return false;
    }
    case 'hopper_inside': {
      fillGrain(ctx, [44, 46, 50], 6, 172);
      px(ctx, 0, 0, '#2a2c30', 16, 1); px(ctx, 0, 15, '#2a2c30', 16, 1);
      px(ctx, 0, 0, '#2a2c30', 1, 16); px(ctx, 15, 0, '#2a2c30', 1, 16);
      px(ctx, 5, 5, '#222428', 6, 6);
      return false;
    }
    case 'dropper':
    case 'dispenser': {
      fillGrain(ctx, [120, 122, 126], 11, 23);
      px(ctx, 0, 0, '#5a5c60', 16, 1); px(ctx, 0, 15, '#5a5c60', 16, 1);
      px(ctx, 0, 0, '#5a5c60', 1, 16); px(ctx, 15, 0, '#5a5c60', 1, 16);
      if (kind === 'dropper') {
        px(ctx, 5, 6, '#1c1d21', 6, 4);
        px(ctx, 6, 10, '#1c1d21', 4, 2);
      } else {
        px(ctx, 5, 4, '#1c1d21', 6, 5);
        px(ctx, 6, 5, '#0d0e11', 4, 3);
        px(ctx, 6, 11, '#1c1d21', 4, 2);
      }
      return false;
    }
    case 'dropper_vertical':
    case 'dispenser_vertical': {
      drawTextureToCanvas('furnace_top', ctx);
      if (kind === 'dropper_vertical') {
        px(ctx, 5, 5, '#1c1d21', 6, 4);
        px(ctx, 6, 9, '#1c1d21', 4, 2);
      } else {
        px(ctx, 5, 5, '#1c1d21', 6, 6);
        px(ctx, 6, 6, '#0d0e11', 4, 4);
      }
      return false;
    }
    case 'furnace_top': {
      fillGrain(ctx, [112, 114, 118], 9, 50);
      px(ctx, 0, 0, '#5a5c60', 16, 1); px(ctx, 0, 15, '#5a5c60', 16, 1);
      px(ctx, 0, 0, '#5a5c60', 1, 16); px(ctx, 15, 0, '#5a5c60', 1, 16);
      px(ctx, 2, 2, '#92949a', 12, 1); px(ctx, 2, 2, '#92949a', 1, 12);
      return false;
    }
    case 'furnace_side': {
      fillGrain(ctx, [118, 120, 124], 10, 173, 4);
      px(ctx, 0, 0, '#54565a', 16, 1); px(ctx, 0, 15, '#54565a', 16, 1);
      px(ctx, 0, 0, '#54565a', 1, 16); px(ctx, 15, 0, '#54565a', 1, 16);
      px(ctx, 1, 7, '#64666c', 14, 1);
      px(ctx, 8, 1, '#64666c', 1, 7);
      px(ctx, 4, 8, '#64666c', 1, 7);
      px(ctx, 12, 8, '#64666c', 1, 7);
      return false;
    }
    case 'furnace':
    case 'furnace_front':
    case 'furnace_front_on':
    case 'furnace_on': {
      const lit = kind.endsWith('_on');
      fillGrain(ctx, [118, 120, 124], 11, 51);
      px(ctx, 0, 0, '#54565a', 16, 1); px(ctx, 0, 15, '#54565a', 16, 1);
      px(ctx, 0, 0, '#54565a', 1, 16); px(ctx, 15, 0, '#54565a', 1, 16);
      px(ctx, 3, 2, '#1f2024', 10, 5);
      px(ctx, 3, 10, '#1f2024', 10, 4);
      if (lit) {
        px(ctx, 4, 11, '#ea580c', 8, 3);
        px(ctx, 5, 11, '#facc15', 6, 2);
        px(ctx, 6, 12, '#fef08a', 4, 1);
      }
      return false;
    }
    case 'blast_furnace_top': {
      fillGrain(ctx, [86, 88, 94], 7, 177);
      px(ctx, 0, 0, '#3e4046', 16, 1); px(ctx, 0, 15, '#3e4046', 16, 1);
      px(ctx, 0, 0, '#3e4046', 1, 16); px(ctx, 15, 0, '#3e4046', 1, 16);
      px(ctx, 1, 7, '#4e5058', 14, 2); px(ctx, 7, 1, '#4e5058', 2, 14);
      px(ctx, 2, 2, '#a2a6b0', 2, 2); px(ctx, 12, 2, '#a2a6b0', 2, 2);
      px(ctx, 2, 12, '#a2a6b0', 2, 2); px(ctx, 12, 12, '#a2a6b0', 2, 2);
      return false;
    }
    case 'blast_furnace_side': {
      fillGrain(ctx, [84, 86, 92], 8, 178, 4);
      px(ctx, 0, 0, '#3a3c42', 16, 1); px(ctx, 0, 15, '#3a3c42', 16, 1);
      px(ctx, 0, 0, '#3a3c42', 1, 16); px(ctx, 15, 0, '#3a3c42', 1, 16);
      // Smooth stone armor band across middle + darker base masonry
      px(ctx, 1, 7, '#a6aab4', 14, 2);
      px(ctx, 1, 9, '#52545c', 14, 6);
      px(ctx, 5, 9, '#3e4046', 1, 6); px(ctx, 11, 9, '#3e4046', 1, 6);
      return false;
    }
    case 'blast_furnace':
    case 'blast_furnace_front':
    case 'blast_furnace_front_on': {
      const lit = kind.endsWith('_on');
      fillGrain(ctx, [84, 86, 92], 8, 179);
      px(ctx, 0, 0, '#3a3c42', 16, 1); px(ctx, 0, 15, '#3a3c42', 16, 1);
      px(ctx, 0, 0, '#3a3c42', 1, 16); px(ctx, 15, 0, '#3a3c42', 1, 16);
      // Upper armored visor + lower grated blast hearth
      px(ctx, 2, 2, '#42444c', 12, 4);
      px(ctx, 3, 3, '#1a1b20', 10, 2);
      px(ctx, 2, 8, '#191a1e', 12, 6);
      if (lit) {
        px(ctx, 3, 9, '#ea580c', 10, 5);
        px(ctx, 4, 10, '#facc15', 8, 3);
        px(ctx, 5, 11, '#fef08a', 6, 2);
      }
      // Heavy iron grate bars
      px(ctx, 5, 8, '#666a74', 1, 6);
      px(ctx, 8, 8, '#666a74', 1, 6);
      px(ctx, 11, 8, '#666a74', 1, 6);
      return false;
    }
    case 'smoker_top': {
      fillGrain(ctx, [98, 96, 94], 9, 180);
      px(ctx, 0, 0, '#4a4a4e', 16, 1); px(ctx, 0, 15, '#4a4a4e', 16, 1);
      px(ctx, 0, 0, '#4a4a4e', 1, 16); px(ctx, 15, 0, '#4a4a4e', 1, 16);
      px(ctx, 2, 2, '#4c3522', 12, 12);
      px(ctx, 4, 4, '#242528', 8, 8);
      px(ctx, 5, 5, '#141518', 6, 6);
      return false;
    }
    case 'smoker_bottom': {
      fillGrain(ctx, [96, 94, 92], 9, 181);
      px(ctx, 0, 0, '#4a4a4e', 16, 1); px(ctx, 0, 15, '#4a4a4e', 16, 1);
      px(ctx, 0, 0, '#4a4a4e', 1, 16); px(ctx, 15, 0, '#4a4a4e', 1, 16);
      px(ctx, 2, 2, '#62462b', 12, 12);
      px(ctx, 3, 3, '#4e3720', 10, 10);
      return false;
    }
    case 'smoker_side': {
      // Dark oak vertical bark panel framed by stone top/bottom & corners
      fillGrain(ctx, [78, 56, 36], 8, 183);
      px(ctx, 0, 0, '#6a6c72', 16, 3); px(ctx, 0, 13, '#6a6c72', 16, 3);
      px(ctx, 0, 0, '#4a4c52', 16, 1); px(ctx, 0, 15, '#4a4c52', 16, 1);
      px(ctx, 0, 3, '#42444a', 2, 10); px(ctx, 14, 3, '#42444a', 2, 10);
      px(ctx, 5, 3, '#3c2918', 1, 10); px(ctx, 10, 3, '#3c2918', 1, 10);
      return false;
    }
    case 'smoker':
    case 'smoker_front':
    case 'smoker_front_on': {
      const lit = kind.endsWith('_on');
      fillGrain(ctx, [86, 62, 40], 8, 184);
      px(ctx, 0, 0, '#6e7076', 16, 3); px(ctx, 0, 13, '#6e7076', 16, 3);
      px(ctx, 0, 0, '#4a4c52', 16, 1); px(ctx, 0, 15, '#4a4c52', 16, 1);
      px(ctx, 0, 3, '#4e5056', 2, 10); px(ctx, 14, 3, '#4e5056', 2, 10);
      px(ctx, 4, 4, '#56585e', 8, 9);
      px(ctx, 5, 5, '#1a1b1f', 6, 8);
      if (lit) {
        px(ctx, 5, 9, '#ea580c', 6, 4);
        px(ctx, 6, 10, '#facc15', 4, 3);
        px(ctx, 7, 11, '#fef08a', 2, 2);
      }
      return false;
    }
    case 'crafter':
    case 'crafter_north':
    case 'crafter_north_crafting': {
      const cr = kind === 'crafter_north_crafting';
      fillGrain(ctx, [132, 134, 138], 8, 24);
      px(ctx, 0, 0, '#505258', 16, 1); px(ctx, 0, 15, '#505258', 16, 1);
      px(ctx, 0, 0, '#505258', 1, 16); px(ctx, 15, 0, '#505258', 1, 16);
      px(ctx, 3, 4, cr ? '#ef4444' : '#a63428', 10, 8);
      px(ctx, 5, 6, cr ? '#fef08a' : '#23252b', 6, 4);
      return false;
    }
    case 'crafter_south':
    case 'crafter_south_triggered': {
      const tr = kind === 'crafter_south_triggered';
      fillGrain(ctx, [122, 124, 128], 8, 174);
      px(ctx, 0, 0, '#4c4e54', 16, 1); px(ctx, 0, 15, '#4c4e54', 16, 1);
      px(ctx, 0, 0, '#4c4e54', 1, 16); px(ctx, 15, 0, '#4c4e54', 1, 16);
      px(ctx, 3, 3, '#5c5e66', 10, 10);
      px(ctx, 6, 6, tr ? '#ff3b30' : '#8f241c', 4, 4);
      if (tr) px(ctx, 7, 7, '#fca5a5', 2, 2);
      return false;
    }
    case 'crafter_east':
    case 'crafter_west':
    case 'crafter_east_crafting':
    case 'crafter_west_crafting':
    case 'crafter_east_triggered':
    case 'crafter_west_triggered': {
      const cr = kind.endsWith('_crafting');
      const tr = kind.endsWith('_triggered');
      fillGrain(ctx, [126, 128, 134], 8, 175);
      px(ctx, 0, 0, '#4e5058', 16, 1); px(ctx, 0, 15, '#4e5058', 16, 1);
      px(ctx, 0, 0, '#4e5058', 1, 16); px(ctx, 15, 0, '#4e5058', 1, 16);
      px(ctx, 2, 2, '#5a5c64', 12, 1); px(ctx, 2, 13, '#5a5c64', 12, 1);
      px(ctx, 3, 7, cr ? '#f97316' : (tr ? '#ef4444' : '#a63428'), 10, 2);
      px(ctx, 7, 3, tr ? '#ef4444' : '#464850', 2, 10);
      return false;
    }
    case 'crafter_bottom': {
      fillGrain(ctx, [104, 106, 112], 9, 176);
      px(ctx, 0, 0, '#484a50', 16, 2); px(ctx, 0, 14, '#484a50', 16, 2);
      px(ctx, 0, 0, '#484a50', 2, 16); px(ctx, 14, 0, '#484a50', 2, 16);
      return false;
    }
    case 'crafter_top':
    case 'crafter_top_crafting':
    case 'crafter_top_triggered': {
      const cr = kind === 'crafter_top_crafting';
      const trig = kind === 'crafter_top_triggered' || cr;
      fillGrain(ctx, [138, 140, 144], 6, 52);
      px(ctx, 0, 0, '#4f5158', 16, 1); px(ctx, 0, 15, '#4f5158', 16, 1);
      px(ctx, 0, 0, '#4f5158', 1, 16); px(ctx, 15, 0, '#4f5158', 1, 16);
      px(ctx, 2, 2, cr ? '#9a6838' : '#7d5734', 12, 12);
      for (const p of [5, 9]) {
        px(ctx, p, 2, trig ? '#ef4444' : '#3d2a18', 1, 12);
        px(ctx, 2, p, trig ? '#ef4444' : '#3d2a18', 12, 1);
      }
      if (trig) {
        const corner = cr ? '#facc15' : '#ff453a';
        px(ctx, 1, 1, corner, 2, 2); px(ctx, 13, 1, corner, 2, 2);
        px(ctx, 1, 13, corner, 2, 2); px(ctx, 13, 13, corner, 2, 2);
      }
      return false;
    }
    case 'lectern': {
      fillGrain(ctx, [160, 122, 72], 8, 25);
      px(ctx, 2, 1, '#8c2a1e', 12, 7);
      px(ctx, 3, 2, '#efe7d6', 10, 5);
      px(ctx, 7, 2, '#c8beaa', 2, 5);
      return false;
    }
    case 'lectern_base': {
      fillGrain(ctx, [158, 122, 72], 8, 177, 6);
      px(ctx, 0, 0, '#6a4c28', 16, 1); px(ctx, 0, 15, '#6a4c28', 16, 1);
      px(ctx, 0, 0, '#6a4c28', 1, 16); px(ctx, 15, 0, '#6a4c28', 1, 16);
      px(ctx, 2, 2, '#825e32', 12, 1); px(ctx, 2, 13, '#825e32', 12, 1);
      return false;
    }
    case 'lectern_front': {
      // Exact Mojang UV split: [0..8, 0..13] recessed front book alcove, [8..16, 3..16] carved oak back
      fillGrain(ctx, [156, 120, 70], 7, 178);
      px(ctx, 0, 0, '#6e4e28', 8, 13);
      px(ctx, 1, 1, '#2b1d0f', 6, 11);
      // Stacked colorful books in front alcove
      px(ctx, 1, 2, '#9e2b24', 2, 4); px(ctx, 3, 3, '#2d5ca8', 2, 3); px(ctx, 5, 2, '#3d8236', 2, 4);
      px(ctx, 1, 6, '#876234', 6, 1);
      px(ctx, 1, 7, '#c28a24', 2, 4); px(ctx, 3, 8, '#7c349e', 2, 3); px(ctx, 5, 7, '#a83c5c', 2, 4);
      // Carved oak back panel [8..16, 3..16]
      px(ctx, 8, 3, '#6e4e28', 8, 1); px(ctx, 8, 15, '#6e4e28', 8, 1);
      px(ctx, 8, 3, '#6e4e28', 1, 13); px(ctx, 15, 3, '#6e4e28', 1, 13);
      px(ctx, 10, 5, '#8a6436', 4, 8);
      return false;
    }
    case 'lectern_sides': {
      fillGrain(ctx, [160, 124, 74], 7, 179, 5);
      px(ctx, 0, 0, '#6e4e28', 16, 1); px(ctx, 0, 7, '#6e4e28', 16, 1);
      px(ctx, 0, 8, '#7a582e', 16, 1); px(ctx, 0, 15, '#6e4e28', 16, 1);
      px(ctx, 2, 2, '#c89e62', 12, 1);
      px(ctx, 3, 10, '#825e32', 10, 4);
      return false;
    }
    case 'lectern_top': {
      fillGrain(ctx, [168, 132, 80], 7, 180, 6);
      px(ctx, 0, 0, '#6e4e28', 16, 2); px(ctx, 0, 14, '#6e4e28', 16, 2);
      px(ctx, 0, 0, '#6e4e28', 1, 16); px(ctx, 15, 0, '#6e4e28', 1, 16);
      px(ctx, 2, 2, '#c8a064', 12, 1);
      px(ctx, 2, 12, '#825e32', 12, 2);
      return false;
    }
    case 'tnt':
    case 'tnt_side': {
      fillGrain(ctx, [202, 50, 38], 10, 26);
      px(ctx, 0, 5, '#ececec', 16, 6);
      px(ctx, 2, 6, '#1a1a1a', 3, 1); px(ctx, 3, 6, '#1a1a1a', 1, 4);
      px(ctx, 6, 6, '#1a1a1a', 1, 4); px(ctx, 7, 7, '#1a1a1a', 1, 1);
      px(ctx, 8, 8, '#1a1a1a', 1, 1); px(ctx, 9, 6, '#1a1a1a', 1, 4);
      px(ctx, 11, 6, '#1a1a1a', 3, 1); px(ctx, 12, 6, '#1a1a1a', 1, 4);
      return false;
    }
    case 'tnt_top':
    case 'tnt_bottom': {
      const isTop = kind === 'tnt_top';
      fillGrain(ctx, [186, 44, 34], 10, isTop ? 181 : 182);
      px(ctx, 0, 0, '#8a2018', 16, 1); px(ctx, 0, 15, '#8a2018', 16, 1);
      px(ctx, 0, 0, '#8a2018', 1, 16); px(ctx, 15, 0, '#8a2018', 1, 16);
      for (const y of [2, 6, 10]) {
        for (const x of [2, 6, 10]) {
          px(ctx, x, y, '#d9382c', 3, 3);
          px(ctx, x + 1, y + 1, isTop ? '#26262a' : '#8a2018', 1, 1);
        }
      }
      if (isTop) px(ctx, 7, 7, '#18181b', 2, 2);
      return false;
    }
    case 'underwater_tnt':
    case 'tnt_underwater_side': {
      fillGrain(ctx, [44, 134, 214], 10, 291);
      px(ctx, 0, 5, '#e6f4ff', 16, 6);
      px(ctx, 2, 6, '#0f2942', 3, 1); px(ctx, 3, 6, '#0f2942', 1, 4);
      px(ctx, 6, 6, '#0f2942', 1, 4); px(ctx, 7, 7, '#0f2942', 1, 1);
      px(ctx, 8, 8, '#0f2942', 1, 1); px(ctx, 9, 6, '#0f2942', 1, 4);
      px(ctx, 11, 6, '#0f2942', 3, 1); px(ctx, 12, 6, '#0f2942', 1, 4);
      return false;
    }
    case 'tnt_underwater_top':
    case 'tnt_underwater_bottom': {
      const isTop = kind === 'tnt_underwater_top';
      fillGrain(ctx, [36, 118, 198], 10, isTop ? 292 : 293);
      px(ctx, 0, 0, '#18508c', 16, 1); px(ctx, 0, 15, '#18508c', 16, 1);
      px(ctx, 0, 0, '#18508c', 1, 16); px(ctx, 15, 0, '#18508c', 1, 16);
      for (const y of [2, 6, 10]) {
        for (const x of [2, 6, 10]) {
          px(ctx, x, y, '#38a6f0', 3, 3);
          px(ctx, x + 1, y + 1, isTop ? '#0f172a' : '#18508c', 1, 1);
        }
      }
      if (isTop) px(ctx, 7, 7, '#0f172a', 2, 2);
      return false;
    }
    case 'pale_moss_carpet_side_small':
    case 'pale_moss_carpet_side_tall': {
      const isTall = kind === 'pale_moss_carpet_side_tall';
      ctx.clearRect(0, 0, 16, 16);
      const y0 = isTall ? 2 : 9;
      for (let x = 0; x < 16; x++) {
        const h = isTall ? (10 + ((x * 7) % 5)) : (4 + ((x * 5) % 4));
        const topY = Math.max(y0, 16 - h);
        px(ctx, x, topY, (x & 1) ? '#84948a' : '#6b7a71', 1, 16 - topY);
        if ((x % 3) === 0) px(ctx, x, topY, '#a3b3a8', 1, 2);
      }
      return true;
    }
    case 'particle_bubble': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 4, 2, '#93c5fd', 8, 12); px(ctx, 2, 4, '#93c5fd', 12, 8);
      px(ctx, 4, 4, '#38bdf8', 8, 8);
      px(ctx, 5, 4, '#e0f2fe', 3, 3);
      return true;
    }
    case 'particle_flame': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 5, 3, '#f97316', 6, 10); px(ctx, 4, 6, '#ea580c', 8, 6);
      px(ctx, 6, 5, '#facc15', 4, 6); px(ctx, 7, 7, '#fef08a', 2, 3);
      return true;
    }
    case 'proj_trident_shaft': {
      fillGrain(ctx, [78, 168, 152], 8, 301);
      px(ctx, 0, 0, '#2e7d74', 2, 16); px(ctx, 14, 0, '#2e7d74', 2, 16);
      return false;
    }
    case 'proj_trident_head': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 2, 2, '#5ec2b3', 3, 10); px(ctx, 7, 0, '#7de0d0', 2, 14); px(ctx, 11, 2, '#5ec2b3', 3, 10);
      px(ctx, 2, 10, '#3a8c82', 12, 4);
      return true;
    }
    case 'proj_arrow_shaft':
    case 'proj_spectral_arrow_shaft': {
      const isSpec = kind === 'proj_spectral_arrow_shaft';
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 0, 6, isSpec ? '#facc15' : '#8b6336', 14, 4);
      px(ctx, 12, 4, isSpec ? '#fef08a' : '#cbd5e1', 4, 8);
      px(ctx, 0, 4, isSpec ? '#fde047' : '#e2e8f0', 4, 8);
      return true;
    }
    case 'proj_arrow_fletch':
    case 'proj_spectral_arrow_fletch': {
      const isSpec = kind === 'proj_spectral_arrow_fletch';
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 4, 2, isSpec ? '#fef08a' : '#e2e8f0', 8, 12);
      px(ctx, 2, 4, isSpec ? '#facc15' : '#cbd5e1', 12, 8);
      return true;
    }
    case 'entity_experience_orb': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 4, 2, '#65a30d', 8, 12); px(ctx, 2, 4, '#65a30d', 12, 8);
      px(ctx, 4, 4, '#a3e635', 8, 8); px(ctx, 6, 5, '#fef08a', 4, 4);
      return true;
    }
    case 'entity_evoker_fangs_base':
    case 'entity_evoker_fangs_top': {
      fillGrain(ctx, [68, 72, 78], 10, 305);
      px(ctx, 0, 0, '#9a8458', 16, 2); px(ctx, 0, 14, '#3a3e44', 16, 2);
      px(ctx, 2, 2, '#c8b07a', 12, 1);
      return false;
    }
    case 'entity_evoker_fangs_jaw': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 2, 2, '#8b9099', 12, 12);
      px(ctx, 3, 1, '#e5e7eb', 3, 5); px(ctx, 10, 1, '#e5e7eb', 3, 5);
      px(ctx, 6, 3, '#f3f4f6', 4, 4);
      return true;
    }
    case 'mob_goat_face': {
      fillGrain(ctx, [228, 224, 214], 8, 311);
      px(ctx, 2, 4, '#eab308', 3, 2); px(ctx, 3, 4, '#18181b', 1, 2);
      px(ctx, 11, 4, '#eab308', 3, 2); px(ctx, 12, 4, '#18181b', 1, 2);
      px(ctx, 5, 10, '#c8b8a6', 6, 4); px(ctx, 6, 11, '#57534e', 1, 2); px(ctx, 9, 11, '#57534e', 1, 2);
      return false;
    }
    case 'mob_goat_head_side':
    case 'mob_goat_head_top':
    case 'mob_goat_body_side':
    case 'mob_goat_body_top':
    case 'mob_goat_leg': {
      fillGrain(ctx, kind === 'mob_goat_leg' ? [184, 178, 168] : [232, 228, 220], 9, 312 + hashStr(kind));
      if (kind === 'mob_goat_leg') px(ctx, 0, 12, '#3f3f46', 16, 4);
      return false;
    }
    case 'mob_goat_horn': {
      fillGrain(ctx, [72, 64, 58], 8, 318);
      px(ctx, 0, 3, '#4a423c', 16, 2); px(ctx, 0, 9, '#4a423c', 16, 2);
      return false;
    }
    case 'mob_ocelot_face': {
      fillGrain(ctx, [238, 198, 92], 10, 321);
      px(ctx, 2, 5, '#4ade80', 3, 3); px(ctx, 3, 5, '#18181b', 1, 3);
      px(ctx, 11, 5, '#4ade80', 3, 3); px(ctx, 12, 5, '#18181b', 1, 3);
      px(ctx, 6, 9, '#f4a6b4', 4, 2); px(ctx, 5, 11, '#fef3c7', 6, 3);
      return false;
    }
    case 'mob_ocelot_fur': {
      fillGrain(ctx, [236, 192, 84], 10, 322);
      px(ctx, 2, 2, '#5c3c18', 3, 3); px(ctx, 10, 4, '#5c3c18', 3, 2);
      px(ctx, 5, 9, '#5c3c18', 3, 3); px(ctx, 11, 11, '#5c3c18', 3, 3);
      return false;
    }
    case 'mob_pufferfish_big_front':
    case 'mob_pufferfish_med_front':
    case 'mob_pufferfish_small_front': {
      fillGrain(ctx, [234, 194, 72], 12, 325);
      px(ctx, 0, 10, '#f3ebd0', 16, 6);
      px(ctx, 2, 4, '#0f172a', 3, 3); px(ctx, 2, 4, '#f8fafc', 1, 1);
      px(ctx, 11, 4, '#0f172a', 3, 3); px(ctx, 11, 4, '#f8fafc', 1, 1);
      px(ctx, 6, 8, '#b45309', 4, 2);
      return false;
    }
    case 'mob_pufferfish_big_side':
    case 'mob_pufferfish_big_top':
    case 'mob_pufferfish_med_top':
    case 'mob_pufferfish_small_body': {
      fillGrain(ctx, [224, 182, 66], 12, 326 + hashStr(kind));
      px(ctx, 2, 2, '#b47824', 3, 3); px(ctx, 10, 5, '#b47824', 3, 2);
      if (kind.includes('_side') || kind.includes('_body')) px(ctx, 0, 11, '#f3ebd0', 16, 5);
      return false;
    }
    case 'blue_ice': {
      fillGrain(ctx, [118, 170, 242], 12, 28);
      px(ctx, 2, 2, '#9ecaff', 5, 2);
      px(ctx, 9, 10, '#9ecaff', 4, 2);
      return false;
    }
    case 'water':
    case 'water_still': {
      // Translucent caustic water ripples
      px(ctx, 0, 0, 'rgba(38, 112, 224, 0.56)', 16, 16);
      px(ctx, 1, 2, 'rgba(96, 176, 255, 0.52)', 5, 2);
      px(ctx, 8, 5, 'rgba(130, 202, 255, 0.55)', 6, 2);
      px(ctx, 2, 9, 'rgba(110, 188, 255, 0.50)', 6, 2);
      px(ctx, 9, 13, 'rgba(145, 214, 255, 0.56)', 5, 2);
      px(ctx, 3, 2, 'rgba(204, 238, 255, 0.48)', 2, 1);
      px(ctx, 10, 6, 'rgba(204, 238, 255, 0.48)', 2, 1);
      px(ctx, 5, 10, 'rgba(204, 238, 255, 0.44)', 2, 1);
      px(ctx, 11, 14, 'rgba(204, 238, 255, 0.48)', 2, 1);
      px(ctx, 0, 6, 'rgba(22, 74, 168, 0.40)', 5, 2);
      px(ctx, 11, 1, 'rgba(22, 74, 168, 0.40)', 4, 2);
      return true;
    }
    case 'lava':
    case 'lava_still': {
      // Dark basalt crust + glowing molten orange & bright yellow magma cells
      fillGrain(ctx, [212, 68, 14], 20, 29);
      px(ctx, 0, 0, '#7c1d08', 5, 3); px(ctx, 10, 1, '#6e1908', 5, 3);
      px(ctx, 4, 6, '#781c08', 6, 3); px(ctx, 0, 11, '#6e1908', 5, 4);
      px(ctx, 11, 11, '#7c1d08', 5, 4);
      px(ctx, 2, 3, '#f97316', 5, 3); px(ctx, 3, 4, '#facc15', 3, 1);
      px(ctx, 9, 4, '#fb923c', 6, 4); px(ctx, 10, 5, '#fef08a', 4, 2);
      px(ctx, 5, 9, '#f97316', 6, 4); px(ctx, 6, 10, '#facc15', 4, 2);
      px(ctx, 1, 8, '#facc15', 2, 2); px(ctx, 12, 9, '#fef08a', 2, 2);
      return false;
    }
    case 'glazed_terracotta': {
      fillGrain(ctx, [44, 150, 162], 9, 30);
      px(ctx, 0, 0, '#1e6e7a', 16, 1); px(ctx, 0, 15, '#1e6e7a', 16, 1);
      px(ctx, 0, 0, '#1e6e7a', 1, 16); px(ctx, 15, 0, '#1e6e7a', 1, 16);
      px(ctx, 4, 4, '#e6be48', 8, 8);
      px(ctx, 6, 6, '#288692', 4, 4);
      return false;
    }
    case 'note_block': {
      fillGrain(ctx, [106, 68, 48], 10, 31, 4);
      px(ctx, 0, 0, '#4c2e1e', 16, 1); px(ctx, 0, 15, '#4c2e1e', 16, 1);
      px(ctx, 0, 0, '#4c2e1e', 1, 16); px(ctx, 15, 0, '#4c2e1e', 1, 16);
      // Recessed acoustic speaker grille lattice
      px(ctx, 3, 3, '#583624', 10, 10);
      px(ctx, 4, 4, '#7a4d36', 8, 8);
      for (const gx of [4, 7, 10]) {
        for (const gy of [4, 7, 10]) {
          px(ctx, gx, gy, '#2b180e', 2, 2);
        }
      }
      return false;
    }
    case 'minecart_side': {
      fillGrain(ctx, [86, 90, 96], 8, 185, 6);
      px(ctx, 0, 0, '#b4bac4', 16, 2);
      px(ctx, 0, 2, '#50545c', 16, 1);
      px(ctx, 0, 14, '#3a3d44', 16, 2);
      px(ctx, 0, 0, '#464952', 1, 16); px(ctx, 15, 0, '#464952', 1, 16);
      // Iron rivets along chassis seam
      for (const rx of [2, 6, 10, 13]) {
        px(ctx, rx, 5, '#363940', 1, 1);
        px(ctx, rx, 11, '#363940', 1, 1);
      }
      return false;
    }
    case 'minecart_bottom': {
      fillGrain(ctx, [68, 72, 78], 8, 186, 4);
      px(ctx, 0, 0, '#363940', 16, 2); px(ctx, 0, 14, '#363940', 16, 2);
      px(ctx, 0, 0, '#363940', 2, 16); px(ctx, 14, 0, '#363940', 2, 16);
      px(ctx, 3, 4, '#50545e', 10, 2); px(ctx, 3, 10, '#50545e', 10, 2);
      return false;
    }
    case 'bell_top':
    case 'bell_bottom':
    case 'bell_side': {
      fillGrain(ctx, [234, 188, 44], 10, kind === 'bell_side' ? 187 : 188, 4);
      px(ctx, 0, 0, '#a87816', 16, 1); px(ctx, 0, 15, '#a87816', 16, 1);
      px(ctx, 0, 0, '#a87816', 1, 16); px(ctx, 15, 0, '#a87816', 1, 16);
      if (kind === 'bell_side') {
        px(ctx, 2, 2, '#fde047', 3, 12);
        px(ctx, 1, 12, '#c8921c', 14, 2);
      } else if (kind === 'bell_bottom') {
        px(ctx, 3, 3, '#7a5410', 10, 10);
        px(ctx, 5, 5, '#463008', 6, 6);
      } else {
        px(ctx, 3, 3, '#fde047', 4, 4);
      }
      return false;
    }
    case 'redstone_dust_line': {
      px(ctx, 6, 0, '#ffffff', 4, 16);
      px(ctx, 5, 2, 'rgba(255,255,255,0.75)', 1, 3);
      px(ctx, 10, 6, 'rgba(255,255,255,0.75)', 1, 3);
      px(ctx, 5, 11, 'rgba(255,255,255,0.75)', 1, 3);
      return true;
    }
    // --- Crisp Cutout Procedural Rails (Wooden Sleepers + Metal/Gold/Redstone Tracks) ---
    case 'rail': {
      for (const y of [1, 5, 9, 13]) {
        px(ctx, 2, y, '#6e4e28', 12, 2);
        px(ctx, 3, y, '#8c6638', 10, 1);
      }
      px(ctx, 2, 0, '#62666e', 2, 16); px(ctx, 3, 0, '#aeb4be', 1, 16);
      px(ctx, 12, 0, '#62666e', 2, 16); px(ctx, 12, 0, '#aeb4be', 1, 16);
      return true;
    }
    case 'rail_corner': {
      // Curved rail connecting South (y=15) to East (x=15)
      px(ctx, 3, 12, '#6e4e28', 10, 2); px(ctx, 5, 9, '#8c6638', 9, 2);
      px(ctx, 8, 6, '#6e4e28', 7, 2); px(ctx, 11, 3, '#8c6638', 4, 8);
      // Outer curve rail (from x=2,y=15 curving to x=15,y=2)
      const outer = [
        [2, 14, 2, 2], [2, 12, 2, 2], [3, 10, 2, 2], [4, 8, 2, 2],
        [5, 6, 2, 2], [7, 5, 2, 2], [9, 3, 2, 2], [11, 2, 2, 2], [13, 2, 3, 2],
      ];
      for (const [rx, ry, rw, rh] of outer) {
        px(ctx, rx, ry, '#62666e', rw, rh);
        px(ctx, rx, ry, '#aeb4be', 1, 1);
      }
      // Inner curve rail (from x=12,y=15 curving to x=15,y=12)
      px(ctx, 12, 14, '#62666e', 2, 2); px(ctx, 12, 12, '#aeb4be', 2, 2);
      px(ctx, 13, 12, '#62666e', 3, 2); px(ctx, 14, 12, '#aeb4be', 2, 1);
      return true;
    }
    case 'powered_rail':
    case 'powered_rail_on': {
      const lit = kind === 'powered_rail_on';
      for (const y of [1, 5, 9, 13]) {
        px(ctx, 2, y, '#6e4e28', 12, 2);
        px(ctx, 3, y, '#8c6638', 10, 1);
      }
      px(ctx, 2, 0, '#b88218', 2, 16); px(ctx, 3, 0, '#facc15', 1, 16);
      px(ctx, 12, 0, '#b88218', 2, 16); px(ctx, 12, 0, '#facc15', 1, 16);
      px(ctx, 7, 1, lit ? '#ef4444' : '#5e1a16', 2, 14);
      if (lit) px(ctx, 7, 3, '#ff9988', 1, 10);
      return true;
    }
    case 'detector_rail':
    case 'detector_rail_on': {
      const lit = kind === 'detector_rail_on';
      for (const y of [1, 5, 9, 13]) px(ctx, 2, y, '#6e4e28', 12, 2);
      px(ctx, 2, 0, '#62666e', 2, 16); px(ctx, 3, 0, '#aeb4be', 1, 16);
      px(ctx, 12, 0, '#62666e', 2, 16); px(ctx, 12, 0, '#aeb4be', 1, 16);
      px(ctx, 5, 5, '#848890', 6, 6);
      px(ctx, 6, 6, lit ? '#ff3526' : '#5a1814', 4, 4);
      if (lit) px(ctx, 7, 7, '#ff9e90', 2, 2);
      return true;
    }
    case 'activator_rail':
    case 'activator_rail_on': {
      const lit = kind === 'activator_rail_on';
      for (const y of [1, 5, 9, 13]) px(ctx, 2, y, '#6e4e28', 12, 2);
      px(ctx, 2, 0, '#62666e', 2, 16); px(ctx, 3, 0, '#aeb4be', 1, 16);
      px(ctx, 12, 0, '#62666e', 2, 16); px(ctx, 12, 0, '#aeb4be', 1, 16);
      px(ctx, 6, 2, '#5a5c64', 4, 12);
      px(ctx, 7, 3, lit ? '#ff3022' : '#5e1a16', 2, 10);
      if (lit) px(ctx, 7, 6, '#ffaa99', 2, 4);
      return true;
    }
    case 'powered_rail_on_emissive': {
      px(ctx, 0, 0, '#000000', 16, 16);
      px(ctx, 7, 1, '#ff2618', 2, 14);
      px(ctx, 7, 3, '#ff8e7a', 2, 10);
      return false;
    }
    case 'detector_rail_on_emissive': {
      px(ctx, 0, 0, '#000000', 16, 16);
      px(ctx, 6, 6, '#ff2a1c', 4, 4);
      px(ctx, 7, 7, '#ff9884', 2, 2);
      return false;
    }
    case 'activator_rail_on_emissive': {
      px(ctx, 0, 0, '#000000', 16, 16);
      px(ctx, 7, 3, '#ff2618', 2, 10);
      px(ctx, 7, 6, '#ff9e8a', 2, 4);
      return false;
    }
    // --- Full Sculk Sensor & Calibrated Sculk Sensor Textures ---
    case 'sculk_sensor':
    case 'sculk_sensor_side': {
      fillGrain(ctx, [12, 52, 64], 9, 32);
      px(ctx, 0, 8, '#c8c4a4', 16, 1); // bone rim along y=8 (top of 8px slab)
      px(ctx, 0, 9, '#0a303c', 16, 1);
      px(ctx, 2, 11, '#1cc8d0', 2, 2); px(ctx, 7, 13, '#1cc8d0', 2, 1);
      px(ctx, 12, 11, '#1cc8d0', 2, 2); px(ctx, 0, 15, '#07222b', 16, 1);
      return false;
    }
    case 'calibrated_sculk_sensor_input_side': {
      drawTextureToCanvas('sculk_sensor_side', ctx);
      px(ctx, 5, 9, '#5e349e', 6, 6);
      px(ctx, 6, 10, '#a876f2', 4, 4);
      px(ctx, 7, 11, '#e0c6ff', 2, 2);
      return false;
    }
    case 'sculk_sensor_top':
    case 'calibrated_sculk_sensor_top': {
      const isCal = kind === 'calibrated_sculk_sensor_top';
      fillGrain(ctx, [12, 46, 58], 8, isCal ? 183 : 184);
      px(ctx, 0, 0, '#c8c4a4', 16, 2); px(ctx, 0, 14, '#c8c4a4', 16, 2);
      px(ctx, 0, 0, '#c8c4a4', 2, 16); px(ctx, 14, 0, '#c8c4a4', 2, 16);
      px(ctx, 3, 3, '#18b8c4', 2, 2); px(ctx, 11, 3, '#18b8c4', 2, 2);
      px(ctx, 3, 11, '#18b8c4', 2, 2); px(ctx, 11, 11, '#18b8c4', 2, 2);
      if (isCal) {
        px(ctx, 5, 5, '#7c4ec4', 6, 6);
        px(ctx, 6, 6, '#b78cf8', 4, 4);
        px(ctx, 7, 10, '#a876f2', 2, 4);
      } else {
        px(ctx, 6, 6, '#0a222c', 4, 4);
        px(ctx, 7, 7, '#18c4ce', 2, 2);
      }
      return false;
    }
    case 'sculk_sensor_bottom': {
      fillGrain(ctx, [10, 38, 48], 8, 185);
      px(ctx, 0, 0, '#b0ac8e', 3, 3); px(ctx, 13, 0, '#b0ac8e', 3, 3);
      px(ctx, 0, 13, '#b0ac8e', 3, 3); px(ctx, 13, 13, '#b0ac8e', 3, 3);
      return false;
    }
    case 'sculk_sensor_tendril_active':
    case 'sculk_sensor_tendril_inactive': {
      const active = kind === 'sculk_sensor_tendril_active';
      // Matches renderer3d.js UV [4, 8, 12, 16]
      const c1 = active ? '#22d3ee' : '#0f4c5c';
      const c2 = active ? '#a5f3fc' : '#187285';
      px(ctx, 7, 12, c1, 2, 4);
      px(ctx, 5, 10, c1, 6, 3);
      px(ctx, 4, 9, c2, 3, 2); px(ctx, 9, 9, c2, 3, 2);
      px(ctx, 6, 8, c2, 4, 2);
      return true;
    }
    case 'calibrated_sculk_sensor_amethyst': {
      // Matches renderer3d.js UV [0, 4, 16, 16]
      px(ctx, 7, 4, '#d8b4fe', 2, 12);
      px(ctx, 5, 7, '#a855f7', 6, 9);
      px(ctx, 3, 10, '#7e22ce', 10, 6);
      px(ctx, 6, 6, '#f3e8ff', 2, 4);
      px(ctx, 10, 9, '#c084fc', 2, 5);
      return true;
    }
    // --- Forged Dark Iron Anvil & Tops ---
    case 'anvil':
    case 'anvil_top':
    case 'chipped_anvil_top':
    case 'damaged_anvil_top': {
      fillGrain(ctx, [74, 75, 80], 7, 186);
      px(ctx, 0, 0, '#323338', 16, 1); px(ctx, 0, 15, '#323338', 16, 1);
      px(ctx, 0, 0, '#323338', 1, 16); px(ctx, 15, 0, '#323338', 1, 16);
      px(ctx, 2, 2, '#5e6068', 12, 1);
      if (kind.endsWith('_top')) {
        px(ctx, 3, 3, '#3c3d42', 10, 10);
        px(ctx, 4, 4, '#565860', 8, 8);
      }
      if (kind === 'chipped_anvil_top' || kind === 'damaged_anvil_top') {
        px(ctx, 4, 5, '#1e1f22', 2, 4); px(ctx, 6, 8, '#1e1f22', 3, 1);
      }
      if (kind === 'damaged_anvil_top') {
        px(ctx, 10, 3, '#1e1f22', 2, 6); px(ctx, 7, 11, '#1e1f22', 5, 2);
      }
      return false;
    }
    // --- Scaffolding Transparent Bamboo Lattice ---
    case 'scaffolding_top':
    case 'scaffolding_bottom': {
      px(ctx, 0, 0, '#b59445', 16, 2); px(ctx, 0, 14, '#b59445', 16, 2);
      px(ctx, 0, 0, '#b59445', 2, 16); px(ctx, 14, 0, '#b59445', 2, 16);
      px(ctx, 0, 0, '#d8ba68', 16, 1); px(ctx, 0, 0, '#d8ba68', 1, 16);
      for (const p of [5, 10]) {
        px(ctx, p, 2, '#a38238', 1, 12);
        px(ctx, 2, p, '#a38238', 12, 1);
      }
      return true;
    }
    case 'scaffolding_side': {
      px(ctx, 0, 0, '#b59445', 2, 16); px(ctx, 14, 0, '#b59445', 2, 16);
      px(ctx, 0, 0, '#d8ba68', 16, 2); px(ctx, 0, 2, '#7d6224', 16, 1);
      px(ctx, 1, 0, '#7d6224', 1, 16); px(ctx, 14, 0, '#7d6224', 1, 16);
      // Light diagonal bamboo cross-straps
      for (let i = 3; i < 13; i += 2) {
        px(ctx, i, i, '#9c7d34', 1, 1);
        px(ctx, 15 - i, i, '#9c7d34', 1, 1);
      }
      return true;
    }
    // --- Chain, End Rod, Lightning Rod, Decorated Pot, Flower Pot, Vine, Dripstone ---
    case 'chain': {
      for (const y of [0, 6, 12]) {
        px(ctx, 6, y, '#2e3340', 4, 4);
        px(ctx, 7, y + 1, '#5d667a', 2, 2);
        ctx.clearRect(7, y + 1, 2, 2);
      }
      for (const y of [3, 9]) {
        px(ctx, 7, y, '#4a5264', 2, 4);
        px(ctx, 7, y + 1, '#788296', 1, 2);
      }
      return true;
    }
    case 'end_rod': {
      fillGrain(ctx, [242, 238, 226], 4, 187);
      px(ctx, 0, 0, '#ffffff', 16, 4);
      px(ctx, 0, 14, '#a474a6', 16, 2);
      return false;
    }
    case 'lightning_rod':
    case 'lightning_rod_on':
    case 'waxed_lightning_rod':
    case 'exposed_lightning_rod':
    case 'waxed_exposed_lightning_rod':
    case 'weathered_lightning_rod':
    case 'waxed_weathered_lightning_rod':
    case 'oxidized_lightning_rod':
    case 'waxed_oxidized_lightning_rod': {
      const isOn = kind === 'lightning_rod_on';
      const clean = kind.replace(/^waxed_/, '');
      const pal = isOn
        ? { base: [228, 250, 255], hi: '#ffffff', mid: '#d8f8ff', dark: '#98d8ec', accent: '#ffffff' }
        : clean === 'exposed_lightning_rod'
          ? { base: [162, 126, 102], hi: '#cfa284', mid: '#a47d64', dark: '#6d5242', accent: '#6fa088' }
          : clean === 'weathered_lightning_rod'
            ? { base: [108, 152, 114], hi: '#8cc494', mid: '#6c9872', dark: '#46684e', accent: '#98725a' }
            : clean === 'oxidized_lightning_rod'
              ? { base: [82, 162, 132], hi: '#7ed4b4', mid: '#52a284', dark: '#326a56', accent: '#9ee8cc' }
              : { base: [198, 108, 76], hi: '#f0a682', mid: '#c66c4c', dark: '#7c3e26', accent: '#5ca88e' };
      // Base canvas fill (useful if sampled outside UV region) + exact Mojang UV regions:
      // [0,0,4,4] = 4x4 cap bulb, [0,4,2,16] = 2px-wide shaft (height 12 from y=4..15)
      fillGrain(ctx, pal.base, isOn ? 3 : 8, 188 + hashStr(kind));
      // 4x4 Cap at [0,0,4,4]
      px(ctx, 0, 0, pal.dark, 4, 4);
      px(ctx, 0, 0, pal.mid, 3, 3);
      px(ctx, 0, 0, pal.hi, 2, 2);
      px(ctx, 2, 2, pal.accent, 1, 1);
      px(ctx, 3, 3, pal.dark, 1, 1);
      // 2x12 Shaft at [0,4,2,12]
      px(ctx, 0, 4, pal.hi, 1, 12);
      px(ctx, 1, 4, pal.dark, 1, 12);
      px(ctx, 0, 7, pal.mid, 1, 1);
      px(ctx, 1, 7, pal.accent, 1, 1);
      px(ctx, 0, 12, pal.mid, 1, 1);
      px(ctx, 1, 14, pal.mid, 1, 1);
      return false;
    }
    case 'sponge':
    case 'wet_sponge': {
      const wet = kind === 'wet_sponge';
      fillGrain(ctx, wet ? [159, 168, 60] : [195, 192, 74], 10, wet ? 1891 : 1890, 4);
      const poreOuter = wet ? '#526425' : '#8a7d20';
      const poreDeep = wet ? '#364616' : '#6b5e14';
      const hi = wet ? '#bac856' : '#e4e070';
      const pores = [
        [1, 1, 3, 2], [7, 2, 2, 3], [12, 1, 3, 2],
        [3, 6, 3, 3], [9, 7, 2, 2], [13, 6, 2, 3],
        [1, 11, 2, 3], [6, 12, 3, 2], [11, 11, 3, 3],
      ];
      for (const [x, y, w, h] of pores) {
        px(ctx, x, y, poreOuter, w, h);
        px(ctx, x + (w > 2 ? 1 : 0), y + (h > 2 ? 1 : 0), poreDeep, Math.max(1, w - 1), Math.max(1, h - 1));
        if (x > 0) px(ctx, x - 1, y, hi, 1, 1);
      }
      px(ctx, 5, 4, hi, 2, 1); px(ctx, 10, 10, hi, 2, 1); px(ctx, 4, 14, hi, 2, 1);
      return false;
    }
    case 'redstone_ore':
    case 'deepslate_redstone_ore': {
      const deep = kind === 'deepslate_redstone_ore';
      fillGrain(ctx, deep ? [74, 74, 80] : [126, 126, 126], deep ? 9 : 11, deep ? 1893 : 1892, 6);
      const seam = deep ? '#323238' : '#666668';
      const hi = deep ? '#5f5f68' : '#949498';
      px(ctx, 1, 3, seam, 6, 1); px(ctx, 9, 8, seam, 6, 1); px(ctx, 2, 13, seam, 8, 1);
      px(ctx, 2, 2, hi, 4, 1); px(ctx, 10, 7, hi, 4, 1);
      const flecks = [
        [2, 2, 2, 2], [9, 1, 3, 2], [5, 6, 2, 2],
        [12, 5, 2, 2], [1, 9, 2, 2], [8, 10, 3, 2],
        [4, 13, 2, 2], [12, 12, 2, 2],
      ];
      for (const [fx, fy, fw, fh] of flecks) {
        px(ctx, fx, fy, '#a81414', fw, fh);
        px(ctx, fx, fy, '#e11d1d', Math.max(1, fw - 1), Math.max(1, fh - 1));
        px(ctx, fx, fy, '#ff5448', 1, 1);
      }
      return false;
    }
    case 'kelp':
    case 'kelp_plant': {
      ctx.clearRect(0, 0, 16, 16);
      const isTop = kind === 'kelp';
      const yStart = isTop ? 3 : 0;
      for (let y = yStart; y < 16; y++) {
        const wave = Math.round(Math.sin(y * 0.65) * 1.4);
        const cx = 6 + wave;
        px(ctx, cx, y, '#2a5f22', 4, 1);
        px(ctx, cx + 1, y, '#4a8f34', 2, 1);
        if ((y & 1) === 0) px(ctx, cx + 1, y, '#6cb848', 1, 1);
        if (y % 4 === 1) {
          px(ctx, cx - 2, y, '#38762c', 2, 2);
          px(ctx, cx + 4, y + 1, '#38762c', 2, 2);
        }
      }
      if (isTop) {
        px(ctx, 6, 2, '#4a8f34', 4, 2);
        px(ctx, 7, 1, '#6cb848', 2, 2);
      }
      return true;
    }
    case 'seagrass':
    case 'tall_seagrass_bottom':
    case 'tall_seagrass_top': {
      ctx.clearRect(0, 0, 16, 16);
      const isTop = kind === 'tall_seagrass_top';
      const isBot = kind === 'tall_seagrass_bottom';
      const blades = [
        { x: 3, top: isTop ? 4 : (isBot ? 0 : 5), dir: 1 },
        { x: 6, top: isTop ? 2 : (isBot ? 0 : 3), dir: -1 },
        { x: 9, top: isTop ? 5 : (isBot ? 0 : 4), dir: 1 },
        { x: 12, top: isTop ? 6 : (isBot ? 0 : 6), dir: -1 },
      ];
      for (const b of blades) {
        for (let y = b.top; y < 16; y++) {
          const dx = Math.round(Math.sin((y + b.x) * 0.5) * 0.8 * b.dir);
          const bx = Math.max(0, Math.min(14, b.x + dx));
          px(ctx, bx, y, y < b.top + 3 ? '#5ec248' : '#358832', 2, 1);
          px(ctx, bx, y, y < b.top + 4 ? '#7ee060' : '#4aa640', 1, 1);
        }
      }
      return true;
    }
    case 'red_mushroom':
    case 'brown_mushroom': {
      ctx.clearRect(0, 0, 16, 16);
      const isRed = kind === 'red_mushroom';
      // Stem
      px(ctx, 6, 10, '#d8ccb8', 4, 6);
      px(ctx, 9, 10, '#b8aa94', 1, 6);
      // Cap
      const capMain = isRed ? '#c82020' : '#8d6644';
      const capDark = isRed ? '#8f1212' : '#64462c';
      px(ctx, 3, 6, capDark, 10, 5);
      px(ctx, 4, 5, capMain, 8, 5);
      px(ctx, 5, 4, capMain, 6, 2);
      if (isRed) {
        px(ctx, 5, 6, '#f4f0e8', 2, 2);
        px(ctx, 9, 5, '#f4f0e8', 2, 2);
        px(ctx, 10, 8, '#f4f0e8', 2, 1);
      } else {
        px(ctx, 5, 6, '#a9805a', 3, 1);
        px(ctx, 9, 7, '#a9805a', 2, 1);
      }
      return true;
    }
    case 'lectern_book_cover': {
      fillGrain(ctx, [118, 44, 24], 7, 1895);
      px(ctx, 0, 0, '#4f1b0d', 16, 1); px(ctx, 0, 15, '#4f1b0d', 16, 1);
      px(ctx, 0, 0, '#4f1b0d', 1, 16); px(ctx, 15, 0, '#4f1b0d', 1, 16);
      px(ctx, 2, 2, '#d6a432', 12, 1); px(ctx, 2, 13, '#d6a432', 12, 1);
      px(ctx, 2, 2, '#d6a432', 1, 12); px(ctx, 13, 2, '#d6a432', 1, 12);
      return false;
    }
    case 'lectern_book_page': {
      fillGrain(ctx, [242, 232, 206], 5, 1896);
      px(ctx, 0, 0, '#cfc09b', 16, 1); px(ctx, 0, 15, '#cfc09b', 16, 1);
      px(ctx, 0, 0, '#d8cab0', 1, 16); px(ctx, 15, 0, '#cfc09b', 1, 16);
      for (const y of [3, 5, 7, 9, 11, 13]) {
        px(ctx, 2, y, '#6e604a', y === 13 ? 7 : 11, 1);
      }
      return false;
    }
    case 'decorated_pot':
    case 'decorated_pot_side': {
      fillGrain(ctx, [154, 88, 62], 9, 189);
      px(ctx, 0, 0, '#6e3b28', 16, 2); px(ctx, 0, 14, '#6e3b28', 16, 2);
      px(ctx, 0, 0, '#6e3b28', 1, 16); px(ctx, 15, 0, '#6e3b28', 1, 16);
      px(ctx, 3, 3, '#b87254', 10, 1); px(ctx, 3, 12, '#b87254', 10, 1);
      return false;
    }
    case 'decorated_pot_top':
    case 'decorated_pot_bottom':
    case 'decorated_pot_neck_side':
    case 'decorated_pot_neck_top': {
      fillGrain(ctx, [144, 80, 62], 8, 190);
      px(ctx, 0, 0, '#683624', 16, 2); px(ctx, 0, 14, '#683624', 16, 2);
      px(ctx, 0, 0, '#683624', 2, 16); px(ctx, 14, 0, '#683624', 2, 16);
      if (kind === 'decorated_pot_neck_top') {
        px(ctx, 4, 4, '#26140e', 8, 8);
      }
      return false;
    }
    case 'shulker_spark':
    case 'shulker_spark_alt': {
      fillGrain(ctx, [232, 208, 166], 10, kind === 'shulker_spark' ? 271 : 272);
      px(ctx, 0, 0, '#fff7e6', 16, 2); px(ctx, 0, 14, '#c4a472', 16, 2);
      px(ctx, 4, 4, '#fef3c7', 8, 8);
      px(ctx, 6, 6, '#e9d5ff', 4, 4);
      return false;
    }
    case 'flower_pot': {
      fillGrain(ctx, [150, 82, 58], 8, 190);
      px(ctx, 0, 0, '#6b3624', 16, 1); px(ctx, 0, 15, '#6b3624', 16, 1);
      px(ctx, 0, 0, '#6b3624', 1, 16); px(ctx, 15, 0, '#6b3624', 1, 16);
      px(ctx, 1, 1, '#b56c50', 14, 2);
      return false;
    }
    case 'vine': {
      const strands = [
        [2, 0, 2, 14], [6, 1, 2, 11], [10, 0, 2, 15], [13, 2, 2, 10],
        [4, 4, 2, 3], [8, 7, 2, 4], [1, 10, 3, 2], [11, 11, 3, 2],
      ];
      for (const [vx, vy, vw, vh] of strands) {
        px(ctx, vx, vy, '#3e7c22', vw, vh);
        px(ctx, vx, vy, '#62b238', 1, Math.max(1, vh - 1));
      }
      return true;
    }
    case 'dripstone_block': {
      fillGrain(ctx, [132, 106, 92], 12, 191, 6);
      px(ctx, 1, 4, '#634d42', 6, 1); px(ctx, 9, 10, '#634d42', 6, 1);
      px(ctx, 3, 8, '#a08474', 5, 2);
      return false;
    }
    case 'grindstone_pivot': {
      fillGrain(ctx, [72, 48, 28], 9, 194);
      px(ctx, 1, 1, '#5a5a5e', 4, 4); px(ctx, 2, 2, '#8a8a90', 2, 2);
      return false;
    }
    case 'small_dripleaf_top': {
      fillGrain(ctx, [98, 138, 46], 12, 195);
      px(ctx, 0, 0, '#4c7024', 8, 1); px(ctx, 0, 0, '#4c7024', 1, 8); px(ctx, 3, 3, '#86ac4a', 2, 2);
      return true;
    }
    case 'small_dripleaf_side': {
      px(ctx, 0, 0, '#587c2c', 8, 1);
      return true;
    }
    case 'small_dripleaf_stem_top':
    case 'small_dripleaf_stem_bottom': {
      px(ctx, 7, 0, '#587c2c', 2, 16); px(ctx, 7, 0, '#7ba044', 1, 16);
      px(ctx, 5, 6, '#587c2c', 2, 1); px(ctx, 9, 10, '#587c2c', 2, 1);
      return true;
    }
    case 'conduit_eye_closed': {
      px(ctx, 4, 2, '#6e5a46', 8, 12); px(ctx, 2, 4, '#6e5a46', 12, 8);
      px(ctx, 3, 8, '#2c221a', 10, 1);
      return true;
    }
    case 'stonecutter_saw': {
      drawSawBlade(ctx, 0);
      return true;
    }
    case 'glow_lichen':
      drawDecalClumps(ctx, 1409, 15, ['#70837a', '#5b6f66', '#8fa79b', '#a9bfae']);
      return true;
    case 'sculk_vein':
      drawDecalClumps(ctx, 2203, 16, ['#0b2a33', '#05191f', '#0f4650', '#29dfeb']);
      return true;
    case 'resin_clump':
      drawDecalClumps(ctx, 3121, 7, ['#e0661a', '#b84a0e', '#f98a2b', '#ffb04a']);
      return true;
    // --- Cake, Respawn Anchor, End Portal Frame, Beehives, Basalt, Moss, Amethyst, Powder Snow ---
    case 'cake_top': {
      fillGrain(ctx, [244, 240, 232], 5, 192);
      for (const [sx, sy] of [[3, 3], [11, 4], [7, 7], [4, 11], [12, 12], [8, 13]]) {
        px(ctx, sx, sy, '#dc2626', 2, 2);
        px(ctx, sx, sy, '#f87171', 1, 1);
      }
      return false;
    }
    case 'cake_side': {
      fillGrain(ctx, [196, 132, 68], 8, 193);
      px(ctx, 0, 0, '#f5f1e8', 16, 4);
      for (let x = 0; x < 16; x += 4) px(ctx, x, 4, '#f5f1e8', 2, 2);
      px(ctx, 0, 15, '#8c5624', 16, 1);
      return false;
    }
    case 'cake_bottom': {
      fillGrain(ctx, [178, 116, 56], 9, 194);
      return false;
    }
    case 'cake_inner': {
      fillGrain(ctx, [188, 122, 62], 8, 195);
      px(ctx, 0, 0, '#f5f1e8', 16, 3);
      px(ctx, 0, 7, '#dc2626', 16, 2);
      px(ctx, 0, 12, '#f5f1e8', 16, 1);
      return false;
    }
    case 'respawn_anchor_top_off':
    case 'respawn_anchor_top': {
      const lit = kind === 'respawn_anchor_top';
      fillGrain(ctx, [24, 18, 36], 8, 196);
      px(ctx, 0, 0, '#3e275a', 16, 2); px(ctx, 0, 14, '#3e275a', 16, 2);
      px(ctx, 0, 0, '#3e275a', 2, 16); px(ctx, 14, 0, '#3e275a', 2, 16);
      if (lit) {
        px(ctx, 3, 3, '#b45309', 10, 10);
        px(ctx, 4, 4, '#f59e0b', 8, 8);
        px(ctx, 6, 6, '#fef08a', 4, 4);
      } else {
        px(ctx, 3, 3, '#130e1e', 10, 10);
        px(ctx, 5, 5, '#2b1b42', 6, 6);
      }
      return false;
    }
    case 'respawn_anchor_bottom': {
      drawTextureToCanvas('obsidian', ctx);
      return false;
    }
    case 'respawn_anchor_side0':
    case 'respawn_anchor_side1':
    case 'respawn_anchor_side2':
    case 'respawn_anchor_side3':
    case 'respawn_anchor_side4': {
      const chg = Number(kind.slice(-1)) || 0;
      drawTextureToCanvas('obsidian', ctx);
      px(ctx, 1, 1, '#582e8c', 14, 2); px(ctx, 1, 13, '#582e8c', 14, 2);
      px(ctx, 4, 4, '#140e20', 8, 8);
      for (let i = 0; i < 4; i++) {
        px(ctx, 5, 10 - i * 2, i < chg ? '#fbbf24' : '#2d1c44', 6, 1);
      }
      return false;
    }
    case 'end_portal_frame_top': {
      fillGrain(ctx, [72, 118, 104], 9, 197);
      px(ctx, 0, 0, '#dcdca8', 3, 3); px(ctx, 13, 0, '#dcdca8', 3, 3);
      px(ctx, 0, 13, '#dcdca8', 3, 3); px(ctx, 13, 13, '#dcdca8', 3, 3);
      px(ctx, 4, 4, '#2b4a42', 8, 8);
      px(ctx, 5, 5, '#192b26', 6, 6);
      return false;
    }
    case 'end_portal_frame_side': {
      fillGrain(ctx, [218, 218, 162], 9, 198);
      px(ctx, 0, 0, '#4a7a6c', 16, 4);
      px(ctx, 0, 4, '#2f5248', 16, 1);
      px(ctx, 5, 4, '#4a7a6c', 6, 3);
      return false;
    }
    case 'end_portal_frame_eye': {
      fillGrain(ctx, [34, 158, 92], 12, 199);
      px(ctx, 2, 2, '#4ade80', 12, 12);
      px(ctx, 6, 3, '#0a2016', 4, 10);
      px(ctx, 5, 5, '#bbf7d0', 2, 2);
      return false;
    }
    case 'beehive_side': {
      fillGrain(ctx, [168, 132, 82], 8, 250, 6);
      for (const y of [0, 4, 8, 12]) px(ctx, 0, y, '#7a592e', 16, 1);
      return false;
    }
    case 'beehive_end': {
      fillGrain(ctx, [172, 136, 84], 7, 251, 5);
      px(ctx, 0, 0, '#6e4e28', 16, 2); px(ctx, 0, 14, '#6e4e28', 16, 2);
      px(ctx, 0, 0, '#6e4e28', 2, 16); px(ctx, 14, 0, '#6e4e28', 2, 16);
      for (const y of [5, 10]) px(ctx, 2, y, '#825e32', 12, 1);
      return false;
    }
    case 'bee_nest_side': {
      fillGrain(ctx, [202, 154, 68], 10, 252, 6);
      for (const y of [3, 7, 11, 15]) px(ctx, 0, y, '#966b22', 16, 1);
      px(ctx, 2, 5, '#f2be42', 4, 2); px(ctx, 10, 9, '#f2be42', 4, 2);
      return false;
    }
    case 'bee_nest_top':
    case 'bee_nest_bottom': {
      fillGrain(ctx, [196, 148, 62], 10, 253);
      for (const [hx, hy] of [[2, 2], [8, 2], [5, 6], [11, 6], [2, 10], [8, 10]]) {
        px(ctx, hx, hy, '#8f641e', 4, 3);
        px(ctx, hx + 1, hy + 1, '#e6ae32', 2, 1);
      }
      return false;
    }
    case 'basalt_top': {
      fillGrain(ctx, [76, 76, 84], 10, 254);
      px(ctx, 0, 0, '#303038', 16, 1); px(ctx, 0, 15, '#303038', 16, 1);
      px(ctx, 0, 0, '#303038', 1, 16); px(ctx, 15, 0, '#303038', 1, 16);
      px(ctx, 3, 3, '#3c3c44', 10, 10); px(ctx, 5, 5, '#686872', 6, 6);
      return false;
    }
    case 'basalt_side': {
      fillGrain(ctx, [72, 72, 80], 11, 255);
      for (const x of [1, 5, 9, 13]) px(ctx, x, 0, '#32323a', 1, 16);
      for (const x of [3, 7, 11, 15]) px(ctx, x, 0, '#62626e', 1, 16);
      return false;
    }
    case 'moss_block': {
      fillGrain(ctx, [89, 114, 44], 18, 256);
      for (const [mx, my, c] of [[2, 2, '#6f9c38'], [8, 3, '#3f5a1e'], [12, 6, '#7eab44'], [4, 9, '#3e581c'], [9, 11, '#75a23c'], [2, 13, '#689032']]) {
        px(ctx, mx, my, c, 3, 2);
      }
      return false;
    }
    case 'amethyst_block':
    case 'budding_amethyst': {
      fillGrain(ctx, [132, 92, 194], 14, kind === 'budding_amethyst' ? 257 : 258);
      px(ctx, 0, 0, '#5a3696', 16, 1); px(ctx, 0, 15, '#5a3696', 16, 1);
      px(ctx, 0, 0, '#5a3696', 1, 16); px(ctx, 15, 0, '#5a3696', 1, 16);
      px(ctx, 2, 2, '#c098f8', 4, 4); px(ctx, 3, 3, '#e8d8ff', 2, 2);
      px(ctx, 9, 7, '#a876f2', 5, 5); px(ctx, 10, 8, '#dcc2ff', 2, 2);
      px(ctx, 3, 10, '#6e42b4', 4, 4);
      if (kind === 'budding_amethyst') {
        px(ctx, 4, 4, '#2e1648', 8, 1); px(ctx, 4, 11, '#2e1648', 8, 1);
        px(ctx, 4, 4, '#2e1648', 1, 8); px(ctx, 11, 4, '#2e1648', 1, 8);
      }
      return false;
    }
    case 'amethyst_cluster':
    case 'large_amethyst_bud':
    case 'medium_amethyst_bud':
    case 'small_amethyst_bud': {
      const h = kind === 'small_amethyst_bud' ? 5 : (kind === 'medium_amethyst_bud' ? 8 : (kind === 'large_amethyst_bud' ? 11 : 14));
      const y0 = 16 - h;
      px(ctx, 7, y0, '#d8b4fe', 2, h);
      px(ctx, 5, Math.min(13, y0 + 3), '#a855f7', 6, Math.max(3, h - 3));
      px(ctx, 3, Math.min(14, y0 + 6), '#7e22ce', 10, Math.max(2, h - 6));
      px(ctx, 7, y0 + 1, '#f5e8ff', 1, Math.max(2, h - 4));
      return true;
    }
    case 'powder_snow': {
      // Soft clean snow with delicate frost flecks — zero dark border!
      fillGrain(ctx, [242, 250, 252], 5, 259);
      px(ctx, 3, 3, '#dcf0f5', 2, 1); px(ctx, 10, 6, '#e2f4f8', 3, 1);
      px(ctx, 5, 11, '#dcf0f5', 2, 2); px(ctx, 11, 13, '#ffffff', 2, 1);
      return false;
    }
    case 'copper_chest':
    case 'copper_chest_front': {
      fillGrain(ctx, [192, 108, 72], 10, 61, 4);
      px(ctx, 0, 0, '#6e3822', 16, 1); px(ctx, 0, 15, '#6e3822', 16, 1);
      px(ctx, 0, 0, '#6e3822', 1, 16); px(ctx, 15, 0, '#6e3822', 1, 16);
      px(ctx, 0, 5, '#3a1d10', 16, 1);
      px(ctx, 2, 2, '#5ca892', 2, 2); px(ctx, 12, 11, '#5ca892', 2, 2);
      px(ctx, 7, 4, '#56b59b', 2, 4);
      px(ctx, 7, 6, '#367866', 2, 2);
      return false;
    }
    case 'copper_chest_side':
    case 'copper_chest_top':
    case 'copper_chest_bottom': {
      fillGrain(ctx, [188, 104, 68], 9, 62, 4);
      px(ctx, 0, 0, '#6e3822', 16, 1); px(ctx, 0, 15, '#6e3822', 16, 1);
      px(ctx, 0, 0, '#6e3822', 1, 16); px(ctx, 15, 0, '#6e3822', 1, 16);
      if (kind === 'copper_chest_side') px(ctx, 0, 5, '#3a1d10', 16, 1);
      px(ctx, 3, 2, '#5ea892', 2, 2); px(ctx, 11, 12, '#5ea892', 2, 2);
      return false;
    }
    case 'copper_chest_latch': {
      px(ctx, 0, 0, '#64c2a6', 16, 16);
      px(ctx, 0, 8, '#3a7a68', 16, 8);
      return false;
    }
    case 'shelf':
    case 'shelf_front': {
      fillGrain(ctx, [168, 128, 76], 7, 63, 4);
      px(ctx, 0, 0, '#5e401e', 16, 2); px(ctx, 0, 14, '#5e401e', 16, 2);
      px(ctx, 0, 0, '#5e401e', 1, 16); px(ctx, 15, 0, '#5e401e', 1, 16);
      px(ctx, 1, 2, '#2d1e0e', 14, 12);
      px(ctx, 5, 2, '#825d30', 1, 12); px(ctx, 10, 2, '#825d30', 1, 12);
      px(ctx, 1, 12, '#a8804a', 14, 2);
      return false;
    }
    case 'shelf_side':
    case 'shelf_top': {
      fillGrain(ctx, [164, 124, 74], 7, 64, 6);
      px(ctx, 0, 0, '#5e401e', 16, 1); px(ctx, 0, 15, '#5e401e', 16, 1);
      px(ctx, 0, 0, '#5e401e', 1, 16); px(ctx, 15, 0, '#5e401e', 1, 16);
      return false;
    }
    case 'daylight_detector_top':
    case 'daylight_detector_inverted_top': {
      const inv = kind.includes('inverted');
      fillGrain(ctx, inv ? [112, 134, 156] : [188, 168, 124], 9, inv ? 65 : 66);
      px(ctx, 0, 0, '#5e4226', 16, 2); px(ctx, 0, 14, '#5e4226', 16, 2);
      px(ctx, 0, 0, '#5e4226', 2, 16); px(ctx, 14, 0, '#5e4226', 2, 16);
      for (const p of [5, 10]) {
        px(ctx, p, 2, inv ? '#4b647d' : '#8c7852', 1, 12);
        px(ctx, 2, p, inv ? '#4b647d' : '#8c7852', 12, 1);
      }
      return false;
    }
    case 'daylight_detector_side': {
      fillGrain(ctx, [118, 86, 52], 8, 67, 6);
      px(ctx, 0, 0, '#54391e', 16, 1); px(ctx, 0, 15, '#54391e', 16, 1);
      return false;
    }
    case 'spruce_trapdoor':
    case 'oak_trapdoor':
    case 'iron_trapdoor': {
      const isIron = kind === 'iron_trapdoor';
      const isSpruce = kind === 'spruce_trapdoor';
      const base = isIron ? [210, 214, 220] : (isSpruce ? [114, 84, 52] : [166, 130, 78]);
      const rim = isIron ? '#7a808c' : (isSpruce ? '#452f1b' : '#6e4f28');
      fillGrain(ctx, base, 8, hashStr(kind), 6);
      px(ctx, 0, 0, rim, 16, 2); px(ctx, 0, 14, rim, 16, 2);
      px(ctx, 0, 0, rim, 2, 16); px(ctx, 14, 0, rim, 2, 16);
      if (isSpruce) {
        px(ctx, 0, 5, rim, 16, 1); px(ctx, 0, 10, rim, 16, 1);
        px(ctx, 3, 2, '#5c6068', 2, 12); px(ctx, 11, 2, '#5c6068', 2, 12);
        return false;
      }
      // Cutout 4 window panes for oak/iron trapdoors
      ctx.clearRect(3, 3, 4, 4); ctx.clearRect(9, 3, 4, 4);
      ctx.clearRect(3, 9, 4, 4); ctx.clearRect(9, 9, 4, 4);
      return true;
    }
    case 'cactus_side': {
      fillGrain(ctx, [86, 130, 44], 10, 68);
      for (const x of [3, 7, 11]) px(ctx, x, 0, '#3e661e', 1, 16);
      for (const [sx, sy] of [[2, 3], [6, 8], [10, 4], [13, 11], [4, 13], [9, 14]]) {
        px(ctx, sx, sy, '#1b2b10', 1, 1);
      }
      return false;
    }
    case 'cactus_top':
    case 'cactus_bottom': {
      fillGrain(ctx, [94, 140, 50], 9, 69);
      px(ctx, 0, 0, '#3e661e', 16, 1); px(ctx, 0, 15, '#3e661e', 16, 1);
      px(ctx, 0, 0, '#3e661e', 1, 16); px(ctx, 15, 0, '#3e661e', 1, 16);
      px(ctx, 5, 5, '#689c36', 6, 6);
      return false;
    }
    case 'iron_bars': {
      for (const x of [2, 7, 12]) {
        px(ctx, x, 0, '#5a6069', 2, 16);
        px(ctx, x, 0, '#9aa2ad', 1, 16);
      }
      px(ctx, 0, 4, '#6e747e', 16, 2);
      px(ctx, 0, 11, '#6e747e', 16, 2);
      return true;
    }
    case 'magma':
    case 'magma_block': {
      fillGrain(ctx, [62, 24, 18], 12, 70);
      px(ctx, 2, 2, '#d9480f', 4, 3); px(ctx, 3, 3, '#ff922b', 2, 1);
      px(ctx, 9, 5, '#e8590c', 5, 3); px(ctx, 10, 6, '#ffd43b', 3, 1);
      px(ctx, 4, 10, '#d9480f', 6, 3); px(ctx, 6, 11, '#ff922b', 2, 1);
      return false;
    }
    case 'soul_sand': {
      fillGrain(ctx, [82, 62, 48], 11, 71);
      px(ctx, 3, 3, '#33241a', 3, 3); px(ctx, 10, 4, '#33241a', 3, 3);
      px(ctx, 6, 9, '#2b1e15', 4, 4);
      return false;
    }
    case 'soul_soil': {
      fillGrain(ctx, [76, 58, 46], 10, 72, 8);
      px(ctx, 1, 2, '#3d2c20', 8, 2); px(ctx, 7, 5, '#5c4434', 7, 2);
      px(ctx, 2, 9, '#3a281d', 9, 2); px(ctx, 5, 12, '#624838', 9, 2);
      return false;
    }
    case 'beehive_front':
    case 'bee_nest_front':
    case 'beehive_front_honey':
    case 'bee_nest_front_honey': {
      const isNest = kind.includes('nest');
      const isHoney = kind.endsWith('_honey');
      fillGrain(ctx, isNest ? [204, 158, 72] : [172, 134, 82], 9, 73, 6);
      for (const y of [0, 4, 8, 12]) px(ctx, 0, y, isNest ? '#8c6522' : '#7a592e', 16, 1);
      px(ctx, 2, 5, '#2b1c0e', 12, 3);
      px(ctx, 3, 6, isHoney ? '#fbbf24' : '#f5b82e', 10, 1);
      if (isHoney) {
        px(ctx, 2, 6, '#f59e0b', 12, 2);
        px(ctx, 3, 8, '#fbbf24', 2, 3);
        px(ctx, 7, 8, '#f59e0b', 3, 4);
        px(ctx, 11, 8, '#fbbf24', 2, 2);
        px(ctx, 4, 9, '#fef08a', 1, 1);
        px(ctx, 8, 9, '#fef08a', 1, 2);
      }
      return false;
    }
    case 'nether_portal': {
      fillGrain(ctx, [112, 28, 212], 24, 74);
      px(ctx, 3, 2, '#c084fc', 3, 5); px(ctx, 10, 7, '#a855f7', 3, 6);
      px(ctx, 5, 10, '#d8b4fe', 2, 4);
      return true;
    }
    case 'wither_rose': {
      px(ctx, 7, 8, '#1f2419', 2, 8);
      px(ctx, 5, 4, '#18181b', 6, 5);
      px(ctx, 6, 3, '#27272a', 4, 4);
      px(ctx, 7, 5, '#52525b', 2, 2);
      return true;
    }
    case 'pointed_dripstone_down_base':
    case 'pointed_dripstone': {
      px(ctx, 5, 0, '#786256', 6, 6);
      px(ctx, 6, 6, '#8b7365', 4, 5);
      px(ctx, 7, 11, '#a08778', 2, 5);
      return true;
    }
    case 'ladder': {
      // W20-V2: Official 1.21.4 style oak ladder (2px vertical stiles x=2..4, 12..14 + 4 beveled rungs y=1..3, 5..7, 9..11, 13..15)
      ctx.clearRect(0, 0, 16, 16);
      for (const sx of [2, 12]) {
        px(ctx, sx, 0, '#6b4a26', 2, 16);
        px(ctx, sx, 0, '#8d6639', 1, 16);
        for (let y = 0; y < 16; y += 4) px(ctx, sx + 1, y, '#54381b', 1, 2);
      }
      for (const ry of [1, 5, 9, 13]) {
        px(ctx, 1, ry, '#b0844f', 14, 1);
        px(ctx, 1, ry + 1, '#7c572f', 14, 1);
        px(ctx, 2, ry + 2, '#4a3117', 2, 1);
        px(ctx, 12, ry + 2, '#4a3117', 2, 1);
        px(ctx, 4, ry, '#c49860', 3, 1);
        px(ctx, 9, ry, '#c49860', 3, 1);
      }
      return true;
    }
    case 'smooth_stone_slab_side': {
      // W20-V3: Official smooth_stone_slab_side with horizontal midpoint double-slab seam & crisp bevels
      fillGrain(ctx, [160, 160, 160], 5, 108);
      px(ctx, 0, 0, '#727272', 16, 1);
      px(ctx, 0, 1, '#bdbdbd', 16, 1);
      px(ctx, 0, 6, '#878787', 16, 1);
      px(ctx, 0, 7, '#646464', 16, 2);
      px(ctx, 0, 9, '#bdbdbd', 16, 1);
      px(ctx, 0, 14, '#878787', 16, 1);
      px(ctx, 0, 15, '#646464', 16, 1);
      return false;
    }
    case 'cocoa_stage0':
    case 'cocoa_stage1':
    case 'cocoa_stage2': {
      // W20-V5: Mojang UV-aligned cocoa pod pixel art (stem [12..16, 0..4], top/bottom [0..w, 0..w], sides [15-w..15, 4..4+h])
      ctx.clearRect(0, 0, 16, 16);
      const stg = kind === 'cocoa_stage2' ? 2 : (kind === 'cocoa_stage1' ? 1 : 0);
      const w = 4 + stg * 2;
      const h = 5 + stg * 2;
      const baseC = stg === 2 ? '#b4531a' : (stg === 1 ? '#b88628' : '#658c32');
      const ribC  = stg === 2 ? '#7c2d12' : (stg === 1 ? '#855814' : '#42601e');
      const hiC   = stg === 2 ? '#d97736' : (stg === 1 ? '#d9ad42' : '#84ad44');
      // Top/bottom square [0..w, 0..w]
      px(ctx, 0, 0, baseC, w, w);
      px(ctx, 1, 1, hiC, Math.max(1, w - 2), Math.max(1, w - 2));
      px(ctx, Math.floor(w / 2), 0, ribC, 1, w);
      // Side face [15-w..15, 4..4+h]
      const sx = 15 - w;
      px(ctx, sx, 4, baseC, w, h);
      for (let rx = sx + 1; rx < 15; rx += 2) px(ctx, rx, 5, ribC, 1, h - 2);
      px(ctx, sx + 1, 4, hiC, Math.max(1, w - 2), 1);
      px(ctx, sx + 1, 4 + h - 1, ribC, Math.max(1, w - 2), 1);
      // Hanging stem [12..16, 0..4]
      px(ctx, 13, 0, '#4f6b24', 2, 4);
      px(ctx, 12, 0, '#6a8a32', 2, 2);
      return true;
    }
    case 'command_block_front':
    case 'command_block_back':
    case 'command_block_side':
    case 'command_block_conditional':
    case 'repeating_command_block_front':
    case 'repeating_command_block_back':
    case 'repeating_command_block_side':
    case 'repeating_command_block_conditional':
    case 'chain_command_block_front':
    case 'chain_command_block_back':
    case 'chain_command_block_side':
    case 'chain_command_block_conditional': {
      // W20-V5: Impulse (amber), Repeating (violet), Chain (teal) Command Blocks with distinct conditional side chevron!
      const isRep = kind.startsWith('repeating_');
      const isChn = kind.startsWith('chain_');
      const baseRgb = isRep ? [126, 98, 178] : (isChn ? [116, 176, 152] : [196, 132, 92]);
      const rim = isRep ? '#4b3670' : (isChn ? '#3e6e5c' : '#7a4b30');
      const inner = isRep ? '#2d2045' : (isChn ? '#26453a' : '#4a2c1c');
      fillGrain(ctx, baseRgb, 8, hashStr(kind));
      px(ctx, 0, 0, rim, 16, 2); px(ctx, 0, 14, rim, 16, 2);
      px(ctx, 0, 0, rim, 2, 16); px(ctx, 14, 0, rim, 2, 16);
      px(ctx, 2, 2, inner, 12, 12);
      if (kind.endsWith('_front')) {
        // Octagonal dark console with colorful command status lights
        px(ctx, 4, 4, '#24292e', 8, 8);
        px(ctx, 5, 5, '#4ade80', 2, 2); px(ctx, 9, 5, '#f59e0b', 2, 2);
        px(ctx, 5, 9, '#38bdf8', 2, 2); px(ctx, 9, 9, '#f43f5e', 2, 2);
      } else if (kind.endsWith('_back')) {
        px(ctx, 4, 4, '#24292e', 8, 8);
        px(ctx, 6, 6, '#94a3b8', 4, 4);
        px(ctx, 7, 7, '#e2e8f0', 2, 2);
      } else if (kind.endsWith('_conditional')) {
        // Conditional notched-tail chevron pointing UP toward facing direction!
        px(ctx, 7, 3, '#e2e8f0', 2, 2);
        px(ctx, 5, 5, '#cbd5e1', 6, 2);
        px(ctx, 4, 7, '#94a3b8', 8, 2);
        px(ctx, 5, 9, '#e2e8f0', 2, 3);
        px(ctx, 9, 9, '#e2e8f0', 2, 3);
        px(ctx, 7, 8, '#38bdf8', 2, 2);
      } else {
        // Unconditional flat-tail arrow pointing UP toward facing direction
        px(ctx, 7, 3, '#e2e8f0', 2, 2);
        px(ctx, 5, 5, '#cbd5e1', 6, 2);
        px(ctx, 4, 7, '#94a3b8', 8, 2);
        px(ctx, 6, 9, '#cbd5e1', 4, 4);
      }
      return false;
    }
    // --- Multi-face Natural & Functional Minecraft Block Pixel Art ---
    case 'grass_block_top': {
      fillGrain(ctx, [118, 186, 86], 14, 101);
      px(ctx, 2, 3, '#67ab47', 2, 1); px(ctx, 10, 6, '#87ce63', 2, 2);
      px(ctx, 5, 11, '#5e9e40', 3, 1); px(ctx, 12, 12, '#82c85e', 2, 1);
      return false;
    }
    case 'dirt':
    case 'coarse_dirt':
    case 'rooted_dirt': {
      fillGrain(ctx, [134, 96, 67], 13, 102);
      px(ctx, 2, 2, '#694931', 2, 1); px(ctx, 11, 4, '#9d7452', 2, 1);
      px(ctx, 6, 8, '#7a7570', 1, 1); px(ctx, 13, 10, '#694931', 2, 2);
      px(ctx, 3, 13, '#9a6e4c', 2, 1); px(ctx, 9, 13, '#7b746f', 1, 1);
      if (kind === 'rooted_dirt') {
        px(ctx, 4, 3, '#8b6844', 1, 5); px(ctx, 5, 7, '#8b6844', 3, 1);
        px(ctx, 10, 9, '#8b6844', 1, 5);
      }
      return false;
    }
    case 'grass_block_side': {
      // Authentic Minecraft grass block side: earthy pixel dirt with overhanging green grass turf fringe!
      drawTextureToCanvas('dirt', ctx);
      const fringe = [3, 4, 3, 2, 4, 5, 3, 2, 3, 4, 5, 3, 2, 4, 3, 3];
      for (let x = 0; x < 16; x++) {
        const h = fringe[x];
        px(ctx, x, 0, (x % 3 === 0) ? '#84cc60' : '#73ba52', 1, 2);
        if (h > 2) px(ctx, x, 2, (x % 2 === 0) ? '#63a644' : '#58983c', 1, h - 2);
        px(ctx, x, h, '#4f3825', 1, 1);
      }
      return false;
    }
    case 'podzol_side': {
      drawTextureToCanvas('dirt', ctx);
      const fringe = [3, 4, 3, 3, 4, 3, 2, 4, 3, 3, 4, 3, 2, 3, 4, 3];
      for (let x = 0; x < 16; x++) {
        px(ctx, x, 0, '#6a4920', 1, fringe[x]);
        px(ctx, x, 0, '#7c5828', 1, 1);
      }
      return false;
    }
    case 'mycelium_side': {
      drawTextureToCanvas('dirt', ctx);
      const fringe = [3, 4, 2, 3, 4, 3, 3, 2, 4, 3, 3, 4, 2, 3, 4, 3];
      for (let x = 0; x < 16; x++) px(ctx, x, 0, (x % 2 === 0) ? '#7a6c70' : '#6a5d62', 1, fringe[x]);
      return false;
    }
    case 'crimson_nylium_side':
    case 'warped_nylium_side': {
      fillGrain(ctx, [104, 42, 42], 12, 103);
      const isW = kind.startsWith('warped');
      const topC = isW ? '#189e8c' : '#a82228';
      const botC = isW ? '#127a6c' : '#7c181e';
      const fringe = [4, 5, 3, 4, 6, 4, 3, 5, 4, 3, 5, 4, 3, 4, 5, 3];
      for (let x = 0; x < 16; x++) {
        px(ctx, x, 0, topC, 1, 2);
        px(ctx, x, 2, botC, 1, fringe[x] - 2);
      }
      return false;
    }
    case 'farmland':
    case 'farmland_moist': {
      const moist = kind === 'farmland_moist';
      fillGrain(ctx, moist ? [78, 48, 28] : [132, 94, 64], 10, 104);
      const groove = moist ? '#3a2212' : '#6b4930';
      for (const y of [2, 6, 10, 14]) px(ctx, 0, y, groove, 16, 1);
      return false;
    }
    case 'sand':
    case 'red_sand': {
      fillGrain(ctx, kind === 'red_sand' ? [188, 102, 42] : [218, 206, 162], 10, 105);
      return false;
    }
    case 'gravel': {
      fillGrain(ctx, [130, 127, 125], 20, 106);
      return false;
    }
    case 'oak_log':
    case 'spruce_log':
    case 'dark_oak_log':
    case 'birch_log': {
      const isBirch = kind === 'birch_log';
      const base = isBirch ? [216, 214, 206] : kind === 'spruce_log' ? [58, 37, 18] : kind === 'dark_oak_log' ? [62, 44, 24] : [108, 84, 50];
      fillGrain(ctx, base, isBirch ? 7 : 11, hashStr(kind));
      if (isBirch) {
        px(ctx, 2, 2, '#3c3a36', 4, 1); px(ctx, 10, 5, '#4c4944', 5, 2);
        px(ctx, 1, 9, '#383632', 6, 2); px(ctx, 9, 13, '#46433e', 4, 1);
      } else {
        const bark = `rgb(${clampByte(base[0] * 0.65)},${clampByte(base[1] * 0.65)},${clampByte(base[2] * 0.65)})`;
        for (const x of [2, 6, 10, 14]) px(ctx, x, 0, bark, 1, 16);
      }
      return false;
    }
    case 'crafting_table_top': {
      fillGrain(ctx, [160, 118, 68], 7, 107);
      px(ctx, 0, 0, '#6a4822', 16, 2); px(ctx, 0, 14, '#6a4822', 16, 2);
      px(ctx, 0, 0, '#6a4822', 2, 16); px(ctx, 14, 0, '#6a4822', 2, 16);
      for (const p of [5, 10]) { px(ctx, 2, p, '#523418', 12, 1); px(ctx, p, 2, '#523418', 1, 12); }
      return false;
    }
    case 'crafting_table_front':
    case 'crafting_table_side': {
      drawTextureToCanvas('oak_planks', ctx);
      px(ctx, 0, 0, '#6a4822', 16, 2); px(ctx, 0, 0, '#6a4822', 1, 16); px(ctx, 15, 0, '#6a4822', 1, 16);
      px(ctx, 3, 4, '#565a62', 3, 7); px(ctx, 4, 3, '#888c94', 2, 6); // saw blade
      px(ctx, 10, 4, '#4c3420', 2, 8); px(ctx, 9, 4, '#7a7e86', 4, 2); // hammer
      return false;
    }
    case 'bookshelf': {
      drawTextureToCanvas('oak_planks', ctx);
      px(ctx, 0, 2, '#3a2414', 16, 6); px(ctx, 0, 10, '#3a2414', 16, 6);
      const colors = ['#b8322e', '#2d5ca8', '#3c8c42', '#d49a2a', '#7c3ca8', '#c85828', '#2a8a8e'];
      for (let i = 0; i < 7; i++) {
        px(ctx, 1 + i * 2, 3 + (i % 2), colors[i], 2, 5 - (i % 2));
        px(ctx, 1 + i * 2, 10 + ((i + 1) % 2), colors[(i + 3) % 7], 2, 5 - ((i + 1) % 2));
      }
      return false;
    }
    case 'jukebox_top': {
      fillGrain(ctx, [96, 60, 42], 8, 108);
      px(ctx, 0, 0, '#442818', 16, 1); px(ctx, 0, 15, '#442818', 16, 1);
      px(ctx, 0, 0, '#442818', 1, 16); px(ctx, 15, 0, '#442818', 1, 16);
      px(ctx, 5, 7, '#141418', 6, 2); px(ctx, 4, 6, '#362014', 8, 1);
      return false;
    }
    case 'jukebox_side': {
      fillGrain(ctx, [92, 58, 40], 8, 109);
      px(ctx, 0, 0, '#442818', 16, 1); px(ctx, 0, 15, '#442818', 16, 1);
      px(ctx, 0, 0, '#442818', 1, 16); px(ctx, 15, 0, '#442818', 1, 16);
      px(ctx, 2, 2, '#68402a', 12, 12); px(ctx, 3, 3, '#7a4c32', 10, 10);
      return false;
    }
    case 'carved_pumpkin':
    case 'jack_o_lantern': {
      const lit = kind === 'jack_o_lantern';
      fillGrain(ctx, [198, 114, 24], 10, 110);
      for (const x of [3, 8, 12]) px(ctx, x, 0, '#9e5410', 1, 16);
      const face = lit ? '#ffef8a' : '#2a1608';
      px(ctx, 3, 4, face, 3, 3); px(ctx, 10, 4, face, 3, 3);
      px(ctx, 7, 7, face, 2, 2);
      px(ctx, 3, 11, face, 10, 2); px(ctx, 5, 10, face, 2, 1); px(ctx, 9, 10, face, 2, 1);
      return false;
    }
    case 'pumpkin_side': {
      fillGrain(ctx, [198, 114, 24], 10, 111);
      for (const x of [3, 8, 12]) px(ctx, x, 0, '#9e5410', 1, 16);
      return false;
    }
    case 'pumpkin_top': {
      fillGrain(ctx, [192, 110, 22], 10, 112);
      px(ctx, 6, 6, '#586e2e', 4, 4); px(ctx, 7, 7, '#76923e', 2, 2);
      return false;
    }
    case 'iron_block':
    case 'gold_block':
    case 'diamond_block':
    case 'emerald_block': {
      const pal = kind === 'gold_block' ? [[246, 208, 62], '#fff098', '#b88218']
        : kind === 'diamond_block' ? [[98, 222, 214], '#c4fcf8', '#2c8e8a']
        : kind === 'emerald_block' ? [[44, 204, 96], '#98f8b8', '#147a38']
        : [[220, 220, 224], '#f4f4f8', '#9898a2'];
      fillGrain(ctx, pal[0], 5, hashStr(kind));
      px(ctx, 0, 0, pal[2], 16, 1); px(ctx, 0, 15, pal[2], 16, 1);
      px(ctx, 0, 0, pal[2], 1, 16); px(ctx, 15, 0, pal[2], 1, 16);
      px(ctx, 1, 1, pal[1], 14, 1); px(ctx, 1, 1, pal[1], 1, 14);
      px(ctx, 3, 3, pal[1], 3, 1); px(ctx, 3, 3, pal[1], 1, 3);
      return false;
    }
    // --- Real Pixel-Art Minecraft Mob Textures (procedural fallbacks when no Mojang jar/pack loaded) ---
    case 'mob_sheep_wool': {
      fillGrain(ctx, [242, 241, 236], 10, 201);
      for (const [x, y] of [[2, 2], [9, 3], [5, 8], [12, 9], [3, 13], [10, 13]]) {
        px(ctx, x, y, '#d5d3ca', 2, 1);
        px(ctx, x, y - 1, '#ffffff', 2, 1);
      }
      return false;
    }
    case 'mob_sheep_head_wool': {
      fillGrain(ctx, [242, 241, 236], 9, 250);
      px(ctx, 1, 1, '#ffffff', 6, 4); px(ctx, 9, 6, '#e2e2da', 6, 5);
      px(ctx, 2, 12, '#d0d0c8', 12, 3);
      return false;
    }
    case 'mob_sheep_head_side': {
      fillGrain(ctx, [222, 184, 162], 8, 251);
      px(ctx, 0, 0, '#ecece6', 6, 16);
      px(ctx, 6, 0, '#d8d8d0', 2, 12);
      return false;
    }
    case 'mob_sheep_leg_wool': {
      fillGrain(ctx, [238, 238, 232], 9, 252);
      px(ctx, 2, 2, '#ffffff', 5, 5);
      px(ctx, 0, 13, '#c8c8be', 16, 3);
      return false;
    }
    case 'mob_sheep_skin': {
      fillGrain(ctx, [222, 186, 158], 10, 202);
      px(ctx, 2, 3, '#c89e82', 3, 2); px(ctx, 10, 9, '#c89e82', 3, 2);
      return false;
    }
    case 'mob_sheep_leg': {
      fillGrain(ctx, [212, 174, 146], 9, 203);
      px(ctx, 0, 0, '#ecebe4', 16, 4); // wool cuff at top of leg
      px(ctx, 0, 12, '#6c5a4c', 16, 4); // dark hooves at bottom
      px(ctx, 7, 12, '#4a3d33', 2, 4);
      return false;
    }
    case 'mob_sheep_face': {
      // Authentic Minecraft Sheep face: white wool bangs, tan cheeks, wide-set sclera eyes, pink snout!
      fillGrain(ctx, [224, 188, 160], 8, 204);
      px(ctx, 0, 0, '#f0efe9', 16, 4); // fluffy wool forehead
      px(ctx, 0, 4, '#dedcd4', 3, 2); px(ctx, 13, 4, '#dedcd4', 3, 2);
      // Wide-set white sclera + dark pupils (classic derpy Minecraft sheep eyes!)
      px(ctx, 1, 5, '#ffffff', 4, 3); px(ctx, 1, 5, '#1b1d22', 2, 3);
      px(ctx, 11, 5, '#ffffff', 4, 3); px(ctx, 13, 5, '#1b1d22', 2, 3);
      // Rosy pink snout & nostrils
      px(ctx, 3, 10, '#e8a8a4', 10, 5);
      px(ctx, 4, 11, '#f2bdb9', 8, 3);
      px(ctx, 5, 11, '#a86e6c', 2, 1); px(ctx, 9, 11, '#a86e6c', 2, 1);
      px(ctx, 5, 14, '#c28c84', 6, 1);
      return false;
    }
    case 'mob_creeper_skin': {
      fillGrain(ctx, [74, 168, 59], 22, 205);
      for (const [x, y] of [[1, 2], [7, 1], [12, 4], [4, 7], [10, 9], [2, 12], [11, 13]]) {
        px(ctx, x, y, '#9de08a', 2, 2);
      }
      for (const [x, y] of [[4, 3], [11, 2], [2, 8], [8, 11], [13, 12]]) {
        px(ctx, x, y, '#357a28', 2, 2);
      }
      return false;
    }
    case 'mob_creeper_face': {
      drawTextureToCanvas('mob_creeper_skin', ctx);
      px(ctx, 2, 3, '#101412', 4, 4); px(ctx, 10, 3, '#101412', 4, 4);
      px(ctx, 6, 7, '#101412', 4, 4);
      px(ctx, 4, 9, '#101412', 2, 5); px(ctx, 10, 9, '#101412', 2, 5);
      px(ctx, 6, 11, '#101412', 4, 2);
      return false;
    }
    case 'mob_iron_golem_iron': {
      fillGrain(ctx, [212, 208, 200], 10, 206);
      px(ctx, 0, 0, '#9a968c', 16, 1); px(ctx, 0, 15, '#9a968c', 16, 1);
      px(ctx, 3, 5, '#b0aca2', 4, 1); px(ctx, 9, 10, '#c8c4ba', 5, 1);
      return false;
    }
    case 'mob_iron_golem_body': {
      drawTextureToCanvas('mob_iron_golem_iron', ctx);
      // Iconic winding green moss vines across Iron Golem's chest!
      px(ctx, 2, 0, '#4f8234', 3, 12); px(ctx, 3, 2, '#649e44', 2, 8);
      px(ctx, 5, 7, '#4f8234', 4, 3); px(ctx, 11, 4, '#4f8234', 3, 10);
      px(ctx, 12, 6, '#649e44', 2, 6);
      return false;
    }
    case 'mob_iron_golem_face': {
      drawTextureToCanvas('mob_iron_golem_iron', ctx);
      px(ctx, 0, 0, '#4f8234', 5, 3); px(ctx, 1, 3, '#649e44', 2, 2); // mossy forehead corner
      px(ctx, 1, 4, '#8d887e', 14, 2); // heavy furrowed brow
      px(ctx, 2, 6, '#221414', 4, 2); px(ctx, 10, 6, '#221414', 4, 2);
      px(ctx, 3, 6, '#ef4444', 2, 2); px(ctx, 11, 6, '#ef4444', 2, 2); // glowing crimson eyes
      px(ctx, 6, 8, '#bcb8ae', 4, 6); px(ctx, 7, 13, '#8d887e', 2, 1); // nose shading
      return false;
    }
    case 'mob_iron_golem_iron_crack_low':
    case 'mob_iron_golem_iron_crack_medium':
    case 'mob_iron_golem_iron_crack_high':
    case 'mob_iron_golem_body_crack_low':
    case 'mob_iron_golem_body_crack_medium':
    case 'mob_iron_golem_body_crack_high':
    case 'mob_iron_golem_face_crack_low':
    case 'mob_iron_golem_face_crack_medium':
    case 'mob_iron_golem_face_crack_high': {
      const baseKey = kind.replace(/_crack_(low|medium|high)$/, '');
      drawTextureToCanvas(baseKey, ctx);
      const lvl = kind.endsWith('_high') ? 3 : (kind.endsWith('_medium') ? 2 : 1);
      // Crisp dark fracture cracks scaling by vanilla crackiness tier (low / medium / high)
      px(ctx, 3, 2, '#3c3935', 1, 4); px(ctx, 4, 5, '#2b2825', 2, 1); px(ctx, 5, 6, '#3c3935', 1, 3);
      if (lvl >= 2) {
        px(ctx, 10, 3, '#2b2825', 1, 5); px(ctx, 11, 7, '#3c3935', 2, 1); px(ctx, 12, 8, '#2b2825', 1, 4);
        px(ctx, 2, 10, '#3c3935', 3, 1); px(ctx, 4, 11, '#2b2825', 1, 3);
      }
      if (lvl >= 3) {
        px(ctx, 6, 1, '#22201d', 2, 1); px(ctx, 7, 2, '#22201d', 1, 6); px(ctx, 8, 7, '#22201d', 2, 2);
        px(ctx, 9, 9, '#22201d', 1, 5); px(ctx, 1, 6, '#2b2825', 2, 2); px(ctx, 13, 4, '#22201d', 2, 2);
        px(ctx, 6, 12, '#22201d', 4, 1);
      }
      return false;
    }
    case 'mob_zombie_skin':
    case 'mob_zombie_head':
    case 'mob_zombie_arm': {
      fillGrain(ctx, [86, 138, 68], 14, 207);
      return false;
    }
    case 'mob_zombie_face': {
      drawTextureToCanvas('mob_zombie_skin', ctx);
      px(ctx, 0, 0, '#3a5e2c', 16, 4); px(ctx, 0, 4, '#3a5e2c', 2, 2); px(ctx, 14, 4, '#3a5e2c', 2, 2);
      px(ctx, 2, 7, '#141a12', 4, 2); px(ctx, 10, 7, '#141a12', 4, 2);
      px(ctx, 6, 10, '#3d6330', 4, 1);
      px(ctx, 5, 12, '#2d4a23', 6, 2);
      return false;
    }
    case 'mob_zombie_body': {
      fillGrain(ctx, [44, 140, 140], 10, 208);
      px(ctx, 6, 0, '#568a44', 4, 2); // collar
      px(ctx, 2, 11, '#206868', 12, 3);
      return false;
    }
    case 'mob_zombie_pants': {
      fillGrain(ctx, [56, 74, 152], 9, 209);
      px(ctx, 0, 13, '#444650', 16, 3);
      return false;
    }
    case 'mob_skeleton_body':
    case 'mob_skeleton_head':
    case 'mob_skeleton_limb': {
      fillGrain(ctx, [212, 212, 204], 10, 210);
      if (kind === 'mob_skeleton_body') {
        for (const y of [3, 6, 9]) px(ctx, 2, y, '#6e6e68', 12, 1);
        px(ctx, 7, 1, '#84847c', 2, 12);
      }
      return false;
    }
    case 'mob_skeleton_face': {
      fillGrain(ctx, [220, 220, 212], 10, 211);
      px(ctx, 2, 6, '#1c1c1e', 4, 3); px(ctx, 10, 6, '#1c1c1e', 4, 3);
      px(ctx, 7, 9, '#3e3e42', 2, 2);
      px(ctx, 3, 12, '#2c2c30', 10, 2);
      return false;
    }
    case 'mob_wither_skeleton_body':
    case 'mob_wither_skeleton_head':
    case 'mob_wither_skeleton_limb': {
      fillGrain(ctx, [46, 46, 50], 8, 212);
      if (kind === 'mob_wither_skeleton_body') {
        for (const y of [3, 6, 9]) px(ctx, 2, y, '#1c1c20', 12, 1);
      }
      return false;
    }
    case 'mob_wither_skeleton_face': {
      fillGrain(ctx, [54, 54, 60], 9, 213);
      px(ctx, 2, 6, '#101014', 4, 3); px(ctx, 10, 6, '#101014', 4, 3);
      px(ctx, 7, 9, '#1c1c20', 2, 2);
      px(ctx, 3, 12, '#141418', 10, 2);
      return false;
    }
    case 'mob_stray_body':
    case 'mob_stray_head':
    case 'mob_stray_limb': {
      fillGrain(ctx, [130, 146, 158], 10, 214);
      if (kind === 'mob_stray_body') {
        px(ctx, 3, 2, '#d0d8de', 10, 2); px(ctx, 6, 5, '#3b4c5a', 4, 7);
      }
      return false;
    }
    case 'mob_stray_face': {
      fillGrain(ctx, [160, 174, 184], 9, 215);
      px(ctx, 0, 0, '#5a6e7c', 16, 4);
      px(ctx, 2, 6, '#162028', 4, 3); px(ctx, 10, 6, '#162028', 4, 3);
      px(ctx, 3, 7, '#a5f3fc', 2, 1); px(ctx, 11, 7, '#a5f3fc', 2, 1);
      px(ctx, 3, 12, '#3a4650', 10, 2);
      return false;
    }
    case 'mob_spider_body': {
      fillGrain(ctx, [38, 36, 44], 9, 216);
      px(ctx, 2, 4, '#564c5a', 12, 2); px(ctx, 3, 10, '#564c5a', 10, 2);
      return false;
    }
    case 'mob_spider_face': {
      fillGrain(ctx, [36, 34, 42], 8, 217);
      // 8 iconic glowing red Spider eyes!
      px(ctx, 2, 4, '#ef4444', 3, 2); px(ctx, 11, 4, '#ef4444', 3, 2);
      px(ctx, 5, 6, '#dc2626', 2, 2); px(ctx, 9, 6, '#dc2626', 2, 2);
      px(ctx, 1, 8, '#b91c1c', 2, 2); px(ctx, 13, 8, '#b91c1c', 2, 2);
      px(ctx, 4, 11, '#581c1c', 3, 2); px(ctx, 9, 11, '#581c1c', 3, 2);
      return false;
    }
    case 'mob_enderman_body': {
      fillGrain(ctx, [22, 22, 28], 5, 218);
      return false;
    }
    case 'mob_enderman_face': {
      fillGrain(ctx, [22, 22, 28], 5, 219);
      px(ctx, 1, 7, '#f0abfc', 5, 2); px(ctx, 3, 7, '#c026d3', 2, 2);
      px(ctx, 10, 7, '#f0abfc', 5, 2); px(ctx, 11, 7, '#c026d3', 2, 2);
      return false;
    }
    case 'mob_blaze_face': {
      fillGrain(ctx, [242, 178, 34], 16, 220);
      px(ctx, 0, 0, '#9a4612', 16, 3);
      px(ctx, 2, 6, '#fff8c4', 4, 2); px(ctx, 10, 6, '#fff8c4', 4, 2);
      px(ctx, 4, 11, '#a64d14', 8, 2);
      return false;
    }
    case 'mob_blaze_head': {
      fillGrain(ctx, [238, 170, 32], 14, 220);
      px(ctx, 0, 0, '#9a4612', 16, 3);
      return false;
    }
    case 'mob_slime_face': {
      fillGrain(ctx, [112, 198, 86], 12, 221);
      px(ctx, 2, 4, '#244618', 4, 4); px(ctx, 10, 4, '#244618', 4, 4);
      px(ctx, 8, 10, '#244618', 3, 3);
      return false;
    }
    case 'mob_shulker_head': {
      fillGrain(ctx, [232, 220, 190], 9, 222);
      px(ctx, 0, 0, '#c8b88c', 16, 2);
      px(ctx, 2, 6, '#18181b', 3, 3); px(ctx, 11, 6, '#18181b', 3, 3);
      px(ctx, 3, 7, '#ffffff', 1, 1); px(ctx, 12, 7, '#ffffff', 1, 1);
      return false;
    }
    case 'mob_shulker_head_side': {
      fillGrain(ctx, [232, 220, 190], 9, 222);
      px(ctx, 0, 0, '#c8b88c', 16, 2);
      return false;
    }
    case 'mob_villager_face':
    case 'mob_witch_face': {
      const isW = kind === 'mob_witch_face';
      fillGrain(ctx, isW ? [196, 166, 148] : [206, 158, 126], 9, 223);
      px(ctx, 2, 4, isW ? '#3c2a44' : '#583824', 12, 2); // iconic unibrow!
      px(ctx, 2, 6, '#ffffff', 4, 2); px(ctx, 10, 6, '#ffffff', 4, 2);
      px(ctx, 4, 6, isW ? '#7e22ce' : '#16a34a', 2, 2);
      px(ctx, 10, 6, isW ? '#7e22ce' : '#16a34a', 2, 2);
      px(ctx, 6, 8, isW ? '#b6907c' : '#b88262', 4, 6);
      if (isW) px(ctx, 9, 10, '#6b4c3a', 2, 2); // wart
      return false;
    }
    case 'mob_villager_head':
    case 'mob_villager_head_top':
    case 'mob_witch_head': {
      const isW = kind === 'mob_witch_head';
      fillGrain(ctx, isW ? [196, 166, 148] : [206, 158, 126], 9, 223);
      return false;
    }
    case 'mob_villager_robe':
    case 'mob_villager_legs':
    case 'mob_witch_robe': {
      const isW = kind === 'mob_witch_robe';
      fillGrain(ctx, isW ? [72, 38, 104] : [116, 80, 54], 10, 224);
      if (kind !== 'mob_villager_legs') {
        px(ctx, 0, 10, isW ? '#2e1642' : '#4a321e', 16, 2); // belt
        px(ctx, 6, 10, isW ? '#22c55e' : '#eab308', 4, 2); // belt buckle
      }
      return false;
    }
    case 'mob_piglin_head':
    case 'mob_zombified_piglin_head': {
      fillGrain(ctx, kind.startsWith('mob_zombified') ? [176, 146, 128] : [218, 154, 134], 10, 225);
      return false;
    }
    case 'mob_piglin_body': {
      fillGrain(ctx, [118, 72, 46], 10, 253);
      px(ctx, 2, 0, '#d89a86', 12, 3);
      px(ctx, 0, 10, '#4e2e1a', 16, 2);
      px(ctx, 6, 10, '#eab308', 4, 2);
      return false;
    }
    case 'mob_zombified_piglin_body': {
      fillGrain(ctx, [176, 118, 112], 10, 254);
      px(ctx, 0, 0, '#6c9c4e', 7, 10);
      px(ctx, 9, 4, '#dcd8cc', 5, 2); px(ctx, 9, 7, '#dcd8cc', 5, 2);
      px(ctx, 0, 11, '#4a3626', 16, 5);
      return false;
    }
    case 'mob_drowned_head': {
      fillGrain(ctx, [64, 136, 132], 12, 207);
      return false;
    }
    case 'mob_drowned_face': {
      fillGrain(ctx, [64, 136, 132], 12, 255);
      px(ctx, 0, 0, '#2a5856', 16, 3);
      px(ctx, 2, 6, '#38f8e8', 4, 2); px(ctx, 10, 6, '#38f8e8', 4, 2);
      px(ctx, 5, 11, '#1e4240', 6, 3); px(ctx, 6, 12, '#38f8e8', 4, 1);
      return false;
    }
    case 'mob_drowned_skin': {
      fillGrain(ctx, [68, 142, 136], 11, 256);
      px(ctx, 2, 4, '#36746e', 5, 4); px(ctx, 9, 9, '#2e6660', 4, 5);
      return false;
    }
    case 'mob_drowned_body': {
      fillGrain(ctx, [56, 118, 116], 11, 257);
      px(ctx, 2, 2, '#347274', 12, 5);
      px(ctx, 4, 8, '#38f8e8', 2, 3); px(ctx, 10, 8, '#38f8e8', 2, 3);
      px(ctx, 0, 12, '#285254', 16, 4);
      return false;
    }
    case 'mob_drowned_pants': {
      fillGrain(ctx, [46, 84, 92], 10, 258);
      px(ctx, 2, 3, '#2d5860', 5, 6); px(ctx, 9, 8, '#387072', 5, 5);
      return false;
    }
    case 'mob_piglin_face':
    case 'mob_zombified_piglin_face': {
      const isZ = kind.startsWith('mob_zombified');
      fillGrain(ctx, [218, 154, 134], 10, 225);
      if (isZ) {
        px(ctx, 8, 0, '#6c9c4e', 8, 10); // zombified half-green face + exposed bone
        px(ctx, 10, 2, '#e2e0d4', 4, 4);
      }
      px(ctx, 2, 5, '#ffffff', 3, 2); px(ctx, 3, 5, '#18181b', 2, 2);
      px(ctx, 11, 5, '#ffffff', 3, 2); px(ctx, 11, 5, '#18181b', 2, 2);
      px(ctx, 4, 8, '#e8a898', 8, 5);
      px(ctx, 5, 9, '#5e2c26', 2, 2); px(ctx, 9, 9, '#5e2c26', 2, 2);
      px(ctx, 3, 12, '#f8f8f4', 2, 3); px(ctx, 11, 12, '#f8f8f4', 2, 3); // tusks
      return false;
    }
    case 'mob_cow_hide': {
      fillGrain(ctx, [86, 62, 46], 10, 226);
      px(ctx, 2, 2, '#dbd9d2', 5, 4); px(ctx, 10, 8, '#dbd9d2', 5, 5);
      px(ctx, 1, 11, '#c8c5bc', 4, 4);
      return false;
    }
    case 'mob_cow_face': {
      fillGrain(ctx, [86, 62, 46], 10, 227);
      px(ctx, 4, 1, '#dcdad2', 8, 3);
      px(ctx, 1, 5, '#ffffff', 3, 2); px(ctx, 2, 5, '#18181b', 2, 2);
      px(ctx, 12, 5, '#ffffff', 3, 2); px(ctx, 12, 5, '#18181b', 2, 2);
      px(ctx, 3, 9, '#b8b0a8', 10, 6);
      px(ctx, 5, 10, '#3a3430', 2, 2); px(ctx, 9, 10, '#3a3430', 2, 2);
      return false;
    }
    case 'mob_mooshroom_red_hide': {
      fillGrain(ctx, [160, 16, 16], 10, 2271);
      px(ctx, 2, 2, '#e6e2dc', 5, 4); px(ctx, 10, 8, '#e6e2dc', 5, 5);
      px(ctx, 1, 11, '#d6d2cc', 4, 4);
      return false;
    }
    case 'mob_mooshroom_red_face': {
      fillGrain(ctx, [160, 16, 16], 10, 2272);
      px(ctx, 4, 1, '#e6e2dc', 8, 3);
      px(ctx, 1, 5, '#18181b', 3, 2);
      px(ctx, 12, 5, '#18181b', 3, 2);
      px(ctx, 3, 9, '#c89b96', 10, 6);
      px(ctx, 5, 10, '#462220', 2, 2); px(ctx, 9, 10, '#462220', 2, 2);
      return false;
    }
    case 'mob_mooshroom_brown_hide': {
      fillGrain(ctx, [111, 75, 50], 10, 2273);
      px(ctx, 2, 2, '#c8b8a4', 5, 4); px(ctx, 10, 8, '#c8b8a4', 5, 5);
      px(ctx, 1, 11, '#b6a48e', 4, 4);
      return false;
    }
    case 'mob_mooshroom_brown_face': {
      fillGrain(ctx, [111, 75, 50], 10, 2274);
      px(ctx, 4, 1, '#c8b8a4', 8, 3);
      px(ctx, 1, 5, '#18181b', 3, 2);
      px(ctx, 12, 5, '#18181b', 3, 2);
      px(ctx, 3, 9, '#a68d78', 10, 6);
      px(ctx, 5, 10, '#3a2c22', 2, 2); px(ctx, 9, 10, '#3a2c22', 2, 2);
      return false;
    }
    case 'mob_pig_skin': {
      fillGrain(ctx, [238, 162, 174], 9, 228);
      return false;
    }
    case 'mob_pig_face': {
      fillGrain(ctx, [238, 162, 174], 9, 229);
      px(ctx, 1, 5, '#ffffff', 4, 2); px(ctx, 1, 5, '#1c181a', 2, 2);
      px(ctx, 11, 5, '#ffffff', 4, 2); px(ctx, 13, 5, '#1c181a', 2, 2);
      px(ctx, 4, 8, '#f4b6c0', 8, 5);
      px(ctx, 5, 9, '#8c4452', 2, 2); px(ctx, 9, 9, '#8c4452', 2, 2);
      return false;
    }
    case 'mob_pig_snout': {
      fillGrain(ctx, [242, 172, 184], 7, 229);
      px(ctx, 0, 0, '#c87c8a', 16, 2); px(ctx, 0, 14, '#c87c8a', 16, 2);
      px(ctx, 3, 5, '#6e3440', 3, 6); px(ctx, 10, 5, '#6e3440', 3, 6);
      return false;
    }
    case 'mob_chicken_feather': {
      fillGrain(ctx, [242, 242, 238], 8, 230);
      return false;
    }
    case 'mob_chicken_face': {
      fillGrain(ctx, [244, 244, 240], 7, 231);
      px(ctx, 2, 4, '#18181b', 3, 3); px(ctx, 11, 4, '#18181b', 3, 3);
      px(ctx, 4, 8, '#e8a825', 8, 3); px(ctx, 6, 11, '#d92626', 4, 3);
      return false;
    }
    case 'mob_cat_fur': {
      fillGrain(ctx, [218, 162, 92], 10, 232);
      for (const y of [2, 7, 12]) px(ctx, 0, y, '#9c6228', 16, 2);
      return false;
    }
    case 'mob_cat_face': {
      fillGrain(ctx, [224, 170, 102], 9, 233);
      px(ctx, 5, 0, '#9c6228', 6, 3);
      px(ctx, 2, 5, '#22c55e', 4, 3); px(ctx, 4, 5, '#14532d', 1, 3);
      px(ctx, 10, 5, '#22c55e', 4, 3); px(ctx, 11, 5, '#14532d', 1, 3);
      px(ctx, 4, 9, '#f8f0e4', 8, 5);
      px(ctx, 7, 9, '#ec4899', 2, 2);
      return false;
    }
    case 'mob_copper_golem_body': {
      fillGrain(ctx, [202, 112, 68], 10, 234);
      px(ctx, 0, 0, '#7c3c22', 16, 1); px(ctx, 0, 15, '#7c3c22', 16, 1);
      px(ctx, 2, 2, '#56a890', 4, 3); px(ctx, 11, 9, '#56a890', 3, 4); // oxidized patina
      px(ctx, 6, 6, '#e28f5e', 4, 4);
      return false;
    }
    case 'mob_copper_golem_face': {
      drawTextureToCanvas('mob_copper_golem_body', ctx);
      px(ctx, 2, 5, '#134e4a', 4, 3); px(ctx, 10, 5, '#134e4a', 4, 3);
      px(ctx, 3, 6, '#34d399', 2, 2); px(ctx, 11, 6, '#34d399', 2, 2);
      px(ctx, 6, 9, '#9a4e2c', 4, 5);
      return false;
    }
    case 'mob_allay_face': {
      fillGrain(ctx, [110, 236, 224], 10, 235);
      px(ctx, 3, 6, '#0f172a', 3, 5); px(ctx, 10, 6, '#0f172a', 3, 5);
      px(ctx, 4, 7, '#67e8f9', 1, 2); px(ctx, 11, 7, '#67e8f9', 1, 2);
      return false;
    }
    case 'mob_allay_head': {
      fillGrain(ctx, [104, 228, 220], 9, 235);
      return false;
    }
    case 'mob_allay_body': {
      fillGrain(ctx, [64, 206, 224], 10, 236);
      px(ctx, 0, 0, '#22b8cf', 16, 2);
      px(ctx, 3, 4, '#a5f3fc', 10, 6);
      px(ctx, 5, 11, '#1594b0', 6, 5);
      return false;
    }
    case 'mob_iron_golem_nose': {
      fillGrain(ctx, [202, 198, 190], 8, 229);
      px(ctx, 0, 0, '#8d877e', 16, 1); px(ctx, 0, 15, '#7c766d', 16, 1);
      px(ctx, 3, 4, '#c6bfb2', 10, 8);
      return false;
    }
    case 'mob_frog_cold_face': {
      fillGrain(ctx, [76, 138, 62], 10, 249);
      px(ctx, 2, 2, '#18181b', 3, 3); px(ctx, 11, 2, '#18181b', 3, 3);
      px(ctx, 3, 2, '#bef264', 1, 1); px(ctx, 12, 2, '#bef264', 1, 1);
      px(ctx, 2, 10, '#d9f2cc', 12, 5);
      return false;
    }
    case 'mob_frog_cold_body': {
      fillGrain(ctx, [72, 132, 58], 10, 250);
      px(ctx, 3, 3, '#3f7836', 3, 2); px(ctx, 10, 5, '#3f7836', 3, 2);
      px(ctx, 0, 12, '#d4ecc6', 16, 4);
      return false;
    }
    case 'mob_frog_warm_face': {
      fillGrain(ctx, [226, 224, 218], 8, 251);
      px(ctx, 2, 2, '#18181b', 3, 3); px(ctx, 11, 2, '#18181b', 3, 3);
      px(ctx, 3, 2, '#fde68a', 1, 1); px(ctx, 12, 2, '#fde68a', 1, 1);
      px(ctx, 2, 10, '#f5f2ea', 12, 5);
      return false;
    }
    case 'mob_frog_warm_body': {
      fillGrain(ctx, [218, 214, 206], 8, 252);
      px(ctx, 3, 3, '#b8b2a6', 3, 2); px(ctx, 10, 5, '#b8b2a6', 3, 2);
      px(ctx, 0, 12, '#edeae2', 16, 4);
      return false;
    }
    case 'mob_bogged_body':
    case 'mob_bogged_head':
    case 'mob_bogged_limb': {
      fillGrain(ctx, [166, 178, 152], 11, 253);
      px(ctx, 2, 2, '#5c7c40', 4, 3); px(ctx, 10, 8, '#4a6832', 4, 4);
      if (kind === 'mob_bogged_body') {
        px(ctx, 2, 3, '#3b4a2e', 12, 2);
        px(ctx, 2, 7, '#3b4a2e', 12, 2);
        px(ctx, 2, 11, '#3b4a2e', 12, 2);
      }
      return false;
    }
    case 'mob_bogged_face': {
      fillGrain(ctx, [168, 180, 154], 10, 254);
      px(ctx, 1, 1, '#58783c', 5, 3); px(ctx, 11, 0, '#4a6832', 4, 3);
      px(ctx, 2, 6, '#14221e', 4, 3); px(ctx, 10, 6, '#14221e', 4, 3);
      px(ctx, 3, 7, '#67e8f9', 2, 1); px(ctx, 11, 7, '#67e8f9', 2, 1);
      px(ctx, 6, 9, '#2a382c', 4, 2);
      px(ctx, 3, 12, '#1f2b22', 10, 2);
      return false;
    }
    case 'mob_creaking_bark': {
      fillGrain(ctx, [98, 95, 92], 13, 255, 5);
      px(ctx, 2, 0, '#5a5652', 2, 16); px(ctx, 8, 0, '#4a4744', 2, 16); px(ctx, 13, 0, '#6c6864', 2, 16);
      px(ctx, 4, 4, '#363331', 1, 8); px(ctx, 11, 2, '#363331', 1, 10);
      return false;
    }
    case 'mob_creaking_body': {
      drawTextureToCanvas('mob_creaking_bark', ctx);
      px(ctx, 6, 4, '#3a1a08', 4, 8);
      px(ctx, 7, 5, '#ff7b1c', 2, 6);
      px(ctx, 7, 7, '#fde047', 2, 2);
      return false;
    }
    case 'mob_creaking_face': {
      drawTextureToCanvas('mob_creaking_bark', ctx);
      px(ctx, 2, 3, '#2c2826', 12, 10);
      px(ctx, 3, 5, '#ff7b1c', 3, 2);
      px(ctx, 10, 4, '#ff7b1c', 3, 2);
      px(ctx, 7, 9, '#ff7b1c', 3, 2);
      px(ctx, 4, 5, '#fde047', 1, 1);
      px(ctx, 11, 4, '#fde047', 1, 1);
      px(ctx, 8, 9, '#fde047', 1, 1);
      return false;
    }
    case 'creaking_heart':
    case 'creaking_heart_dormant':
    case 'creaking_heart_awake': {
      fillGrain(ctx, [94, 88, 84], 11, 271, 4);
      px(ctx, 2, 0, '#5a534f', 2, 16); px(ctx, 12, 0, '#5a534f', 2, 16);
      const isAwake = kind === 'creaking_heart_awake';
      const isDormant = kind === 'creaking_heart_dormant';
      px(ctx, 5, 2, '#3a3432', 6, 12);
      px(ctx, 6, 3, isAwake ? '#ff7b1c' : (isDormant ? '#7c4324' : '#4a4340'), 4, 10);
      if (isAwake) {
        px(ctx, 7, 5, '#fde047', 2, 6);
      }
      return false;
    }
    case 'creaking_heart_top':
    case 'creaking_heart_top_dormant':
    case 'creaking_heart_top_awake': {
      fillGrain(ctx, [104, 98, 94], 10, 272);
      px(ctx, 2, 2, '#625a55', 12, 12);
      const isAwake = kind === 'creaking_heart_top_awake';
      const isDormant = kind === 'creaking_heart_top_dormant';
      px(ctx, 4, 4, isAwake ? '#ea580c' : (isDormant ? '#6e3c20' : '#48413e'), 8, 8);
      if (isAwake) px(ctx, 6, 6, '#facc15', 4, 4);
      return false;
    }
    case 'pale_hanging_moss':
    case 'pale_hanging_moss_tip': {
      ctx.clearRect(0, 0, 16, 16);
      const tip = kind === 'pale_hanging_moss_tip';
      px(ctx, 3, 0, '#858d83', 2, tip ? 10 : 16);
      px(ctx, 7, 0, '#99a196', 3, tip ? 13 : 16);
      px(ctx, 11, 0, '#788076', 2, tip ? 9 : 16);
      px(ctx, 5, 2, '#6d756b', 2, tip ? 8 : 14);
      px(ctx, 10, 1, '#a5ada2', 1, tip ? 11 : 15);
      return true;
    }
    case 'open_eyeblossom':
    case 'closed_eyeblossom': {
      ctx.clearRect(0, 0, 16, 16);
      const open = kind === 'open_eyeblossom';
      px(ctx, 7, 7, '#5c6659', 2, 9);
      px(ctx, 5, 11, '#6f796c', 2, 2); px(ctx, 9, 10, '#6f796c', 2, 2);
      px(ctx, 5, 3, '#8b8387', 6, 5);
      px(ctx, 6, 2, '#a39ba0', 4, 1);
      if (open) {
        px(ctx, 6, 4, '#ff8c1a', 4, 3);
        px(ctx, 7, 5, '#fef08a', 2, 1);
      } else {
        px(ctx, 7, 4, '#4e464b', 2, 3);
      }
      return true;
    }
    case 'mob_snow_golem_face': {
      fillGrain(ctx, [238, 246, 248], 5, 273);
      px(ctx, 3, 5, '#1e2024', 2, 2); px(ctx, 11, 5, '#1e2024', 2, 2);
      px(ctx, 4, 11, '#22262b', 2, 2); px(ctx, 6, 12, '#22262b', 4, 2); px(ctx, 10, 11, '#22262b', 2, 2);
      return false;
    }
    case 'mob_wither_head': {
      fillGrain(ctx, [36, 36, 40], 7, 274);
      px(ctx, 0, 12, '#26262a', 16, 4);
      return false;
    }
    case 'mob_wither_face': {
      fillGrain(ctx, [38, 38, 42], 7, 275);
      px(ctx, 2, 5, '#d8e4f0', 4, 3); px(ctx, 10, 5, '#d8e4f0', 4, 3);
      px(ctx, 3, 6, '#141418', 2, 1); px(ctx, 11, 6, '#141418', 2, 1);
      px(ctx, 4, 11, '#1c1c20', 8, 3);
      px(ctx, 5, 11, '#787882', 1, 2); px(ctx, 8, 11, '#787882', 1, 2); px(ctx, 10, 11, '#787882', 1, 2);
      return false;
    }
    case 'mob_wither_body': {
      fillGrain(ctx, [34, 34, 38], 6, 276);
      px(ctx, 2, 3, '#585862', 12, 2);
      px(ctx, 2, 7, '#585862', 12, 2);
      px(ctx, 2, 11, '#585862', 12, 2);
      return false;
    }
    case 'mob_wither_armor': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 0, 2, 'rgba(96, 165, 250, 0.55)', 16, 2);
      px(ctx, 0, 8, 'rgba(147, 197, 253, 0.60)', 16, 2);
      px(ctx, 3, 0, 'rgba(56, 189, 248, 0.50)', 2, 16);
      px(ctx, 11, 0, 'rgba(56, 189, 248, 0.50)', 2, 16);
      return true;
    }
    case 'mob_ravager_body': {
      fillGrain(ctx, [72, 76, 82], 9, 277);
      px(ctx, 0, 0, '#50545a', 16, 3);
      px(ctx, 3, 5, '#8a7662', 10, 6);
      return false;
    }
    case 'mob_ravager_armor': {
      fillGrain(ctx, [112, 116, 122], 8, 278);
      px(ctx, 0, 0, '#4a4e54', 16, 2); px(ctx, 0, 14, '#4a4e54', 16, 2);
      px(ctx, 2, 4, '#d0d4da', 12, 2);
      return false;
    }
    case 'mob_ravager_face': {
      fillGrain(ctx, [82, 86, 92], 8, 279);
      px(ctx, 1, 2, '#2d3138', 14, 3);
      px(ctx, 2, 5, '#dcfce7', 4, 2); px(ctx, 10, 5, '#dcfce7', 4, 2);
      px(ctx, 3, 5, '#166534', 2, 2); px(ctx, 11, 5, '#166534', 2, 2);
      px(ctx, 6, 8, '#585c64', 4, 5);
      px(ctx, 2, 13, '#383c42', 12, 2);
      return false;
    }
    case 'mob_vex_head':
    case 'mob_vex_body': {
      fillGrain(ctx, [126, 152, 176], 9, 280);
      px(ctx, 0, 0, '#5e768e', 16, 2);
      return false;
    }
    case 'mob_vex_face': {
      fillGrain(ctx, [138, 164, 188], 9, 281);
      px(ctx, 2, 5, '#1e293b', 4, 3); px(ctx, 10, 5, '#1e293b', 4, 3);
      px(ctx, 3, 6, '#e0f2fe', 2, 1); px(ctx, 11, 6, '#e0f2fe', 2, 1);
      px(ctx, 5, 11, '#334155', 6, 2);
      return false;
    }
    case 'mob_vex_charging_body': {
      fillGrain(ctx, [142, 74, 82], 10, 282);
      px(ctx, 2, 3, '#dc2626', 12, 4);
      return false;
    }
    case 'mob_vex_charging_face': {
      fillGrain(ctx, [148, 84, 92], 10, 283);
      px(ctx, 2, 5, '#450a0a', 4, 3); px(ctx, 10, 5, '#450a0a', 4, 3);
      px(ctx, 3, 6, '#fca5a5', 2, 1); px(ctx, 11, 6, '#fca5a5', 2, 1);
      px(ctx, 4, 10, '#ef4444', 8, 3);
      return false;
    }
    case 'mob_zombie_villager_head': {
      fillGrain(ctx, [86, 124, 68], 9, 284);
      return false;
    }
    case 'mob_zombie_villager_face': {
      fillGrain(ctx, [86, 124, 68], 9, 285);
      px(ctx, 2, 4, '#2f4a24', 12, 2);
      px(ctx, 3, 6, '#dc2626', 3, 2); px(ctx, 10, 6, '#dc2626', 3, 2);
      px(ctx, 6, 8, '#5f8a4a', 4, 5);
      return false;
    }
    case 'mob_zombie_villager_robe':
    case 'mob_zombie_villager_legs': {
      fillGrain(ctx, [106, 78, 56], 10, 286);
      px(ctx, 2, 4, '#567844', 4, 4);
      px(ctx, 9, 8, '#4a3424', 5, 5);
      return false;
    }
    case 'mob_zoglin_body': {
      fillGrain(ctx, [150, 128, 124], 12, 256);
      px(ctx, 2, 3, '#6b8e4e', 5, 5); px(ctx, 10, 7, '#587840', 5, 6);
      px(ctx, 5, 10, '#d6d2c4', 4, 3);
      return false;
    }
    case 'mob_zoglin_face': {
      fillGrain(ctx, [164, 134, 126], 11, 257);
      px(ctx, 0, 0, '#628448', 8, 10);
      px(ctx, 9, 2, '#dad6c8', 6, 7);
      px(ctx, 2, 5, '#f8fafc', 3, 2); px(ctx, 11, 5, '#1e1b18', 3, 2);
      px(ctx, 4, 11, '#7a3c3c', 8, 4);
      return false;
    }
    case 'mob_husk_head':
    case 'mob_husk_arm': {
      fillGrain(ctx, [142, 124, 96], 10, 258);
      px(ctx, 2, 3, '#b8a074', 5, 4);
      return false;
    }
    case 'mob_husk_face': {
      fillGrain(ctx, [142, 124, 96], 10, 259);
      px(ctx, 0, 0, '#78664a', 16, 3);
      px(ctx, 2, 6, '#1f1a14', 4, 2); px(ctx, 10, 6, '#1f1a14', 4, 2);
      px(ctx, 5, 10, '#5a4a34', 6, 3);
      return false;
    }
    case 'mob_husk_body': {
      fillGrain(ctx, [162, 144, 108], 10, 260);
      px(ctx, 0, 4, '#9c865e', 16, 2); px(ctx, 0, 10, '#7e6a48', 16, 3);
      return false;
    }
    case 'mob_husk_pants': {
      fillGrain(ctx, [112, 98, 74], 9, 261);
      return false;
    }
    case 'mob_phantom_body':
    case 'mob_phantom_wing': {
      fillGrain(ctx, [58, 74, 128], 11, 262);
      px(ctx, 0, 0, '#2c3a6e', 16, 2);
      px(ctx, 3, 5, '#b8c4d8', 10, 2); px(ctx, 4, 9, '#9aa8c0', 8, 2);
      return false;
    }
    case 'mob_phantom_face': {
      fillGrain(ctx, [56, 72, 126], 10, 263);
      px(ctx, 2, 5, '#111827', 4, 3); px(ctx, 10, 5, '#111827', 4, 3);
      px(ctx, 3, 6, '#22ff66', 2, 2); px(ctx, 11, 6, '#22ff66', 2, 2);
      px(ctx, 4, 11, '#d8e0ec', 8, 2);
      return false;
    }
    case 'mob_pillager_head':
    case 'mob_evoker_head':
    case 'mob_vindicator_head': {
      fillGrain(ctx, [146, 152, 154], 8, 264);
      px(ctx, 0, 0, '#3e4246', 16, 3);
      return false;
    }
    case 'mob_pillager_face':
    case 'mob_evoker_face':
    case 'mob_vindicator_face': {
      fillGrain(ctx, [148, 154, 156], 8, 265);
      px(ctx, 1, 4, '#2d3136', 14, 2);
      px(ctx, 2, 6, '#f8fafc', 4, 2); px(ctx, 4, 6, kind === 'mob_evoker_face' ? '#16a34a' : '#1e3a5f', 2, 2);
      px(ctx, 10, 6, '#f8fafc', 4, 2); px(ctx, 10, 6, kind === 'mob_evoker_face' ? '#16a34a' : '#1e3a5f', 2, 2);
      px(ctx, 6, 8, '#7a8084', 4, 5);
      return false;
    }
    case 'mob_pillager_robe': {
      fillGrain(ctx, [82, 42, 48], 10, 266);
      px(ctx, 0, 0, '#3e3a3e', 16, 3);
      px(ctx, 6, 3, '#a48a64', 4, 13);
      return false;
    }
    case 'mob_evoker_robe': {
      fillGrain(ctx, [36, 38, 44], 8, 267);
      px(ctx, 0, 0, '#e0b034', 16, 2);
      px(ctx, 6, 2, '#d4a024', 4, 14);
      px(ctx, 0, 14, '#e0b034', 16, 2);
      return false;
    }
    case 'mob_vindicator_robe': {
      fillGrain(ctx, [58, 74, 84], 9, 268);
      px(ctx, 0, 0, '#2c343a', 16, 3);
      px(ctx, 6, 3, '#464e56', 4, 13);
      return false;
    }
    case 'mob_snow_golem_body': {
      fillGrain(ctx, [240, 246, 252], 6, 236);
      px(ctx, 7, 4, '#26262a', 2, 2); px(ctx, 7, 10, '#26262a', 2, 2); // coal buttons
      return false;
    }
    case 'mob_bee_face':
    case 'mob_bee_nectar_face':
    case 'mob_bee_angry_face':
    case 'mob_bee_angry_nectar_face': {
      const angry = kind.includes('angry');
      const nectar = kind.includes('nectar');
      fillGrain(ctx, [244, 198, 46], 10, 237);
      px(ctx, 1, 4, '#18181b', 4, 6); px(ctx, 11, 4, '#18181b', 4, 6);
      px(ctx, 2, 5, angry ? '#ef4444' : '#38bdf8', 2, 2);
      px(ctx, 12, 5, angry ? '#ef4444' : '#38bdf8', 2, 2);
      if (nectar) {
        px(ctx, 5, 11, '#fef08a', 6, 3);
        px(ctx, 3, 12, '#fde047', 2, 2); px(ctx, 11, 12, '#fde047', 2, 2);
      }
      return false;
    }
    case 'mob_bee_body':
    case 'mob_bee_nectar_body':
    case 'mob_bee_angry_body':
    case 'mob_bee_angry_nectar_body': {
      const nectar = kind.includes('nectar');
      fillGrain(ctx, [244, 198, 46], 10, 238);
      px(ctx, 0, 4, '#2c2218', 16, 3); px(ctx, 0, 10, '#2c2218', 16, 3);
      if (nectar) {
        px(ctx, 2, 1, '#fef9c3', 3, 2); px(ctx, 10, 2, '#fef08a', 3, 2);
        px(ctx, 4, 8, '#fef08a', 3, 2); px(ctx, 11, 13, '#fef9c3', 3, 2);
      }
      return false;
    }
    case 'mob_bee_side':
    case 'mob_bee_nectar_side':
    case 'mob_bee_angry_side':
    case 'mob_bee_angry_nectar_side': {
      const nectar = kind.includes('nectar');
      fillGrain(ctx, [244, 198, 46], 10, 259);
      px(ctx, 4, 0, '#2c2218', 3, 16); px(ctx, 10, 0, '#2c2218', 3, 16);
      px(ctx, 0, 13, '#523c1a', 16, 3);
      if (nectar) {
        px(ctx, 1, 9, '#fef08a', 3, 3); px(ctx, 7, 10, '#fef9c3', 3, 2); px(ctx, 13, 8, '#fef08a', 2, 3);
      }
      return false;
    }
    case 'mob_frog_face': {
      fillGrain(ctx, [206, 138, 64], 10, 239);
      px(ctx, 2, 2, '#18181b', 3, 3); px(ctx, 11, 2, '#18181b', 3, 3);
      px(ctx, 3, 2, '#fef08a', 1, 1); px(ctx, 12, 2, '#fef08a', 1, 1);
      px(ctx, 2, 10, '#f4dfc2', 12, 5);
      return false;
    }
    case 'mob_frog_body': {
      fillGrain(ctx, [202, 132, 58], 10, 260);
      px(ctx, 3, 3, '#a8682c', 3, 2); px(ctx, 10, 5, '#a8682c', 3, 2);
      px(ctx, 0, 12, '#f2dcc0', 16, 4);
      return false;
    }
    case 'mob_magma_cube_face': {
      fillGrain(ctx, [46, 24, 24], 9, 240);
      px(ctx, 2, 5, '#f97316', 4, 3); px(ctx, 10, 5, '#f97316', 4, 3);
      px(ctx, 3, 6, '#fef08a', 2, 1); px(ctx, 11, 6, '#fef08a', 2, 1);
      px(ctx, 0, 12, '#ea580c', 16, 2);
      return false;
    }
    case 'mob_magma_cube_body': {
      fillGrain(ctx, [44, 22, 22], 9, 261);
      px(ctx, 2, 4, '#c2410c', 4, 2); px(ctx, 9, 10, '#ea580c', 5, 2);
      px(ctx, 0, 14, '#7c2d12', 16, 2);
      return false;
    }
    case 'mob_magma_cube_core': {
      fillGrain(ctx, [234, 88, 12], 12, 262);
      px(ctx, 2, 2, '#f97316', 12, 12);
      px(ctx, 4, 4, '#facc15', 8, 8);
      px(ctx, 6, 6, '#fef08a', 4, 4);
      return false;
    }
    case 'mob_breeze_face': {
      fillGrain(ctx, [176, 168, 224], 10, 241);
      px(ctx, 1, 4, '#6d62a8', 14, 3); // swirling wind brow
      px(ctx, 2, 7, '#fef08a', 4, 3); px(ctx, 10, 7, '#fef08a', 4, 3);
      return false;
    }
    case 'mob_breeze_head': {
      fillGrain(ctx, [170, 162, 220], 10, 241);
      px(ctx, 0, 3, '#7b70b6', 16, 2);
      return false;
    }
    case 'mob_guardian_face': {
      fillGrain(ctx, [94, 152, 138], 12, 242);
      px(ctx, 4, 4, '#f8fafc', 8, 8); px(ctx, 6, 6, '#dc2626', 4, 4); px(ctx, 7, 7, '#18181b', 2, 2);
      return false;
    }
    case 'mob_guardian_body': {
      fillGrain(ctx, [90, 148, 134], 12, 242);
      px(ctx, 2, 2, '#629e90', 4, 4); px(ctx, 10, 10, '#629e90', 4, 4);
      return false;
    }
    case 'mob_elder_guardian_face': {
      fillGrain(ctx, [202, 198, 184], 10, 243);
      px(ctx, 0, 0, '#9a9688', 16, 2); px(ctx, 0, 14, '#9a9688', 16, 2);
      px(ctx, 4, 4, '#f8fafc', 8, 8); px(ctx, 6, 6, '#4c4c7a', 4, 4); px(ctx, 7, 7, '#18181b', 2, 2);
      return false;
    }
    case 'mob_elder_guardian_body': {
      fillGrain(ctx, [196, 192, 178], 10, 243);
      px(ctx, 2, 2, '#7c8294', 4, 4); px(ctx, 10, 10, '#7c8294', 4, 4);
      px(ctx, 10, 2, '#64748b', 3, 3); px(ctx, 2, 10, '#64748b', 3, 3);
      return false;
    }
    case 'mob_piglin_brute_head': {
      fillGrain(ctx, [224, 152, 126], 10, 246);
      px(ctx, 2, 2, '#8b4a3a', 12, 2);
      return false;
    }
    case 'mob_piglin_brute_face': {
      fillGrain(ctx, [224, 152, 126], 10, 246);
      px(ctx, 1, 3, '#3b241e', 14, 2); // stern dark scar/brow
      px(ctx, 2, 6, '#ffffff', 3, 2); px(ctx, 3, 6, '#231814', 2, 2);
      px(ctx, 11, 6, '#ffffff', 3, 2); px(ctx, 11, 6, '#231814', 2, 2);
      px(ctx, 5, 9, '#d68268', 6, 5); px(ctx, 6, 11, '#5a2b20', 1, 2); px(ctx, 9, 11, '#5a2b20', 1, 2);
      return false;
    }
    case 'mob_piglin_brute_body': {
      fillGrain(ctx, [36, 32, 34], 8, 247); // black brute tunic
      px(ctx, 0, 1, '#eab308', 16, 2); // gold shoulder trim
      px(ctx, 6, 3, '#facc15', 4, 10); // vertical gold buckle sash
      px(ctx, 0, 10, '#ca8a04', 16, 2); // golden belt
      px(ctx, 6, 10, '#fef08a', 4, 2);
      return false;
    }
    case 'mob_fox_fur':
    case 'mob_snow_fox_fur': {
      const snow = kind.startsWith('mob_snow_');
      fillGrain(ctx, snow ? [232, 238, 244] : [214, 112, 36], 10, snow ? 248 : 249);
      px(ctx, 0, 12, snow ? '#eef4f8' : '#f3ebe1', 16, 4);
      return false;
    }
    case 'mob_fox_tail':
    case 'mob_snow_fox_tail': {
      const snow = kind.startsWith('mob_snow_');
      fillGrain(ctx, snow ? [226, 234, 242] : [214, 112, 36], 10, snow ? 250 : 251);
      px(ctx, 0, 10, '#f8fafc', 16, 6); // crisp white tail tip
      return false;
    }
    case 'mob_fox_face':
    case 'mob_snow_fox_face': {
      const snow = kind.startsWith('mob_snow_');
      fillGrain(ctx, snow ? [232, 238, 244] : [216, 114, 38], 8, snow ? 252 : 253);
      px(ctx, 0, 10, '#f5f2ec', 16, 6);
      px(ctx, 2, 6, '#f8fafc', 3, 2); px(ctx, 3, 6, '#1c1917', 2, 2);
      px(ctx, 11, 6, '#f8fafc', 3, 2); px(ctx, 11, 6, '#1c1917', 2, 2);
      px(ctx, 6, 11, '#262220', 4, 3);
      return false;
    }
    case 'mob_turtle_skin': {
      fillGrain(ctx, [72, 138, 70], 10, 254);
      px(ctx, 2, 3, '#58a856', 4, 3); px(ctx, 10, 10, '#58a856', 4, 3);
      return false;
    }
    case 'mob_turtle_face': {
      fillGrain(ctx, [78, 146, 74], 10, 255);
      px(ctx, 2, 5, '#18181b', 3, 3); px(ctx, 11, 5, '#18181b', 3, 3);
      px(ctx, 2, 5, '#ffffff', 1, 1); px(ctx, 13, 5, '#ffffff', 1, 1);
      px(ctx, 4, 11, '#588c52', 8, 2);
      return false;
    }
    case 'mob_turtle_shell': {
      fillGrain(ctx, [56, 106, 54], 10, 256);
      px(ctx, 0, 0, '#968256', 16, 2); px(ctx, 0, 14, '#968256', 16, 2);
      px(ctx, 0, 0, '#968256', 2, 16); px(ctx, 14, 0, '#968256', 2, 16);
      px(ctx, 4, 4, '#3e7c3e', 8, 8); px(ctx, 6, 6, '#58a454', 4, 4);
      return false;
    }
    case 'mob_axolotl_body': {
      fillGrain(ctx, [242, 174, 202], 8, 257);
      px(ctx, 0, 11, '#fce7f3', 16, 5);
      px(ctx, 5, 2, '#ec4899', 6, 2);
      return false;
    }
    case 'mob_axolotl_face': {
      fillGrain(ctx, [244, 180, 206], 8, 258);
      px(ctx, 3, 6, '#1e1b2e', 2, 2); px(ctx, 11, 6, '#1e1b2e', 2, 2);
      px(ctx, 5, 10, '#be185d', 6, 1);
      return false;
    }
    case 'mob_strider_body':
    case 'mob_strider_top':
    case 'mob_strider_saddled_body':
    case 'mob_strider_saddled_top':
    case 'mob_strider_cold_body':
    case 'mob_strider_cold_top':
    case 'mob_strider_cold_saddled_body':
    case 'mob_strider_cold_saddled_top': {
      const cold = kind.includes('_cold_');
      const sad = kind.includes('_saddled_');
      fillGrain(ctx, cold ? [126, 98, 132] : [164, 58, 56], 12, cold ? 269 : 259);
      px(ctx, 0, 0, cold ? '#544060' : '#78282a', 16, 2);
      px(ctx, 3, 5, cold ? '#9478a4' : '#c44644', 4, 4);
      px(ctx, 10, 9, cold ? '#9478a4' : '#c44644', 4, 4);
      if (sad) {
        px(ctx, 2, 2, '#783c1c', 12, 12);
        px(ctx, 4, 4, '#9a5228', 8, 8);
        px(ctx, 6, 1, '#522610', 4, 3);
      }
      return false;
    }
    case 'mob_strider_face':
    case 'mob_strider_saddled_face':
    case 'mob_strider_cold_face':
    case 'mob_strider_cold_saddled_face': {
      const cold = kind.includes('_cold_');
      fillGrain(ctx, cold ? [134, 104, 140] : [172, 62, 58], 12, cold ? 270 : 260);
      px(ctx, 2, 6, '#f8fafc', 3, 3); px(ctx, 3, 7, '#1c1917', 2, 2);
      px(ctx, 11, 6, '#f8fafc', 3, 3); px(ctx, 11, 7, '#1c1917', 2, 2);
      px(ctx, 4, 11, cold ? '#4c385a' : '#6b2022', 8, 2);
      return false;
    }
    case 'mob_strider_leg':
    case 'mob_strider_cold_leg': {
      const cold = kind.includes('_cold_');
      fillGrain(ctx, cold ? [88, 76, 102] : [72, 56, 62], 10, cold ? 271 : 261);
      px(ctx, 0, 12, cold ? '#483b58' : '#3c2e34', 16, 4);
      return false;
    }
    case 'mob_dolphin_body':
    case 'mob_dolphin_top':
    case 'mob_dolphin_head': {
      fillGrain(ctx, [164, 184, 204], 8, 274);
      px(ctx, 0, 12, '#dce6f0', 16, 4);
      return false;
    }
    case 'mob_dolphin_belly': {
      fillGrain(ctx, [212, 224, 236], 6, 275);
      return false;
    }
    case 'mob_dolphin_face': {
      fillGrain(ctx, [162, 182, 202], 8, 276);
      px(ctx, 2, 7, '#1e293b', 2, 2); px(ctx, 12, 7, '#1e293b', 2, 2);
      px(ctx, 4, 12, '#dbe4ee', 8, 4);
      return false;
    }
    case 'mob_sniffer_body':
    case 'mob_sniffer_leg': {
      fillGrain(ctx, [106, 22, 24], 10, 277);
      px(ctx, 0, 0, '#6e1416', 16, 2);
      return false;
    }
    case 'mob_sniffer_moss':
    case 'mob_sniffer_moss_side': {
      fillGrain(ctx, [44, 122, 82], 12, 278);
      px(ctx, 2, 3, '#62b26e', 4, 3); px(ctx, 9, 8, '#62b26e', 5, 3);
      return false;
    }
    case 'mob_sniffer_head':
    case 'mob_sniffer_head_eye': {
      fillGrain(ctx, [112, 24, 26], 10, 279);
      px(ctx, 0, 12, '#3a9b64', 16, 4);
      if (kind === 'mob_sniffer_head_eye') {
        px(ctx, 6, 5, '#18181b', 3, 3); px(ctx, 7, 5, '#f8fafc', 1, 1);
      }
      return false;
    }
    case 'mob_sniffer_snout':
    case 'mob_sniffer_snout_top': {
      fillGrain(ctx, [238, 192, 62], 10, 280);
      if (kind === 'mob_sniffer_snout') {
        px(ctx, 4, 5, '#7c4c18', 2, 4); px(ctx, 10, 5, '#7c4c18', 2, 4);
      }
      return false;
    }
    case 'mob_squid_body':
    case 'mob_squid_top':
    case 'mob_squid_tentacle': {
      fillGrain(ctx, [56, 80, 98], 12, 281);
      if (kind === 'mob_squid_body') {
        px(ctx, 2, 8, '#f8fafc', 3, 3); px(ctx, 3, 9, '#111827', 2, 2);
        px(ctx, 11, 8, '#f8fafc', 3, 3); px(ctx, 11, 9, '#111827', 2, 2);
      }
      return false;
    }
    case 'mob_glow_squid_body':
    case 'mob_glow_squid_top':
    case 'mob_glow_squid_tentacle': {
      fillGrain(ctx, [36, 138, 136], 12, 282);
      px(ctx, 3, 2, '#5eead4', 2, 2); px(ctx, 11, 4, '#67e8f9', 2, 2);
      if (kind === 'mob_glow_squid_body') {
        px(ctx, 2, 8, '#ccfbf1', 3, 3); px(ctx, 3, 9, '#0f172a', 2, 2);
        px(ctx, 11, 8, '#ccfbf1', 3, 3); px(ctx, 11, 9, '#0f172a', 2, 2);
      }
      return false;
    }
    case 'mob_wolf_fur': {
      fillGrain(ctx, [202, 198, 194], 10, 262);
      return false;
    }
    case 'mob_wolf_mane': {
      fillGrain(ctx, [176, 172, 168], 12, 263);
      px(ctx, 0, 12, '#d6d2cc', 16, 4);
      return false;
    }
    case 'mob_wolf_face': {
      fillGrain(ctx, [204, 200, 196], 10, 264);
      px(ctx, 2, 5, '#f8fafc', 3, 2); px(ctx, 3, 5, '#18181b', 2, 2);
      px(ctx, 11, 5, '#f8fafc', 3, 2); px(ctx, 11, 5, '#18181b', 2, 2);
      px(ctx, 5, 9, '#d6d2cc', 6, 5); px(ctx, 6, 10, '#27272a', 4, 2);
      return false;
    }
    case 'enchanting_book_cover': {
      fillGrain(ctx, [142, 32, 32], 8, 265);
      px(ctx, 0, 0, '#eab308', 16, 2); px(ctx, 0, 14, '#eab308', 16, 2);
      px(ctx, 14, 0, '#eab308', 2, 16); px(ctx, 6, 6, '#facc15', 4, 4);
      return false;
    }
    case 'enchanting_book_spine': {
      fillGrain(ctx, [118, 24, 24], 8, 266);
      px(ctx, 0, 2, '#eab308', 16, 2); px(ctx, 0, 12, '#eab308', 16, 2);
      return false;
    }
    case 'enchanting_book_page': {
      fillGrain(ctx, [242, 232, 202], 6, 267);
      px(ctx, 2, 3, '#a89a78', 10, 1); px(ctx, 2, 6, '#a89a78', 12, 1);
      px(ctx, 2, 9, '#a89a78', 9, 1); px(ctx, 2, 12, '#a89a78', 11, 1);
      return false;
    }
    case 'mob_player_head': {
      fillGrain(ctx, [66, 44, 28], 8, 244);
      return false;
    }
    case 'mob_player_face': {
      fillGrain(ctx, [198, 150, 118], 8, 245);
      px(ctx, 0, 0, '#422c1c', 16, 4);
      px(ctx, 0, 4, '#422c1c', 2, 2); px(ctx, 14, 4, '#422c1c', 2, 2);
      px(ctx, 2, 7, '#ffffff', 4, 2); px(ctx, 4, 7, '#4e3da8', 2, 2);
      px(ctx, 10, 7, '#ffffff', 4, 2); px(ctx, 10, 7, '#4e3da8', 2, 2);
      px(ctx, 6, 9, '#a66e4e', 4, 2);
      px(ctx, 4, 12, '#6a442e', 8, 3); px(ctx, 6, 12, '#b0785a', 4, 2);
      return false;
    }
    case 'mob_dragon_head': {
      fillGrain(ctx, [30, 26, 36], 6, 246);
      px(ctx, 2, 2, '#40384c', 12, 2);
      return false;
    }
    case 'mob_dragon_face': {
      fillGrain(ctx, [30, 26, 36], 6, 247);
      px(ctx, 2, 6, '#e879f9', 4, 2); px(ctx, 3, 6, '#a21caf', 2, 2);
      px(ctx, 10, 6, '#e879f9', 4, 2); px(ctx, 11, 6, '#a21caf', 2, 2);
      px(ctx, 4, 11, '#141218', 8, 3);
      return false;
    }
    case 'conduit': {
      fillGrain(ctx, [164, 144, 116], 10, 248);
      px(ctx, 2, 2, '#d8c4a0', 12, 12);
      px(ctx, 5, 5, '#1e8a9c', 6, 6);
      px(ctx, 7, 7, '#38bdf8', 2, 2);
      return false;
    }
    case 'heavy_core':
    case 'heavy_core_top':
    case 'heavy_core_bottom':
    case 'heavy_core_side': {
      fillGrain(ctx, [86, 92, 102], 10, kind === 'heavy_core_side' ? 249 : 248);
      px(ctx, 0, 0, '#3e424c', 16, 2); px(ctx, 0, 14, '#3e424c', 16, 2);
      px(ctx, 0, 0, '#3e424c', 2, 16); px(ctx, 14, 0, '#3e424c', 2, 16);
      if (kind === 'heavy_core_side') {
        px(ctx, 2, 6, '#505664', 12, 4);
        px(ctx, 5, 3, '#a0a8b8', 6, 2);
        px(ctx, 5, 11, '#a0a8b8', 6, 2);
      } else if (kind === 'heavy_core_bottom') {
        px(ctx, 3, 3, '#585e6c', 10, 10);
        px(ctx, 6, 6, '#2a2e38', 4, 4);
      } else {
        px(ctx, 4, 4, '#6e7686', 8, 8);
        px(ctx, 6, 6, '#383c46', 4, 4);
      }
      return false;
    }
    // --- Offline Procedural Cutout & Workstation Block Textures ---
    case 'brewing_stand': {
      ctx.clearRect(0, 0, 16, 16);
      // Central blaze rod at x=7..8, y=2..15 (exact Mojang UV [7,2,9,16])
      px(ctx, 7, 2, '#facc15', 2, 3);
      px(ctx, 7, 5, '#e8961c', 2, 6);
      px(ctx, 7, 11, '#a85a14', 2, 5);
      px(ctx, 7, 3, '#fef08a', 1, 2);
      // Radiating angled holder arm at u=[8..16], v=[0..16]
      px(ctx, 9, 2, '#d97706', 3, 2);
      px(ctx, 11, 4, '#b45309', 2, 4);
      px(ctx, 10, 8, '#92400e', 4, 2);
      px(ctx, 9, 10, '#78350f', 1, 3);
      px(ctx, 14, 10, '#78350f', 1, 3);
      return true;
    }
    case 'brewing_stand_base': {
      fillGrain(ctx, [116, 118, 122], 12, 270);
      px(ctx, 0, 0, '#5a5c62', 16, 1); px(ctx, 0, 15, '#5a5c62', 16, 1);
      px(ctx, 0, 0, '#5a5c62', 1, 16); px(ctx, 15, 0, '#5a5c62', 1, 16);
      px(ctx, 4, 5, '#767880', 4, 4); px(ctx, 9, 9, '#62646a', 5, 4);
      return false;
    }
    case 'campfire_fire':
    case 'soul_campfire_fire': {
      const isSoul = kind.startsWith('soul_');
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 2, 11, isSoul ? '#0284c7' : '#ea580c', 12, 5);
      px(ctx, 1, 13, isSoul ? '#0369a1' : '#dc2626', 14, 3);
      px(ctx, 3, 6, isSoul ? '#06b6d4' : '#f97316', 4, 7);
      px(ctx, 9, 5, isSoul ? '#06b6d4' : '#f97316', 4, 8);
      px(ctx, 6, 3, isSoul ? '#22d3ee' : '#fb923c', 4, 10);
      px(ctx, 4, 9, isSoul ? '#67e8f9' : '#facc15', 3, 5);
      px(ctx, 9, 8, isSoul ? '#67e8f9' : '#facc15', 3, 6);
      px(ctx, 6, 10, isSoul ? '#cffafe' : '#fef08a', 4, 5);
      return true;
    }
    case 'campfire_log':
    case 'campfire_log_lit':
    case 'soul_campfire_log_lit': {
      const isLitLog = kind.endsWith('_lit');
      const isSoulLog = kind.startsWith('soul_');
      // Exact Mojang packed sheet: y=0..3 horizontal bark [0,0,16,4], x=0..3,y=4..7 log end [0,4,4,8]
      fillGrain(ctx, isLitLog ? [72, 52, 34] : [98, 72, 44], 10, 271, 6);
      px(ctx, 0, 0, '#4f371e', 16, 1); px(ctx, 0, 3, '#4f371e', 16, 1);
      px(ctx, 3, 1, '#7c5a34', 5, 1); px(ctx, 10, 2, '#624626', 4, 1);
      if (isLitLog) {
        const em1 = isSoulLog ? '#06b6d4' : '#ea580c';
        const em2 = isSoulLog ? '#67e8f9' : '#facc15';
        px(ctx, 4, 1, em1, 3, 2); px(ctx, 5, 1, em2, 1, 1);
        px(ctx, 9, 1, em1, 3, 2); px(ctx, 10, 2, em2, 1, 1);
      }
      // Log end grain [0,4,4,8]
      px(ctx, 0, 4, '#4f371e', 4, 4);
      px(ctx, 1, 5, '#b89460', 2, 2);
      // Charred embers in lower half
      px(ctx, 0, 8, '#261e1a', 16, 8);
      if (isSoulLog) {
        px(ctx, 2, 10, '#0284c7', 3, 2); px(ctx, 9, 11, '#06b6d4', 4, 2); px(ctx, 10, 11, '#67e8f9', 2, 1);
      } else {
        px(ctx, 2, 10, '#ea580c', 3, 2); px(ctx, 9, 11, '#f97316', 4, 2); px(ctx, 10, 11, '#facc15', 2, 1);
      }
      return false;
    }
    case 'item_frame_back':
    case 'glow_item_frame_back': {
      const isGlow = kind.startsWith('glow_');
      fillGrain(ctx, isGlow ? [132, 112, 86] : [132, 74, 46], 8, 290);
      const rim = isGlow ? '#2dd4bf' : '#5e321d';
      px(ctx, 0, 0, rim, 16, 1); px(ctx, 0, 15, rim, 16, 1);
      px(ctx, 0, 0, rim, 1, 16); px(ctx, 15, 0, rim, 1, 16);
      if (isGlow) {
        px(ctx, 2, 2, '#5eead4', 2, 1); px(ctx, 12, 13, '#5eead4', 2, 1);
      }
      return false;
    }
    case 'armor_stand_wood': {
      fillGrain(ctx, [174, 138, 86], 8, 291, 6);
      px(ctx, 0, 0, '#785a32', 16, 1); px(ctx, 0, 15, '#785a32', 16, 1);
      px(ctx, 4, 4, '#c49d62', 8, 2);
      return false;
    }
    case 'torch':
    case 'soul_torch':
    case 'redstone_torch':
    case 'redstone_torch_off': {
      ctx.clearRect(0, 0, 16, 16);
      // Exact vanilla UV [7,6,9,16]: wooden handle [7..8, 8..15], glowing head [7..8, 6..7]
      px(ctx, 7, 8, '#8c6234', 2, 8);
      px(ctx, 7, 8, '#a47642', 1, 8);
      px(ctx, 7, 14, '#5e401e', 2, 2);
      if (kind === 'soul_torch') {
        px(ctx, 7, 6, '#38bdf8', 2, 2); px(ctx, 7, 6, '#cffafe', 1, 1);
      } else if (kind === 'redstone_torch') {
        px(ctx, 7, 6, '#ef2818', 2, 2); px(ctx, 7, 6, '#ffa898', 1, 1);
      } else if (kind === 'redstone_torch_off') {
        px(ctx, 7, 6, '#521814', 2, 2); px(ctx, 7, 6, '#70241e', 1, 1);
      } else {
        px(ctx, 7, 6, '#f97316', 2, 2); px(ctx, 7, 6, '#fef08a', 1, 1);
      }
      return true;
    }
    case 'tripwire': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 0, 7, 'rgba(226, 232, 240, 0.78)', 16, 1);
      px(ctx, 0, 8, 'rgba(148, 163, 184, 0.55)', 16, 1);
      return true;
    }
    case 'cauldron_top': {
      fillGrain(ctx, [66, 68, 74], 8, 272);
      px(ctx, 0, 0, '#36383e', 16, 1); px(ctx, 0, 15, '#36383e', 16, 1);
      px(ctx, 0, 0, '#36383e', 1, 16); px(ctx, 15, 0, '#36383e', 1, 16);
      px(ctx, 2, 2, '#24262b', 12, 12);
      return false;
    }
    case 'cauldron_bottom': {
      fillGrain(ctx, [58, 60, 66], 8, 273);
      px(ctx, 0, 0, '#303238', 16, 2); px(ctx, 0, 14, '#303238', 16, 2);
      px(ctx, 0, 0, '#303238', 2, 16); px(ctx, 14, 0, '#303238', 2, 16);
      px(ctx, 4, 4, '#44464e', 8, 8);
      return false;
    }
    case 'cauldron_side': {
      fillGrain(ctx, [64, 66, 72], 8, 274, 4);
      px(ctx, 0, 0, '#868a94', 16, 1);
      px(ctx, 0, 1, '#32343a', 16, 1);
      px(ctx, 0, 13, '#32343a', 16, 1);
      px(ctx, 0, 0, '#383a40', 1, 16); px(ctx, 15, 0, '#383a40', 1, 16);
      px(ctx, 3, 5, '#4c4e56', 2, 2); px(ctx, 11, 5, '#4c4e56', 2, 2);
      return false;
    }
    case 'cauldron_inner': {
      fillGrain(ctx, [42, 44, 48], 6, 275);
      px(ctx, 0, 0, '#2a2c32', 16, 2); px(ctx, 0, 14, '#2a2c32', 16, 2);
      px(ctx, 0, 0, '#2a2c32', 2, 16); px(ctx, 14, 0, '#2a2c32', 2, 16);
      return false;
    }
    case 'composter_top': {
      fillGrain(ctx, [132, 92, 52], 8, 276, 4);
      px(ctx, 0, 0, '#5a3a1e', 16, 1); px(ctx, 0, 15, '#5a3a1e', 16, 1);
      px(ctx, 0, 0, '#5a3a1e', 1, 16); px(ctx, 15, 0, '#5a3a1e', 1, 16);
      px(ctx, 2, 2, '#3c2512', 12, 12);
      return false;
    }
    case 'composter_bottom': {
      fillGrain(ctx, [120, 82, 46], 9, 277, 6);
      for (const y of [0, 4, 8, 12]) px(ctx, 0, y, '#5a3a1e', 16, 1);
      px(ctx, 0, 0, '#4e3218', 1, 16); px(ctx, 15, 0, '#4e3218', 1, 16);
      return false;
    }
    case 'composter_side': {
      fillGrain(ctx, [134, 92, 50], 9, 278, 4);
      for (const x of [0, 4, 8, 12, 15]) px(ctx, x, 0, '#5e3c1e', 1, 16);
      px(ctx, 0, 2, '#6c4824', 16, 2); px(ctx, 0, 12, '#6c4824', 16, 2);
      px(ctx, 0, 0, '#4c3016', 16, 1); px(ctx, 0, 15, '#4c3016', 16, 1);
      return false;
    }
    case 'composter_compost': {
      fillGrain(ctx, [94, 62, 34], 14, 279);
      px(ctx, 2, 3, '#5c7c2e', 3, 2); px(ctx, 10, 5, '#7c5628', 3, 2);
      px(ctx, 5, 10, '#4e6c24', 3, 2); px(ctx, 11, 11, '#8c6838', 2, 2);
      return false;
    }
    case 'composter_ready': {
      fillGrain(ctx, [118, 86, 54], 14, 280);
      px(ctx, 2, 2, '#e8e4d4', 4, 3); px(ctx, 9, 4, '#f4f0e4', 4, 3);
      px(ctx, 4, 9, '#dcd6c4', 5, 4); px(ctx, 11, 10, '#f4f0e4', 3, 3);
      return false;
    }
    case 'enchanting_table_bottom': {
      fillGrain(ctx, [24, 18, 36], 8, 281);
      px(ctx, 3, 4, '#3c2a58', 3, 3); px(ctx, 10, 9, '#3c2a58', 3, 3);
      return false;
    }
    case 'enchanting_table_top': {
      fillGrain(ctx, [28, 22, 42], 7, 282);
      px(ctx, 2, 2, '#9e1c24', 12, 12);
      px(ctx, 3, 3, '#c42630', 10, 10);
      px(ctx, 0, 0, '#42d4e8', 2, 2); px(ctx, 14, 0, '#42d4e8', 2, 2);
      px(ctx, 0, 14, '#42d4e8', 2, 2); px(ctx, 14, 14, '#42d4e8', 2, 2);
      px(ctx, 4, 4, '#e6b834', 8, 1); px(ctx, 4, 11, '#e6b834', 8, 1);
      return false;
    }
    case 'enchanting_table_side': {
      // Used at uv [0,4,16,16]: crimson cloth y=4..6, obsidian body y=7..15, diamond studs at corners
      fillGrain(ctx, [26, 20, 38], 8, 283);
      px(ctx, 0, 4, '#a61e28', 16, 3);
      px(ctx, 2, 7, '#a61e28', 12, 2);
      px(ctx, 0, 4, '#42d4e8', 2, 2); px(ctx, 14, 4, '#42d4e8', 2, 2);
      px(ctx, 4, 6, '#e6b834', 8, 1);
      px(ctx, 0, 15, '#14101e', 16, 1);
      return false;
    }
    case 'stonecutter_top': {
      fillGrain(ctx, [132, 134, 138], 8, 284);
      px(ctx, 0, 0, '#6c6e74', 16, 1); px(ctx, 0, 15, '#6c6e74', 16, 1);
      px(ctx, 0, 0, '#6c6e74', 1, 16); px(ctx, 15, 0, '#6c6e74', 1, 16);
      px(ctx, 1, 7, '#22242a', 14, 2);
      px(ctx, 2, 6, '#8c8e96', 12, 1);
      return false;
    }
    case 'stonecutter_bottom': {
      fillGrain(ctx, [120, 122, 126], 9, 285);
      px(ctx, 0, 0, '#64666c', 16, 1); px(ctx, 0, 15, '#64666c', 16, 1);
      px(ctx, 0, 0, '#64666c', 1, 16); px(ctx, 15, 0, '#64666c', 1, 16);
      return false;
    }
    case 'stonecutter_side': {
      // Used at uv [0,7,16,16]
      fillGrain(ctx, [128, 130, 134], 9, 286);
      px(ctx, 0, 7, '#64666c', 16, 1); px(ctx, 0, 15, '#64666c', 16, 1);
      px(ctx, 0, 7, '#64666c', 1, 9); px(ctx, 15, 7, '#64666c', 1, 9);
      px(ctx, 7, 8, '#72747c', 1, 7); px(ctx, 1, 11, '#72747c', 14, 1);
      return false;
    }
    case 'grindstone_round': {
      // Used at uv [0,0,8,12]: textured stone grinding wheel tread
      fillGrain(ctx, [138, 138, 136], 10, 287, 4);
      px(ctx, 0, 0, '#686a70', 1, 16); px(ctx, 7, 0, '#686a70', 1, 16);
      for (const y of [2, 5, 8, 11]) px(ctx, 1, y, '#9c9ea4', 6, 1);
      return false;
    }
    case 'grindstone_side': {
      // Used at uv [0,0,12,12]: stone wheel side with central dark hub
      fillGrain(ctx, [134, 134, 132], 10, 288);
      px(ctx, 0, 0, '#66686e', 12, 1); px(ctx, 0, 11, '#66686e', 12, 1);
      px(ctx, 0, 0, '#66686e', 1, 12); px(ctx, 11, 0, '#66686e', 1, 12);
      px(ctx, 4, 4, '#54565c', 4, 4); px(ctx, 5, 5, '#2a2c32', 2, 2);
      return false;
    }
    case 'sculk_shrieker_top': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 0, 0, '#0e2832', 16, 3); px(ctx, 0, 13, '#0e2832', 16, 3);
      px(ctx, 0, 0, '#0e2832', 3, 16); px(ctx, 13, 0, '#0e2832', 3, 16);
      px(ctx, 1, 1, '#d8d4c2', 3, 3); px(ctx, 12, 1, '#d8d4c2', 3, 3);
      px(ctx, 1, 12, '#d8d4c2', 3, 3); px(ctx, 12, 12, '#d8d4c2', 3, 3);
      px(ctx, 3, 3, '#1e8a9c', 10, 1); px(ctx, 3, 12, '#1e8a9c', 10, 1);
      return true;
    }
    case 'sculk_shrieker_side': {
      ctx.clearRect(0, 0, 16, 16);
      // Lower sculk body y=8..15
      px(ctx, 0, 8, '#0c222c', 16, 8);
      px(ctx, 1, 9, '#123846', 14, 6);
      px(ctx, 3, 11, '#22d3ee', 2, 2); px(ctx, 11, 11, '#22d3ee', 2, 2);
      // Upper bone-white corner rib spires y=0..7 with cutout gaps between them
      px(ctx, 1, 1, '#d8d4c2', 3, 7); px(ctx, 2, 0, '#edeae0', 2, 2);
      px(ctx, 12, 1, '#d8d4c2', 3, 7); px(ctx, 12, 0, '#edeae0', 2, 2);
      px(ctx, 6, 4, '#b8b4a2', 4, 4);
      return true;
    }
    case 'sculk_shrieker_inner_top':
    case 'sculk_shrieker_can_summon_inner_top': {
      const canSummon = kind === 'sculk_shrieker_can_summon_inner_top';
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 2, 2, '#0b1e26', 12, 12);
      px(ctx, 3, 3, canSummon ? '#0e7490' : '#164e63', 10, 10);
      px(ctx, 4, 4, canSummon ? '#67e8f9' : '#d8d4c2', 8, 8);
      px(ctx, 5, 5, '#0c2630', 6, 6);
      px(ctx, 6, 6, canSummon ? '#38bdf8' : '#22d3ee', 4, 4);
      px(ctx, 7, 7, canSummon ? '#e0f2fe' : '#06141a', 2, 2);
      return true;
    }
    case 'sculk_catalyst_top':
    case 'sculk_catalyst_top_bloom': {
      const bloom = kind.endsWith('_bloom');
      fillGrain(ctx, bloom ? [220, 218, 200] : [206, 204, 186], 10, bloom ? 311 : 310);
      px(ctx, 0, 0, '#0a222c', 16, 2); px(ctx, 0, 14, '#0a222c', 16, 2);
      px(ctx, 0, 0, '#0a222c', 2, 16); px(ctx, 14, 0, '#0a222c', 2, 16);
      px(ctx, 3, 3, bloom ? '#22d3ee' : '#145a6c', 3, 2);
      px(ctx, 10, 4, bloom ? '#38bdf8' : '#145a6c', 2, 3);
      px(ctx, 5, 10, bloom ? '#67e8f9' : '#145a6c', 4, 2);
      if (bloom) {
        px(ctx, 6, 6, '#a5f3fc', 4, 4);
        px(ctx, 7, 7, '#ecfeff', 2, 2);
      }
      return false;
    }
    case 'sculk_catalyst_side':
    case 'sculk_catalyst_side_bloom': {
      const bloom = kind.endsWith('_bloom');
      fillGrain(ctx, [14, 34, 44], 9, bloom ? 313 : 312);
      px(ctx, 0, 0, '#d8d4c2', 16, 4);
      px(ctx, 2, 4, '#c8c4b0', 3, 2); px(ctx, 11, 4, '#c8c4b0', 3, 2);
      px(ctx, 3, 8, bloom ? '#22d3ee' : '#166e80', 3, 3);
      px(ctx, 10, 9, bloom ? '#67e8f9' : '#166e80', 3, 3);
      if (bloom) {
        px(ctx, 6, 6, '#38bdf8', 4, 3);
        px(ctx, 7, 12, '#a5f3fc', 2, 2);
      }
      return false;
    }
    case 'big_dripleaf_stem': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 5, 0, '#3e5e22', 6, 16);
      px(ctx, 6, 0, '#5a8230', 4, 16);
      px(ctx, 7, 0, '#729e3e', 2, 16);
      px(ctx, 6, 5, '#344f1c', 4, 1);
      px(ctx, 6, 11, '#344f1c', 4, 1);
      return true;
    }
    case 'big_dripleaf_top': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 0, 0, '#466a24', 16, 16);
      px(ctx, 1, 1, '#5d8a32', 14, 14);
      px(ctx, 7, 1, '#78a842', 2, 14);
      px(ctx, 2, 4, '#78a842', 5, 1); px(ctx, 9, 4, '#78a842', 5, 1);
      px(ctx, 2, 9, '#78a842', 5, 1); px(ctx, 9, 9, '#78a842', 5, 1);
      return true;
    }
    case 'big_dripleaf_tip':
    case 'big_dripleaf_side': {
      ctx.clearRect(0, 0, 16, 16);
      px(ctx, 0, 0, '#3e5e22', 16, 4);
      px(ctx, 1, 0, '#5d8a32', 14, 3);
      return true;
    }
    case 'conduit_cage': {
      ctx.clearRect(0, 0, 16, 16);
      // Nautilus shell carved open cage lattice
      px(ctx, 0, 0, '#b5a284', 16, 2); px(ctx, 0, 14, '#b5a284', 16, 2);
      px(ctx, 0, 0, '#b5a284', 2, 16); px(ctx, 14, 0, '#b5a284', 2, 16);
      px(ctx, 1, 1, '#d8c8ae', 14, 1); px(ctx, 1, 1, '#d8c8ae', 1, 14);
      px(ctx, 7, 0, '#8d7a60', 2, 16); px(ctx, 0, 7, '#8d7a60', 16, 2);
      px(ctx, 6, 6, '#38bdf8', 4, 4);
      ctx.clearRect(3, 3, 3, 3); ctx.clearRect(10, 3, 3, 3);
      ctx.clearRect(3, 10, 3, 3); ctx.clearRect(10, 10, 3, 3);
      return true;
    }
    case 'conduit_eye': {
      fillGrain(ctx, [36, 148, 168], 10, 315);
      px(ctx, 0, 0, '#0f4c5c', 16, 2); px(ctx, 0, 14, '#0f4c5c', 16, 2);
      px(ctx, 0, 0, '#0f4c5c', 2, 16); px(ctx, 14, 0, '#0f4c5c', 2, 16);
      px(ctx, 4, 4, '#7dd3fc', 8, 8);
      px(ctx, 6, 3, '#fef08a', 4, 10);
      px(ctx, 7, 5, '#0f172a', 2, 6);
      px(ctx, 6, 4, '#ffffff', 2, 2);
      return false;
    }
    case 'lantern':
    case 'soul_lantern': {
      const isSoul = kind.startsWith('soul_');
      ctx.clearRect(0, 0, 16, 16);
      // Official Mojang lantern.png layout: body [0..5, 2..8], cap [0..5, 9..14], chain [11..14, 1..12]
      px(ctx, 0, 2, '#3a404c', 6, 7);
      px(ctx, 1, 3, isSoul ? '#22d3ee' : '#f97316', 4, 5);
      px(ctx, 2, 4, isSoul ? '#cffafe' : '#fef08a', 2, 3);
      px(ctx, 0, 9, '#3a404c', 6, 6);
      px(ctx, 1, 10, '#586070', 4, 4);
      px(ctx, 11, 1, '#4b5262', 3, 10);
      ctx.clearRect(12, 3, 1, 2); ctx.clearRect(12, 7, 1, 2);
      return true;
    }
    case 'mob_warden_face': {
      fillGrain(ctx, [18, 42, 52], 8, 243);
      px(ctx, 2, 2, '#96c8c0', 12, 3);
      px(ctx, 4, 8, '#0c1c24', 8, 6); px(ctx, 5, 10, '#22d3ee', 6, 2);
      return false;
    }
    case 'mob_warden_body': {
      fillGrain(ctx, [14, 34, 44], 8, 263);
      // Glowing cyan sculk ribcage & pulsing soul heart
      px(ctx, 3, 2, '#78b8b2', 10, 2);
      px(ctx, 2, 5, '#78b8b2', 3, 2); px(ctx, 11, 5, '#78b8b2', 3, 2);
      px(ctx, 2, 9, '#78b8b2', 3, 2); px(ctx, 11, 9, '#78b8b2', 3, 2);
      px(ctx, 5, 5, '#0b222c', 6, 7);
      px(ctx, 6, 6, '#22d3ee', 4, 5);
      px(ctx, 7, 7, '#a5f3fc', 2, 3);
      return false;
    }
    case 'mob_hoglin_face': {
      fillGrain(ctx, [176, 108, 86], 10, 264);
      px(ctx, 0, 0, '#5a3428', 16, 3);
      px(ctx, 2, 5, '#f8fafc', 3, 2); px(ctx, 11, 5, '#f8fafc', 3, 2);
      px(ctx, 4, 9, '#d2866e', 8, 5);
      px(ctx, 5, 10, '#4a241c', 2, 2); px(ctx, 9, 10, '#4a241c', 2, 2);
      px(ctx, 1, 11, '#f4efe6', 2, 4); px(ctx, 13, 11, '#f4efe6', 2, 4);
      return false;
    }
    case 'mob_hoglin_body': {
      fillGrain(ctx, [166, 100, 78], 10, 265);
      px(ctx, 0, 0, '#6a3c2c', 16, 3);
      px(ctx, 3, 6, '#8e523e', 10, 2);
      return false;
    }
    case 'mob_endermite_body': {
      fillGrain(ctx, [42, 24, 58], 10, 266);
      px(ctx, 0, 4, '#241434', 16, 2); px(ctx, 0, 10, '#241434', 16, 2);
      px(ctx, 6, 6, '#a855f7', 4, 2);
      return false;
    }
    case 'mob_silverfish_body': {
      fillGrain(ctx, [112, 118, 126], 10, 267, 4);
      px(ctx, 0, 3, '#525862', 16, 2); px(ctx, 0, 9, '#525862', 16, 2);
      px(ctx, 2, 5, '#d4d8e0', 12, 2);
      return false;
    }
    case 'mob_ghast_face': {
      fillGrain(ctx, [238, 240, 244], 6, 268);
      // Crying sad Minecraft Ghast face: dark closed eyes + grey tear streaks + downturned mouth
      px(ctx, 2, 5, '#30343c', 4, 2); px(ctx, 10, 5, '#30343c', 4, 2);
      px(ctx, 3, 7, '#a8b0be', 2, 5); px(ctx, 11, 7, '#a8b0be', 2, 5);
      px(ctx, 4, 9, '#c4ccd8', 1, 5); px(ctx, 12, 9, '#c4ccd8', 1, 5);
      px(ctx, 6, 10, '#30343c', 4, 3); px(ctx, 7, 11, '#583842', 2, 2);
      return false;
    }
    case 'mob_ghast_shooting_face': {
      fillGrain(ctx, [242, 242, 246], 6, 269);
      // Firing Ghast face: glowing crimson wide eyes + fiery open mouth
      px(ctx, 2, 4, '#241016', 4, 4); px(ctx, 3, 5, '#ff2626', 2, 2);
      px(ctx, 10, 4, '#241016', 4, 4); px(ctx, 11, 5, '#ff2626', 2, 2);
      px(ctx, 3, 8, '#a8b0be', 2, 4); px(ctx, 11, 8, '#a8b0be', 2, 4);
      px(ctx, 5, 9, '#2c1014', 6, 5);
      px(ctx, 6, 10, '#ff6b1a', 4, 3);
      px(ctx, 7, 11, '#ffd166', 2, 1);
      return false;
    }
    case 'mob_ghast_side':
    case 'mob_ghast_top':
    case 'mob_ghast_bottom': {
      fillGrain(ctx, [236, 238, 242], 7, kind === 'mob_ghast_top' ? 270 : (kind === 'mob_ghast_bottom' ? 271 : 272));
      px(ctx, 0, 14, '#cfd4de', 16, 2);
      if (kind === 'mob_ghast_side') {
        px(ctx, 3, 6, '#cfd4de', 3, 2); px(ctx, 10, 9, '#cfd4de', 3, 2);
      }
      return false;
    }
    case 'mob_ghast_tentacle': {
      fillGrain(ctx, [224, 228, 234], 7, 273);
      px(ctx, 0, 12, '#b4bcc8', 16, 4);
      return false;
    }
    default: {
      // Seamless Double Chest halves (no dark 1px border down center join!)
      const dcm = /^(chest|trapped_chest|copper_chest)_(front|side|top|bottom)_open_(left|right)$/.exec(kind);
      if (dcm) {
        const [, pfx, part, openSide] = dcm;
        const isCopper = pfx === 'copper_chest';
        const rgb = isCopper
          ? [194, 108, 78]
          : (part === 'top' || part === 'bottom' ? [172, 120, 46] : [166, 114, 42]);
        const border = isCopper ? '#4a2210' : '#5e3c14';
        const seam = isCopper ? '#261108' : '#2b1b0a';
        fillGrain(ctx, rgb, 9, hashStr(kind), 4);
        px(ctx, 0, 0, border, 16, 1);
        px(ctx, 0, 15, border, 16, 1);
        if (openSide !== 'left') px(ctx, 0, 0, border, 1, 16);
        if (openSide !== 'right') px(ctx, 15, 0, border, 1, 16);
        if (part === 'front' || part === 'side') {
          px(ctx, 0, 5, seam, 16, 1);
          if (isCopper) px(ctx, openSide === 'left' ? 0 : 1, 6, '#5cb29a', openSide ? 15 : 14, 1);
        } else if (!isCopper) {
          const ix = openSide === 'left' ? 0 : 2;
          const iw = openSide === 'left' ? 14 : (openSide === 'right' ? 14 : 12);
          px(ctx, ix, 2, '#9e6b22', iw, 1);
          px(ctx, ix, 13, '#9e6b22', iw, 1);
        }
        return false;
      }
      // Dynamic 6-bit Chiseled Bookshelf procedural fallback (`chiseled_bookshelf_slots_XXXXXX`)
      if (kind.startsWith('chiseled_bookshelf_slots_')) {
        const bits = kind.slice('chiseled_bookshelf_slots_'.length);
        drawTextureToCanvas('chiseled_bookshelf_empty', ctx);
        const slotBooks = [
          [1, 2, 4, 5, '#1e8a96', '#d8a62a'],
          [6, 1, 4, 6, '#3f8a34', '#d8a62a'],
          [11, 1, 4, 6, '#7b2ca8', '#a852d6'],
          [1, 9, 4, 6, '#c4346a', '#e6c24a'],
          [6, 10, 4, 5, '#9e5642', '#d8a62a'],
          [11, 9, 4, 6, '#28529e', '#d8a62a'],
        ];
        for (let i = 0; i < 6; i++) {
          if (bits[i] === '1') {
            const [bx, by, bw, bh, c1, c2] = slotBooks[i];
            px(ctx, bx, by, c1, bw, bh);
            px(ctx, bx, by + 2, c2, bw, 1);
          }
        }
        return false;
      }
      // Dyed Bed procedural fallback (`bed_<color>_{head_top,foot_top,head_side,foot_side,side,head_end,foot_end,end}`)
      if (kind.startsWith('bed_')) {
        const bm = /^bed_([a-z_]+?)_(head_top|foot_top|head_side|foot_side|head_end|foot_end|side|end)$/.exec(kind);
        if (bm) {
          const woolKey = `${bm[1]}_wool`;
          const rgb = WOOL_PALETTE[woolKey] || [161, 39, 34];
          const part = bm[2];
          if (part === 'end' || part === 'head_end') {
            fillGrain(ctx, [162, 130, 78], 8, hashStr(kind), 6);
            px(ctx, 0, 0, '#6b512e', 16, 2);
            px(ctx, 0, 14, '#6b512e', 16, 2);
            return false;
          }
          if (part === 'foot_end') {
            fillGrain(ctx, rgb, 9, hashStr(kind));
            px(ctx, 0, 10, '#a2824e', 16, 6);
            px(ctx, 0, 10, '#6b512e', 16, 1);
            px(ctx, 0, 15, '#6b512e', 16, 1);
            return false;
          }
          if (part === 'side' || part === 'head_side' || part === 'foot_side') {
            fillGrain(ctx, rgb, 9, hashStr(kind));
            if (part !== 'foot_side') {
              px(ctx, 0, 0, '#f2f2f0', 7, 6);
              px(ctx, 0, 6, '#d4d6dc', 7, 1);
            }
            px(ctx, 0, 10, '#a2824e', 16, 6);
            px(ctx, 0, 10, '#6b512e', 16, 1);
            px(ctx, 0, 15, '#6b512e', 16, 1);
            return false;
          }
          fillGrain(ctx, rgb, 9, hashStr(kind));
          if (part === 'head_top') {
            px(ctx, 1, 1, '#f2f2f0', 14, 7);
            px(ctx, 2, 2, '#ffffff', 12, 5);
            px(ctx, 1, 8, '#d4d6dc', 14, 1);
          }
          return false;
        }
      }
      // Dyed Shulker Box procedural fallback (`shulker_<color>_{top,side,bottom}`)
      if (kind.startsWith('shulker_') && (kind.endsWith('_top') || kind.endsWith('_side') || kind.endsWith('_bottom'))) {
        const colorName = kind.replace(/^shulker_/, '').replace(/_(top|side|bottom)$/, '');
        const baseKey = `${colorName}_shulker_box`;
        const rgb = getCatalogFallbackRgb(baseKey);
        fillGrain(ctx, rgb, 7, hashStr(kind));
        const rim = `rgb(${clampByte(rgb[0] * 0.62)},${clampByte(rgb[1] * 0.62)},${clampByte(rgb[2] * 0.62)})`;
        const hi = `rgb(${clampByte(rgb[0] * 1.18)},${clampByte(rgb[1] * 1.18)},${clampByte(rgb[2] * 1.18)})`;
        px(ctx, 0, 0, rim, 16, 1); px(ctx, 0, 15, rim, 16, 1);
        px(ctx, 0, 0, rim, 1, 16); px(ctx, 15, 0, rim, 1, 16);
        if (kind.endsWith('_side')) {
          px(ctx, 0, 7, rim, 16, 2);
          px(ctx, 3, 2, hi, 10, 3);
        } else {
          px(ctx, 3, 3, hi, 10, 10);
          px(ctx, 5, 5, rim, 6, 6);
        }
        return false;
      }
      // Alpha-cutout coral fan, wall coral fan, coral sprig & coral block pixel art (W20-V5: dead desaturated vs vibrant live!)
      if (kind.endsWith('_coral_wall_fan') || kind.endsWith('_coral_fan')) {
        ctx.clearRect(0, 0, 16, 16);
        const isDead = kind.startsWith('dead_');
        let cRgb = isDead ? [132, 126, 120] : getCatalogFallbackRgb(kind);
        if (!isDead) {
          if (kind.includes('tube')) cRgb = [50, 91, 212];
          else if (kind.includes('brain')) cRgb = [212, 92, 162];
          else if (kind.includes('bubble')) cRgb = [168, 36, 168];
          else if (kind.includes('fire')) cRgb = [184, 38, 52];
          else if (kind.includes('horn')) cRgb = [218, 192, 58];
        }
        const dark = `rgb(${clampByte(cRgb[0] * 0.66)},${clampByte(cRgb[1] * 0.66)},${clampByte(cRgb[2] * 0.66)})`;
        const mid = `rgb(${clampByte(cRgb[0])},${clampByte(cRgb[1])},${clampByte(cRgb[2])})`;
        const hi = `rgb(${clampByte(cRgb[0] * 1.22)},${clampByte(cRgb[1] * 1.22)},${clampByte(cRgb[2] * 1.22)})`;
        // Central stem base anchored at bottom (y=12..15)
        px(ctx, 6, 13, dark, 4, 3);
        px(ctx, 7, 12, mid, 2, 3);
        // Radiating serrated coral fan fronds
        px(ctx, 4, 10, dark, 8, 3);
        px(ctx, 5, 9, mid, 6, 3);
        // 5 organic frond blades with cutout gaps
        px(ctx, 1, 7, mid, 3, 4); px(ctx, 2, 6, hi, 2, 2);
        px(ctx, 3, 4, mid, 3, 5); px(ctx, 4, 3, hi, 2, 2);
        px(ctx, 7, 2, mid, 2, 8); px(ctx, 7, 1, hi, 2, 3);
        px(ctx, 10, 4, mid, 3, 5); px(ctx, 10, 3, hi, 2, 2);
        px(ctx, 12, 7, mid, 3, 4); px(ctx, 12, 6, hi, 2, 2);
        // Fine surface speckles
        px(ctx, 5, 11, hi, 1, 1); px(ctx, 10, 10, dark, 1, 1); px(ctx, 8, 6, hi, 1, 2);
        return true;
      }
      if (kind.endsWith('_coral_block')) {
        const isDead = kind.startsWith('dead_');
        let cRgb = isDead ? [130, 124, 119] : getCatalogFallbackRgb(kind);
        if (!isDead) {
          if (kind.includes('tube')) cRgb = [50, 91, 212];
          else if (kind.includes('brain')) cRgb = [210, 92, 160];
          else if (kind.includes('bubble')) cRgb = [166, 36, 166];
          else if (kind.includes('fire')) cRgb = [180, 38, 52];
          else if (kind.includes('horn')) cRgb = [216, 190, 56];
        }
        fillGrain(ctx, cRgb, isDead ? 11 : 14, hashStr(kind));
        const pore = `rgb(${clampByte(cRgb[0] * 0.56)},${clampByte(cRgb[1] * 0.56)},${clampByte(cRgb[2] * 0.56)})`;
        const hi = `rgb(${clampByte(cRgb[0] * 1.18)},${clampByte(cRgb[1] * 1.18)},${clampByte(cRgb[2] * 1.18)})`;
        for (const [px0, py0] of [[2, 2], [9, 3], [5, 8], [12, 10], [2, 12], [10, 13]]) {
          px(ctx, px0, py0, pore, 2, 2);
          px(ctx, px0 + 1, py0 - 1, hi, 1, 1);
        }
        return false;
      }
      if (kind.endsWith('_coral')) {
        ctx.clearRect(0, 0, 16, 16);
        const isDead = kind.startsWith('dead_');
        let cRgb = isDead ? [132, 126, 120] : getCatalogFallbackRgb(kind);
        if (!isDead) {
          if (kind.includes('tube')) cRgb = [50, 91, 212];
          else if (kind.includes('brain')) cRgb = [212, 92, 162];
          else if (kind.includes('bubble')) cRgb = [168, 36, 168];
          else if (kind.includes('fire')) cRgb = [184, 38, 52];
          else if (kind.includes('horn')) cRgb = [218, 192, 58];
        }
        const dark = `rgb(${clampByte(cRgb[0] * 0.64)},${clampByte(cRgb[1] * 0.64)},${clampByte(cRgb[2] * 0.64)})`;
        const mid = `rgb(${clampByte(cRgb[0])},${clampByte(cRgb[1])},${clampByte(cRgb[2])})`;
        const hi = `rgb(${clampByte(cRgb[0] * 1.24)},${clampByte(cRgb[1] * 1.24)},${clampByte(cRgb[2] * 1.24)})`;
        // Upright branching coral sprig silhouette
        px(ctx, 6, 12, dark, 4, 4);
        px(ctx, 3, 7, mid, 3, 6); px(ctx, 2, 5, hi, 2, 3);
        px(ctx, 7, 3, mid, 2, 10); px(ctx, 7, 2, hi, 2, 2);
        px(ctx, 10, 6, mid, 3, 7); px(ctx, 11, 4, hi, 2, 3);
        px(ctx, 5, 9, dark, 6, 3);
        return true;
      }
      // Geometric mosaic/arrow pattern for all 16 dyed glazed terracotta blocks
      if (kind.endsWith('_glazed_terracotta')) {
        const gRgb = getCatalogFallbackRgb(kind);
        fillGrain(ctx, gRgb, 8, hashStr(kind));
        const dark = `rgb(${clampByte(gRgb[0] * 0.52)},${clampByte(gRgb[1] * 0.52)},${clampByte(gRgb[2] * 0.52)})`;
        const hi = `rgb(${clampByte(gRgb[0] * 1.32)},${clampByte(gRgb[1] * 1.32)},${clampByte(gRgb[2] * 1.32)})`;
        const gold = '#e8c44e';
        px(ctx, 0, 0, dark, 16, 1); px(ctx, 0, 15, dark, 16, 1);
        px(ctx, 0, 0, dark, 1, 16); px(ctx, 15, 0, dark, 1, 16);
        // Iconic glazed terracotta directional chevron/mosaic medallion
        px(ctx, 2, 2, gold, 6, 2); px(ctx, 2, 2, gold, 2, 6);
        px(ctx, 4, 4, hi, 5, 2); px(ctx, 4, 4, hi, 2, 5);
        px(ctx, 7, 7, dark, 6, 6);
        px(ctx, 8, 8, gold, 4, 4);
        px(ctx, 9, 9, hi, 2, 2);
        px(ctx, 11, 2, dark, 3, 3); px(ctx, 2, 11, dark, 3, 3);
        return false;
      }
      // Glass pane top rim textures (`glass_pane_top`, `<color>_stained_glass_pane_top`)
      if (kind === 'glass_pane_top' || kind.endsWith('_stained_glass_pane_top')) {
        const baseGlass = kind.replace(/_pane_top$/, '');
        const gRgb = baseGlass === 'glass' ? [205, 232, 248] : getCatalogFallbackRgb(baseGlass);
        px(ctx, 0, 0, `rgba(${gRgb[0]},${gRgb[1]},${gRgb[2]},0.62)`, 16, 16);
        const rim = `rgba(${clampByte(gRgb[0] * 0.78)},${clampByte(gRgb[1] * 0.78)},${clampByte(gRgb[2] * 0.78)},0.88)`;
        px(ctx, 0, 0, rim, 16, 2); px(ctx, 0, 14, rim, 16, 2);
        px(ctx, 7, 0, 'rgba(255,255,255,0.45)', 2, 16);
        return true;
      }
      // Universal procedural pixel-art fallback for ALL 1,087 Minecraft blocks using exact mc_catalog.json RGB!
      const rgb = getCatalogFallbackRgb(kind);
      if (kind.includes('stained_glass') || kind.includes('glass')) {
        px(ctx, 0, 0, `rgba(${rgb[0]},${rgb[1]},${rgb[2]},0.36)`, 16, 16);
        const edge = `rgba(${clampByte(rgb[0] * 0.82)},${clampByte(rgb[1] * 0.82)},${clampByte(rgb[2] * 0.82)},0.82)`;
        px(ctx, 0, 0, edge, 16, 1); px(ctx, 0, 15, edge, 16, 1);
        px(ctx, 0, 0, edge, 1, 16); px(ctx, 15, 0, edge, 1, 16);
        px(ctx, 2, 2, 'rgba(255,255,255,0.45)', 1, 1);
        px(ctx, 3, 2, 'rgba(255,255,255,0.28)', 1, 1);
        px(ctx, 2, 3, 'rgba(255,255,255,0.28)', 1, 1);
        px(ctx, 13, 13, 'rgba(255,255,255,0.32)', 1, 1);
        return true;
      }
      if (kind.endsWith('_trapdoor')) {
        const rim = `rgb(${clampByte(rgb[0] * 0.58)},${clampByte(rgb[1] * 0.58)},${clampByte(rgb[2] * 0.58)})`;
        const hi = `rgb(${clampByte(rgb[0] * 1.15)},${clampByte(rgb[1] * 1.15)},${clampByte(rgb[2] * 1.15)})`;
        fillGrain(ctx, rgb, 8, hashStr(kind), 6);
        px(ctx, 0, 0, rim, 16, 2); px(ctx, 0, 14, rim, 16, 2);
        px(ctx, 0, 0, rim, 2, 16); px(ctx, 14, 0, rim, 2, 16);
        px(ctx, 2, 2, hi, 12, 1);
        ctx.clearRect(3, 3, 4, 4); ctx.clearRect(9, 3, 4, 4);
        ctx.clearRect(3, 9, 4, 4); ctx.clearRect(9, 9, 4, 4);
        return true;
      }
      if (kind.endsWith('_door_top') || kind.endsWith('_door_bottom')) {
        const isTop = kind.endsWith('_door_top');
        const baseId = kind.replace(/_(top|bottom)$/, '');
        const drgb = getCatalogFallbackRgb(baseId);
        const rim = `rgb(${clampByte(drgb[0] * 0.56)},${clampByte(drgb[1] * 0.56)},${clampByte(drgb[2] * 0.56)})`;
        const panel = `rgb(${clampByte(drgb[0] * 0.78)},${clampByte(drgb[1] * 0.78)},${clampByte(drgb[2] * 0.78)})`;
        fillGrain(ctx, drgb, 8, hashStr(kind), 6);
        px(ctx, 0, 0, rim, 16, 2); px(ctx, 0, 14, rim, 16, 2);
        px(ctx, 0, 0, rim, 2, 16); px(ctx, 14, 0, rim, 2, 16);
        if (isTop) {
          ctx.clearRect(3, 3, 4, 4); ctx.clearRect(9, 3, 4, 4);
          ctx.clearRect(3, 9, 4, 4); ctx.clearRect(9, 9, 4, 4);
          return true;
        }
        px(ctx, 3, 2, panel, 10, 5); px(ctx, 3, 9, panel, 10, 5);
        px(ctx, 12, 3, '#3c3e44', 2, 2);
        return false;
      }
      if (kind === 'fire_0') {
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 2, 11, '#ea580c', 12, 5);
        px(ctx, 1, 13, '#dc2626', 14, 3);
        px(ctx, 3, 7, '#f97316', 4, 7); px(ctx, 9, 6, '#f97316', 4, 8);
        px(ctx, 5, 4, '#fb923c', 3, 9); px(ctx, 10, 3, '#fb923c', 2, 9);
        px(ctx, 4, 9, '#facc15', 3, 5); px(ctx, 9, 8, '#facc15', 3, 6);
        px(ctx, 6, 11, '#fef08a', 4, 4);
        return true;
      }
      if (kind === 'soul_fire_0') {
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 2, 11, '#0284c7', 12, 5);
        px(ctx, 1, 13, '#0369a1', 14, 3);
        px(ctx, 3, 7, '#0ea5e9', 4, 7); px(ctx, 9, 6, '#0ea5e9', 4, 8);
        px(ctx, 5, 4, '#38bdf8', 3, 9); px(ctx, 10, 3, '#38bdf8', 2, 9);
        px(ctx, 4, 9, '#67e8f9', 3, 5); px(ctx, 9, 8, '#67e8f9', 3, 6);
        px(ctx, 6, 11, '#cffafe', 4, 4);
        return true;
      }
      if (kind === 'chorus_flower') {
        fillGrain(ctx, [138, 108, 146], 10, hashStr(kind));
        px(ctx, 2, 2, '#f5eff8', 12, 12);
        px(ctx, 4, 4, '#d8c4e4', 8, 8);
        px(ctx, 6, 6, '#925ca8', 4, 4);
        return false;
      }
      if (kind === 'chorus_flower_dead') {
        fillGrain(ctx, [86, 62, 90], 10, hashStr(kind));
        px(ctx, 2, 2, '#443248', 12, 12);
        px(ctx, 4, 4, '#2d2030', 8, 8);
        px(ctx, 6, 6, '#5c4662', 4, 4);
        return false;
      }
      const frostM = /^frosted_ice_([0-3])$/.exec(kind);
      if (frostM) {
        const age = Number(frostM[1]) || 0;
        fillGrain(ctx, [142, 186, 245], 12, 510 + age);
        px(ctx, 2, 2, '#cfe7ff', 5, 2);
        if (age >= 1) { px(ctx, 5, 4, '#476894', 1, 5); px(ctx, 6, 8, '#476894', 4, 1); }
        if (age >= 2) { px(ctx, 10, 2, '#34517a', 1, 7); px(ctx, 2, 11, '#34517a', 6, 1); }
        if (age >= 3) { px(ctx, 1, 6, '#233b5c', 14, 1); px(ctx, 8, 1, '#233b5c', 1, 14); }
        return true;
      }
      const suspM = /^suspicious_(sand|gravel)_([0-3])$/.exec(kind);
      if (suspM) {
        const isGravel = suspM[1] === 'gravel';
        const d = Number(suspM[2]) || 0;
        fillGrain(ctx, isGravel ? [132, 127, 125] : [219, 207, 163], isGravel ? 18 : 11, 520 + d + (isGravel ? 10 : 0));
        const cr = isGravel ? '#4a4644' : '#8b7b52';
        for (let ci = 0; ci <= d; ci++) {
          px(ctx, 3 + ci * 3, 2 + ci * 3, cr, 3, 1);
          px(ctx, 4 + ci * 2, 5 + ci * 2, cr, 1, 3);
        }
        return false;
      }
      if (kind === 'pink_petals') {
        ctx.clearRect(0, 0, 16, 16);
        for (const [cx, cy] of [[3, 3], [10, 2], [4, 10], [11, 11]]) {
          px(ctx, cx, cy, '#f9a8d4', 4, 4);
          px(ctx, cx + 1, cy + 1, '#f472b6', 2, 2);
          px(ctx, cx + 1, cy + 1, '#fde047', 1, 1);
        }
        return true;
      }
      if (kind === 'pink_petals_stem') {
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 7, 12, '#4d7c3f', 2, 4);
        px(ctx, 6, 13, '#65a30d', 1, 2);
        return true;
      }
      if (kind === 'spore_blossom') {
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 3, 3, '#c026d3', 10, 10);
        px(ctx, 5, 5, '#e879f9', 6, 6);
        px(ctx, 6, 6, '#bef264', 4, 4);
        return true;
      }
      if (kind === 'spore_blossom_base') {
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 2, 2, '#3f6212', 12, 12);
        px(ctx, 4, 4, '#65a30d', 8, 8);
        return true;
      }
      const snifferM = /^sniffer_egg_(not|slightly|very)_cracked_(top|bottom|north|south|east|west)$/.exec(kind);
      if (snifferM) {
        const [, stage, face] = snifferM;
        fillGrain(ctx, [168, 70, 56], 11, hashStr(kind));
        if (face !== 'top' && face !== 'bottom') {
          px(ctx, 0, 5, '#3b9b88', 16, 5);
          px(ctx, 2, 6, '#52b8a4', 4, 3); px(ctx, 10, 6, '#52b8a4', 4, 3);
        } else {
          px(ctx, 4, 4, '#3b9b88', 8, 8);
        }
        if (stage !== 'not') {
          px(ctx, 6, 3, '#2d1c18', 1, 6); px(ctx, 7, 8, '#2d1c18', 3, 1);
          if (stage === 'very') {
            px(ctx, 10, 5, '#2d1c18', 1, 8); px(ctx, 3, 10, '#2d1c18', 5, 1);
          }
        }
        return false;
      }
      const dripM = /^pointed_dripstone_(up|down)_(tip_merge|tip|frustum|middle|base)$/.exec(kind);
      if (dripM) {
        const isUp = dripM[1] === 'up';
        const th = dripM[2];
        ctx.clearRect(0, 0, 16, 16);
        const wTop = th === 'base' ? 14 : (th === 'middle' ? 11 : (th === 'frustum' ? 8 : (th === 'tip_merge' ? 6 : 2)));
        const wBot = th === 'base' ? 11 : (th === 'middle' ? 8 : (th === 'frustum' ? 5 : (th === 'tip_merge' ? 6 : 7)));
        for (let y = 0; y < 16; y++) {
          const frac = isUp ? (1 - y / 15) : (y / 15);
          const w = Math.max(2, Math.round(wTop + (wBot - wTop) * frac));
          const x0 = Math.floor((16 - w) / 2);
          px(ctx, x0, y, y % 3 === 0 ? '#786256' : '#8b7365', w, 1);
          if (w >= 4) px(ctx, x0 + 1, y, '#a08778', Math.max(1, w - 3), 1);
        }
        return true;
      }
      if (kind === 'cave_vines' || kind === 'cave_vines_lit' || kind === 'cave_vines_plant' || kind === 'cave_vines_plant_lit') {
        const lit = kind.endsWith('_lit');
        const isTip = !kind.includes('_plant');
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 7, 0, '#3f6e2d', 2, isTip ? 14 : 16);
        px(ctx, 4, 2, '#558b38', 3, 4); px(ctx, 9, 5, '#558b38', 3, 4);
        px(ctx, 5, 9, '#487a30', 3, 4);
        if (lit) {
          px(ctx, 5, 4, '#f59e0b', 3, 3); px(ctx, 6, 5, '#fef08a', 1, 1);
          px(ctx, 9, 9, '#f59e0b', 3, 3); px(ctx, 10, 10, '#fef08a', 1, 1);
        }
        return true;
      }
      const catFbM = /^mob_cat_(tabby|black|red|siamese|british_shorthair|calico|persian|ragdoll|white|jellie|all_black)_(face|fur)$/.exec(kind);
      if (catFbM) {
        const [, vName, part] = catFbM;
        const pal = {
          tabby: [[210, 152, 86], '#9c6228', '#22c55e'],
          black: [[42, 42, 48], '#e5e7eb', '#facc15'],
          red: [[224, 126, 48], '#9a3412', '#22c55e'],
          siamese: [[226, 212, 188], '#574234', '#38bdf8'],
          british_shorthair: [[148, 154, 164], '#64748b', '#eab308'],
          calico: [[242, 238, 232], '#c2622a', '#22c55e'],
          persian: [[232, 206, 174], '#c29b72', '#38bdf8'],
          ragdoll: [[238, 234, 228], '#a89f96', '#60a5fa'],
          white: [[242, 244, 248], '#cbd5e1', '#38bdf8'],
          jellie: [[124, 130, 140], '#f1f5f9', '#22c55e'],
          all_black: [[24, 24, 28], '#111116', '#f97316'],
        }[vName] || [[210, 152, 86], '#9c6228', '#22c55e'];
        fillGrain(ctx, pal[0], 9, hashStr(kind));
        if (part === 'fur') {
          for (const y of [2, 7, 12]) px(ctx, 0, y, pal[1], 16, 2);
        } else {
          px(ctx, 5, 0, pal[1], 6, 3);
          px(ctx, 2, 5, pal[2], 4, 3); px(ctx, 4, 5, '#111827', 1, 3);
          px(ctx, 10, 5, pal[2], 4, 3); px(ctx, 11, 5, '#111827', 1, 3);
          px(ctx, 4, 9, vName === 'all_black' ? '#27272a' : '#f8f0e4', 8, 5);
          px(ctx, 7, 9, '#ec4899', 2, 2);
        }
        return false;
      }
      if (kind.startsWith('mob_armadillo_')) {
        fillGrain(ctx, [174, 132, 116], 10, hashStr(kind));
        if (kind.includes('shell') || kind.includes('rolled')) {
          for (const y of [2, 6, 10, 14]) px(ctx, 0, y, '#85584b', 16, 2);
          if (kind === 'mob_armadillo_rolled_front') {
            px(ctx, 2, 7, '#3f2822', 12, 4);
            px(ctx, 4, 8, '#18181b', 2, 2); px(ctx, 10, 8, '#18181b', 2, 2);
          }
        } else if (kind === 'mob_armadillo_face') {
          px(ctx, 3, 5, '#18181b', 3, 3); px(ctx, 10, 5, '#18181b', 3, 3);
          px(ctx, 5, 10, '#d6a492', 6, 4);
        }
        return false;
      }
      if (kind === 'item_fire_charge') {
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 3, 3, '#7c2d12', 10, 10);
        px(ctx, 4, 4, '#ea580c', 8, 8);
        px(ctx, 5, 5, '#f97316', 6, 6);
        px(ctx, 6, 6, '#facc15', 4, 4);
        px(ctx, 7, 7, '#fef9c3', 2, 2);
        return true;
      }
      if (kind === 'turtle_egg_slightly_cracked' || kind === 'turtle_egg_very_cracked') {
        fillGrain(ctx, [224, 222, 192], 8, hashStr(kind));
        px(ctx, 2, 4, '#4e9a62', 2, 2); px(ctx, 10, 9, '#4e9a62', 3, 2);
        px(ctx, 6, 3, '#5c5848', 1, 5); px(ctx, 7, 7, '#5c5848', 2, 1);
        if (kind === 'turtle_egg_very_cracked') {
          px(ctx, 8, 8, '#3f3d32', 1, 5); px(ctx, 3, 9, '#3f3d32', 4, 1);
          px(ctx, 11, 4, '#3f3d32', 1, 5); px(ctx, 9, 5, '#3f3d32', 2, 1);
        }
        return false;
      }
      if (kind.startsWith('armor_')) {
        const am = /^armor_(iron|diamond|gold|netherite|leather|chainmail|turtle_scute)_(helm_front|helm_top|helm_side|chest_front|chest_side|chest_arm|boot|leg_waist|leg)$/.exec(kind);
        if (am) {
          const [, mat, part] = am;
          const pal = {
            iron: [[212, 218, 224], '#94a3b8', '#f8fafc'],
            diamond: [[62, 224, 218], '#0e7490', '#a5f3fc'],
            gold: [[246, 206, 62], '#b45309', '#fef08a'],
            netherite: [[74, 68, 76], '#292524', '#a8a29e'],
            leather: [[158, 98, 60], '#6b3e24', '#c8885e'],
            chainmail: [[156, 164, 174], '#475569', '#e2e8f0'],
            turtle_scute: [[68, 162, 82], '#246632', '#9be2a0'],
          }[mat] || [[200, 205, 212], '#64748b', '#f1f5f9'];
          if (part === 'helm_front') {
            ctx.clearRect(0, 0, 16, 16);
            px(ctx, 0, 0, `rgb(${pal[0].join(',')})`, 16, 6);
            px(ctx, 0, 6, pal[1], 3, 6); px(ctx, 13, 6, pal[1], 3, 6);
            px(ctx, 6, 4, pal[1], 4, 5);
            px(ctx, 2, 1, pal[2], 12, 2);
            return true;
          }
          if (part === 'helm_side') {
            ctx.clearRect(0, 0, 16, 16);
            px(ctx, 0, 0, `rgb(${pal[0].join(',')})`, 16, 11);
            px(ctx, 0, 10, pal[1], 16, 2);
            px(ctx, 2, 2, pal[2], 10, 2);
            return true;
          }
          fillGrain(ctx, pal[0], mat === 'chainmail' ? 20 : 8, hashStr(kind));
          px(ctx, 0, 0, pal[1], 16, 2); px(ctx, 0, 14, pal[1], 16, 2);
          px(ctx, 2, 2, pal[2], 12, 2);
          if (mat === 'chainmail') {
            for (let y = 2; y < 14; y += 2) for (let x = (y & 2) ? 1 : 2; x < 15; x += 2) px(ctx, x, y, pal[1], 1, 1);
          }
          return false;
        }
      }
      if (kind.startsWith('pottery_')) {
        fillGrain(ctx, [154, 88, 62], 9, hashStr(kind));
        px(ctx, 0, 0, '#6e3b28', 16, 1); px(ctx, 0, 15, '#6e3b28', 16, 1);
        px(ctx, 0, 0, '#6e3b28', 1, 16); px(ctx, 15, 0, '#6e3b28', 1, 16);
        px(ctx, 3, 3, '#52291c', 10, 10);
        px(ctx, 5, 5, '#c48060', 6, 6);
        px(ctx, 7, 4, '#52291c', 2, 8);
        return false;
      }
      if (kind === 'torchflower_crop_stage0' || kind === 'torchflower_crop_stage1') {
        ctx.clearRect(0, 0, 16, 16);
        const st1 = kind === 'torchflower_crop_stage1';
        px(ctx, 7, st1 ? 7 : 11, '#3b7c32', 2, st1 ? 9 : 5);
        px(ctx, 5, st1 ? 9 : 12, '#4ea23e', 6, 2);
        if (st1) {
          px(ctx, 6, 4, '#f97316', 4, 4);
          px(ctx, 7, 3, '#facc15', 2, 2);
        }
        return true;
      }
      if (kind.startsWith('pitcher_crop_')) {
        ctx.clearRect(0, 0, 16, 16);
        if (kind.includes('_top_')) {
          const st4 = kind.endsWith('_4');
          px(ctx, 4, st4 ? 2 : 6, '#38bdf8', 8, st4 ? 10 : 6);
          px(ctx, 5, st4 ? 4 : 8, '#a855f7', 6, st4 ? 7 : 4);
          px(ctx, 6, 11, '#3b7c32', 4, 5);
        } else {
          const m = /_stage_(\d)$/.exec(kind);
          const st = m ? Number(m[1]) : 0;
          const h = 4 + st * 3;
          px(ctx, 6, 16 - h, '#3b7c32', 4, h);
          px(ctx, 4, 15 - Math.min(11, h), '#0ea5e9', 8, Math.max(2, st + 1));
        }
        return true;
      }
      if (kind === 'bamboo_stalk') {
        fillGrain(ctx, [118, 154, 48], 8, 285);
        px(ctx, 0, 0, '#5a8026', 16, 2); px(ctx, 0, 8, '#5a8026', 16, 1);
        px(ctx, 2, 2, '#92bc44', 4, 14);
        return false;
      }
      if (kind === 'bamboo_small_leaves' || kind === 'bamboo_large_leaves' || kind === 'bamboo_stage0') {
        ctx.clearRect(0, 0, 16, 16);
        if (kind === 'bamboo_stage0') {
          px(ctx, 7, 8, '#6ca430', 2, 8);
          px(ctx, 5, 6, '#84bc3c', 6, 3);
        } else {
          const big = kind === 'bamboo_large_leaves';
          px(ctx, 2, 3, '#548e28', big ? 12 : 9, big ? 4 : 3);
          px(ctx, 4, 9, '#6ca634', big ? 10 : 8, big ? 4 : 3);
          px(ctx, 6, 2, '#86be42', 4, 2);
        }
        return true;
      }
      const cropStageM = /^(wheat|carrots|potatoes|beetroots|nether_wart|sweet_berry_bush)_stage(\d+)$/.exec(kind);
      if (cropStageM) {
        const [, cropName, stStr] = cropStageM;
        const st = Number(stStr) || 0;
        const maxSt = cropName === 'wheat' ? 7 : (cropName === 'nether_wart' ? 2 : 3);
        const frac = (st + 1) / (maxSt + 1);
        const h = Math.max(3, Math.round(4 + frac * 11));
        const y0 = 16 - h;
        ctx.clearRect(0, 0, 16, 16);
        if (cropName === 'nether_wart') {
          const stem = '#7f1d1d', cap = '#b91c1c', hi = '#ef4444';
          for (const sx of [3, 8, 12]) {
            px(ctx, sx, y0 + 2, stem, 2, h - 2);
            px(ctx, sx - 1, y0, cap, 4, Math.min(4, Math.max(2, Math.round(h * 0.45))));
            px(ctx, sx, y0, hi, 2, 1);
          }
        } else if (cropName === 'sweet_berry_bush') {
          const leaf = '#2f5e2c', leafHi = '#437c3b';
          const bw = Math.round(6 + frac * 8);
          const bx0 = Math.floor((16 - bw) / 2);
          px(ctx, bx0, y0, leaf, bw, h);
          px(ctx, bx0 + 1, y0 + 1, leafHi, Math.max(2, bw - 2), Math.max(2, h - 3));
          if (st >= 2) {
            const berries = st >= 3 ? [[4, 5], [10, 4], [7, 8], [11, 10], [4, 11]] : [[5, 7], [10, 9]];
            for (const [bx, by] of berries) px(ctx, bx, by, '#dc2626', 2, 2);
          }
        } else if (cropName === 'wheat') {
          const stalk = st >= 6 ? '#c8a642' : (st >= 4 ? '#9ca842' : '#4f8c32');
          const tip = st >= 7 ? '#e6c85c' : (st >= 5 ? '#b8b048' : '#66ab3c');
          for (const sx of [2, 5, 8, 11, 13]) {
            px(ctx, sx, y0 + 2, stalk, 1, h - 2);
            px(ctx, sx, y0, tip, 2, Math.min(4, Math.max(2, Math.round(h * 0.35))));
          }
        } else {
          const leaf = '#4b8c32', leafHi = '#68ad44';
          for (const sx of [2, 6, 10, 13]) {
            px(ctx, sx, y0, leaf, 2, h);
            px(ctx, sx, y0 + 1, leafHi, 1, Math.max(1, h - 3));
          }
          if (st >= maxSt) {
            const rootCol = cropName === 'carrots' ? '#f97316' : (cropName === 'beetroots' ? '#9f1239' : '#d4a656');
            px(ctx, 3, 13, rootCol, 3, 3); px(ctx, 10, 13, rootCol, 3, 3);
          }
        }
        return true;
      }
      if (kind.includes('planks')) {
        fillGrain(ctx, rgb, 10, hashStr(kind), 14);
        const seam = `rgb(${clampByte(rgb[0] * 0.68)},${clampByte(rgb[1] * 0.68)},${clampByte(rgb[2] * 0.68)})`;
        const hi = `rgb(${clampByte(rgb[0] * 1.12)},${clampByte(rgb[1] * 1.12)},${clampByte(rgb[2] * 1.12)})`;
        for (const y of [0, 4, 8, 12]) {
          px(ctx, 0, y, seam, 16, 1);
          px(ctx, 0, y + 1, hi, 16, 1);
        }
        px(ctx, 6, 0, seam, 1, 4); px(ctx, 11, 4, seam, 1, 4);
        px(ctx, 4, 8, seam, 1, 4); px(ctx, 13, 12, seam, 1, 4);
        return false;
      }
      if (kind.includes('bricks') || kind.includes('tiles')) {
        // Large 2-course stone masonry for stone/end/quartz/tuff/prismarine/blackstone/mud/resin bricks;
        // 4-course masonry for nether bricks & tiles!
        const isSmallTile = kind.includes('tile') || kind.includes('nether_brick');
        fillGrain(ctx, rgb, 8, hashStr(kind), 4);
        const mortar = `rgb(${clampByte(rgb[0] * 0.56)},${clampByte(rgb[1] * 0.56)},${clampByte(rgb[2] * 0.56)})`;
        const hi = `rgb(${clampByte(rgb[0] * 1.18)},${clampByte(rgb[1] * 1.18)},${clampByte(rgb[2] * 1.18)})`;
        if (isSmallTile) {
          for (const y of [0, 4, 8, 12]) px(ctx, 0, y, mortar, 16, 1);
          for (let row = 0; row < 4; row++) {
            const off = (row % 2) * 4;
            px(ctx, (off + 0) % 16, row * 4, mortar, 1, 4);
            px(ctx, (off + 8) % 16, row * 4, mortar, 1, 4);
            px(ctx, (off + 1) % 16, row * 4 + 1, hi, 6, 1);
          }
        } else {
          px(ctx, 0, 7, mortar, 16, 1); px(ctx, 0, 15, mortar, 16, 1);
          px(ctx, 7, 0, mortar, 1, 8); px(ctx, 15, 8, mortar, 1, 8);
          px(ctx, 0, 0, hi, 7, 1); px(ctx, 8, 0, hi, 8, 1);
          px(ctx, 0, 8, hi, 15, 1);
        }
        return false;
      }
      if (kind.includes('log_top') || kind.includes('stem_top')) {
        fillGrain(ctx, rgb, 8, hashStr(kind));
        const ring = `rgb(${clampByte(rgb[0] * 0.72)},${clampByte(rgb[1] * 0.72)},${clampByte(rgb[2] * 0.72)})`;
        px(ctx, 0, 0, ring, 16, 2); px(ctx, 0, 14, ring, 16, 2);
        px(ctx, 0, 0, ring, 2, 16); px(ctx, 14, 0, ring, 2, 16);
        px(ctx, 4, 4, ring, 8, 1); px(ctx, 4, 11, ring, 8, 1);
        px(ctx, 4, 4, ring, 1, 8); px(ctx, 11, 4, ring, 1, 8);
        return false;
      }
      if (kind.includes('leaves')) {
        // Multi-tone lush leaf clusters with real transparent cutout holes
        const seed = hashStr(kind);
        const dark = `rgb(${clampByte(rgb[0] * 0.62)},${clampByte(rgb[1] * 0.62)},${clampByte(rgb[2] * 0.62)})`;
        const mid = `rgb(${clampByte(rgb[0])},${clampByte(rgb[1])},${clampByte(rgb[2])})`;
        const hi = `rgb(${clampByte(rgb[0] * 1.24)},${clampByte(rgb[1] * 1.24)},${clampByte(rgb[2] * 1.24)})`;
        for (let y = 0; y < 16; y++) {
          for (let x = 0; x < 16; x++) {
            const h1 = hash2d(x, y, seed);
            const h2 = hash2d(x >> 1, y >> 1, seed + 17);
            if (h1 > 0.78 && h2 > 0.38) continue; // real cutout hole
            const col = h1 < 0.28 ? dark : (h1 > 0.60 ? hi : mid);
            px(ctx, x, y, col, 1, 1);
          }
        }
        return true;
      }
      if (kind.startsWith('trial_spawner_')) {
        const isOminous = kind.includes('ominous');
        const isActive = kind.includes('active') || kind.includes('ejecting');
        const isTop = kind.includes('_top');
        const isBottom = kind.includes('_bottom');
        const frame = isOminous ? '#243c44' : '#3a4652';
        const trim = isOminous ? '#2d7a78' : '#b8683a';
        const glow = isOminous ? '#22d3ee' : '#f59e0b';
        const glowHi = isOminous ? '#a5f3fc' : '#fef08a';
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 0, 0, frame, 16, 16);
        px(ctx, 0, 0, trim, 16, 2); px(ctx, 0, 14, trim, 16, 2);
        px(ctx, 0, 0, trim, 2, 16); px(ctx, 14, 0, trim, 2, 16);
        if (!isBottom) {
          ctx.clearRect(3, 3, 10, 10);
          px(ctx, 2, 2, frame, 12, 1); px(ctx, 2, 13, frame, 12, 1);
          px(ctx, 2, 2, frame, 1, 12); px(ctx, 13, 2, frame, 1, 12);
          px(ctx, 7, 2, frame, 2, 12); px(ctx, 2, 7, frame, 12, 2);
          if (isActive) {
            px(ctx, 4, 4, glow, 3, 3); px(ctx, 9, 4, glow, 3, 3);
            px(ctx, 4, 9, glow, 3, 3); px(ctx, 9, 9, glow, 3, 3);
            if (kind.includes('ejecting') || isTop) {
              px(ctx, 5, 5, glowHi, 6, 6);
            }
          }
        } else {
          px(ctx, 3, 3, '#1e252e', 10, 10);
        }
        return !isBottom;
      }
      if (kind.startsWith('vault_')) {
        const isOminous = kind.includes('ominous');
        const isOn = kind.includes('_on') || kind.includes('ejecting');
        const isFront = kind.includes('_front');
        const isEject = kind.includes('ejecting');
        const base = isOminous ? '#1e3038' : '#353d46';
        const trim = isOminous ? '#2b8a82' : '#c07040';
        const glow = isOminous ? '#22d3ee' : '#f59e0b';
        const glowHi = isOminous ? '#cffafe' : '#fef08a';
        ctx.clearRect(0, 0, 16, 16);
        px(ctx, 0, 0, base, 16, 16);
        px(ctx, 0, 0, trim, 16, 2); px(ctx, 0, 14, trim, 16, 2);
        px(ctx, 0, 0, trim, 2, 16); px(ctx, 14, 0, trim, 2, 16);
        if (isFront) {
          px(ctx, 3, 3, '#121820', 10, 10);
          px(ctx, 4, 4, isOn ? glow : '#2b333d', 3, 3);
          px(ctx, 9, 4, isOn ? glow : '#2b333d', 3, 3);
          px(ctx, 6, 9, '#0a0e14', 4, 4);
          px(ctx, 7, 10, isOn ? glowHi : '#475569', 2, 2);
          if (isEject) px(ctx, 4, 8, glowHi, 8, 2);
        } else if (kind.includes('_side')) {
          ctx.clearRect(3, 3, 10, 10);
          px(ctx, 7, 2, base, 2, 12); px(ctx, 2, 7, base, 12, 2);
          if (isOn) {
            px(ctx, 5, 5, glow, 6, 6);
            px(ctx, 6, 6, glowHi, 4, 4);
          }
        } else if (kind.includes('_top')) {
          px(ctx, 3, 3, '#192028', 10, 10);
          if (isEject) px(ctx, 5, 5, glowHi, 6, 6);
          else px(ctx, 5, 5, trim, 6, 6);
        } else {
          px(ctx, 3, 3, '#1c222a', 10, 10);
        }
        return kind.includes('_side');
      }
      fillGrain(ctx, rgb, 10, hashStr(kind), kind.includes('log') ? 0 : 4);
      const border = `rgb(${clampByte(rgb[0] * 0.78)},${clampByte(rgb[1] * 0.78)},${clampByte(rgb[2] * 0.78)})`;
      px(ctx, 0, 0, border, 16, 1); px(ctx, 0, 15, border, 16, 1);
      px(ctx, 0, 0, border, 1, 16); px(ctx, 15, 0, border, 1, 16);
      return false;
    }
  }
}

// ============================================================================
// Full-resolution entity sheets (`sheet:<name>`): whole Mojang skins kept at native size so a model part
// can address any face by its exact texOffs rectangle (`sheet:<name>#x,y,w,h[,flags]`, flags: h = flip U, v = flip V).
// ============================================================================
const HORSE_SHEET_FILES = {
  white: 'horse_white', creamy: 'horse_creamy', chestnut: 'horse_chestnut', brown: 'horse_brown',
  black: 'horse_black', gray: 'horse_gray', dark_brown: 'horse_darkbrown',
};
const HORSE_MARKING_FILES = {
  white: 'horse_markings_white', white_field: 'horse_markings_whitefield',
  white_dots: 'horse_markings_whitedots', black_dots: 'horse_markings_blackdots',
};
const HORSE_COAT_RGB = {
  white: [222, 222, 222], creamy: [200, 158, 104], chestnut: [150, 82, 44], brown: [104, 66, 40],
  black: [44, 42, 46], gray: [122, 122, 126], dark_brown: [66, 44, 32],
};
const LLAMA_COAT_RGB = { creamy: [214, 190, 148], white: [224, 221, 214], brown: [112, 78, 52], gray: [126, 126, 128] };
const STATIC_SHEETS = {
  donkey: { path: 'entity/horse/donkey', size: [64, 64] },
  mule: { path: 'entity/horse/mule', size: [64, 64] },
  camel: { path: 'entity/camel/camel', size: [128, 128] },
  tadpole: { path: 'entity/tadpole/tadpole', size: [16, 16] },
  wandering_trader: { path: 'entity/wandering_trader', size: [64, 64] },
  vindicator: { path: 'entity/illager/vindicator', size: [64, 64] },
  horse_armor_leather: { path: 'entity/equipment/horse_body/leather', size: [64, 64], tint: [0xa0, 0x65, 0x40] },
  horse_armor_iron: { path: 'entity/equipment/horse_body/iron', size: [64, 64] },
  horse_armor_gold: { path: 'entity/equipment/horse_body/gold', size: [64, 64] },
  horse_armor_diamond: { path: 'entity/equipment/horse_body/diamond', size: [64, 64] },
  bat: { path: 'entity/bat', size: [32, 32] },
  llama_spit: { path: 'entity/llama/spit', size: [64, 32] },
  bell: { path: 'entity/bell/bell_body', size: [32, 32] },
  conduit_base: { path: 'entity/conduit/base', size: [32, 16] },
  conduit_cage: { path: 'entity/conduit/cage', size: [32, 16] },
  conduit_wind: { path: 'entity/conduit/wind', size: [64, 704] },
  beacon_beam: { path: 'entity/beacon_beam', size: [16, 16] },
  shulker: { path: 'entity/shulker/shulker', size: [64, 64] },
};


/**
 * `win:<sheet>@x,y` is the 16x16 window of an entity sheet at (x, y). Block models that use entity sheets (beds, bells,
 * conduits, open shulker boxes) address their faces through these windows, so no texel is ever rescaled.
 */
function parseSheetWindow(kind) {
  const at = kind.indexOf('@');
  const [x, y] = kind.slice(at + 1).split(',').map(Number);
  return { sheetKind: `sheet:${kind.slice('win:'.length, at)}`, x, y };
}

function resolveWindowSpec(kind) {
  const { sheetKind, x, y } = parseSheetWindow(kind);
  const s = resolveSheetSpec(sheetKind);
  if (!s) return null;
  return { path: s.path, crop: [x, y, 16, 16], sheet: s.sheetSize, transparent: true };
}

function drawProceduralWindow(kind, ctx) {
  const { sheetKind, x, y } = parseSheetWindow(kind);
  const s = resolveSheetSpec(sheetKind);
  ctx.clearRect(0, 0, 16, 16);
  if (!s) return true;
  const c = document.createElement('canvas');
  c.width = s.sheetSize[0];
  c.height = s.sheetSize[1];
  drawProceduralSheet(sheetKind, c.getContext('2d'));
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(c, x, y, 16, 16, 0, 0, 16, 16);
  return true;
}

function resolveSheetSpec(kind) {
  const name = kind.slice('sheet:'.length);
  const hm = /^horse_([a-z_]+?)(?:\+([a-z_]+))?$/.exec(name);
  if (hm && HORSE_SHEET_FILES[hm[1]]) {
    const ov = hm[2] && HORSE_MARKING_FILES[hm[2]];
    return {
      path: `entity/horse/${HORSE_SHEET_FILES[hm[1]]}`,
      ...(ov ? { overlay: `entity/horse/${ov}` } : {}),
      sheetSize: [64, 64],
      transparent: true,
    };
  }
  if (LLAMA_COAT_RGB[name.slice('llama_'.length)]) return { path: `entity/llama/${name.slice(6)}`, sheetSize: [128, 64], transparent: true };
  if (name.startsWith('llama_carpet_')) {
    const color = name.slice('llama_carpet_'.length);
    return { path: `entity/equipment/llama_body/${color === 'trader' ? 'trader_llama' : color}`, sheetSize: [128, 64], transparent: true };
  }
  if (name.startsWith('bed_')) return { path: `entity/bed/${name.slice(4)}`, sheetSize: [64, 64], transparent: true };
  if (name.startsWith('shulker_') && SHULKER_COLORS.has(name.slice(8))) {
    return { path: `entity/shulker/${name}`, sheetSize: [64, 64], transparent: true };
  }
  const s = STATIC_SHEETS[name];
  if (!s) return null;
  return { path: s.path, sheetSize: s.size, transparent: true, ...(s.tint ? { tint: s.tint } : {}) };
}

/** Paint one Mojang box layout (texOffs u,v + w,h,d) with per-face shade and pixel grain. */
function sheetBox(ctx, u, v, w, h, d, rgb, { grain = 9, seed = 1, skip = '' } = {}) {
  const faces = [
    ['t', u + d, v, w, d, 1.06], ['b', u + d + w, v, w, d, 0.70],
    ['r', u, v + d, d, h, 0.94], ['f', u + d, v + d, w, h, 1.0],
    ['l', u + d + w, v + d, d, h, 0.94], ['k', u + 2 * d + w, v + d, w, h, 0.88],
  ];
  for (const [id, fx, fy, fw, fh, sh] of faces) {
    if (skip.includes(id)) continue;
    for (let y = fy; y < fy + fh; y++) {
      for (let x = fx; x < fx + fw; x++) {
        const n = (hash2d(x, y, seed) - 0.5) * 2 * grain;
        ctx.fillStyle = `rgb(${clampByte(rgb[0] * sh + n)},${clampByte(rgb[1] * sh + n)},${clampByte(rgb[2] * sh + n)})`;
        ctx.fillRect(x, y, 1, 1);
      }
    }
  }
}

function drawEquineSheet(ctx, coat, { mane, muzzle, hoof, donkey = false, marking = null }) {
  const scale = (c, k) => [c[0] * k, c[1] * k, c[2] * k];
  sheetBox(ctx, 0, 32, 10, 10, 22, coat, { seed: 11 });
  sheetBox(ctx, 0, 35, 4, 12, 7, scale(coat, 0.96), { seed: 12 });
  sheetBox(ctx, 0, 13, 6, 5, 7, coat, { seed: 13 });
  sheetBox(ctx, 0, 25, 4, 5, 5, muzzle, { seed: 14 });
  sheetBox(ctx, 48, 21, 4, 11, 4, scale(coat, 0.95), { seed: 15 });
  sheetBox(ctx, 42, 36, 3, 14, 4, mane, { seed: 16 });
  sheetBox(ctx, 56, 36, 2, 16, 2, mane, { seed: 17 });
  if (donkey) {
    sheetBox(ctx, 0, 12, 2, 7, 1, scale(coat, 0.9), { seed: 18 });
    px(ctx, 32, 32, 'rgb(190,182,168)', 10, 20);
  } else {
    sheetBox(ctx, 19, 16, 2, 3, 1, scale(coat, 0.9), { seed: 18 });
  }
  px(ctx, 48, 34, hoof, 16, 2);
  px(ctx, 56, 21, hoof, 4, 4);
  // Eyes sit on both head sides against the face edge, nostrils on the muzzle front
  px(ctx, 4, 21, '#f4f4f4', 1, 1); px(ctx, 5, 21, '#101014', 1, 1);
  px(ctx, 15, 21, '#101014', 1, 1); px(ctx, 16, 21, '#f4f4f4', 1, 1);
  px(ctx, 5, 33, 'rgba(20,14,12,0.75)', 1, 1); px(ctx, 8, 33, 'rgba(20,14,12,0.75)', 1, 1);
  if (marking) {
    const col = marking === 'black_dots' ? 'rgba(20,18,20,0.92)' : 'rgba(246,246,246,0.94)';
    if (marking === 'white') { px(ctx, 9, 20, col, 2, 4); px(ctx, 48, 31, col, 16, 3); }
    else if (marking === 'white_field') { px(ctx, 9, 20, col, 2, 5); px(ctx, 4, 56, col, 14, 8); px(ctx, 36, 54, col, 12, 9); px(ctx, 48, 29, col, 16, 5); }
    else for (let i = 0; i < 46; i++) px(ctx, (hash2d(i, 3, 61) * 62) | 0, 33 + ((hash2d(i, 7, 62) * 30) | 0), col, 1 + (i % 2), 1 + (i % 3 === 0 ? 1 : 0));
  }
  // Saddle seat, girth, bridle straps and reins
  sheetBox(ctx, 26, 0, 10, 9, 9, [124, 72, 38], { seed: 19, skip: 'bflrk' });
  px(ctx, 26, 9, '#5a3216', 38, 2); px(ctx, 30, 11, '#7c4a24', 1, 5); px(ctx, 49, 11, '#7c4a24', 1, 5);
  px(ctx, 29, 15, '#9aa0a8', 3, 2); px(ctx, 48, 15, '#9aa0a8', 3, 2);
  for (const [x, y, w, h] of [[1, 10, 24, 1], [7, 7, 1, 5], [12, 7, 1, 5], [19, 4, 12, 1]]) px(ctx, x, y, '#6b3c1c', w, h);
  px(ctx, 29, 7, '#8d939c', 6, 2);
  px(ctx, 32, 19, '#5a3216', 32, 1);
  if (donkey) {
    sheetBox(ctx, 26, 21, 8, 8, 3, [150, 102, 44], { seed: 20 });
    px(ctx, 26, 27, '#3a2410', 22, 1); px(ctx, 32, 26, '#b9bec6', 2, 3);
  }
}

function drawLlamaSheet(ctx, coat) {
  const shade = (k) => [coat[0] * k, coat[1] * k, coat[2] * k];
  const css = (c) => `rgb(${c.map((v) => clampByte(v)).join(',')})`;
  const pale = [coat[0] * 0.45 + 130, coat[1] * 0.45 + 124, coat[2] * 0.45 + 112];
  sheetBox(ctx, 29, 0, 12, 18, 10, coat, { seed: 101, grain: 11 });
  sheetBox(ctx, 0, 14, 8, 18, 6, coat, { seed: 102, grain: 11 });
  sheetBox(ctx, 29, 29, 4, 14, 4, shade(0.92), { seed: 103 });
  sheetBox(ctx, 0, 0, 4, 4, 9, pale, { seed: 104, grain: 6 });
  sheetBox(ctx, 17, 0, 3, 3, 2, shade(0.9), { seed: 105, grain: 6 });
  px(ctx, 20, 3, css([196, 146, 130]), 1, 2);
  // Shaggy locks: short strands of darker and lighter wool on the neck and body
  for (const [x0, y0, w, h, n, s] of [[29, 10, 44, 18, 92, 106], [0, 26, 28, 12, 44, 107]]) {
    for (let i = 0; i < n; i++) {
      const x = x0 + ((hash2d(i, 1, s) * w) | 0);
      const len = 2 + ((hash2d(i, 2, s) * 3) | 0);
      const y = y0 + ((hash2d(i, 3, s) * (h - len)) | 0);
      px(ctx, x, y, css(shade(hash2d(i, 4, s) < 0.6 ? 0.82 : 1.12)), 1, len);
    }
  }
  // Long lashes, dark eyes beside the muzzle, nostrils and mouth
  for (const [x, dx] of [[6, 1], [12, 0]]) {
    px(ctx, x, 21, css(shade(0.62)), 2, 1);
    px(ctx, x, 22, '#f2efe8', 2, 1);
    px(ctx, x + dx, 22, '#15120f', 1, 2);
  }
  px(ctx, 9, 9, '#4a3630', 1, 1); px(ctx, 12, 9, '#4a3630', 1, 1);
  px(ctx, 10, 11, '#7a5a50', 2, 1);
  // Two-toed feet
  px(ctx, 29, 45, '#4b3d33', 16, 2); px(ctx, 37, 29, '#3c3028', 4, 4);
  for (const x of [35, 43]) px(ctx, x, 45, '#2a211b', 1, 2);
  // Woven side baskets with a leather strap
  for (const v of [28, 41]) {
    sheetBox(ctx, 45, v, 8, 8, 3, [146, 100, 48], { seed: 108 + v, grain: 10 });
    for (let y = v + 4; y < v + 11; y += 2) px(ctx, 45, y, '#7a4f22', 22, 1);
    px(ctx, 51, v + 3, '#3a2410', 2, 8); px(ctx, 51, v + 6, '#c9ced4', 2, 2);
  }
}

/** Blanket over the back of a llama: dyed wool with a woven border, a zigzag and a fringe. */
function drawLlamaCarpetSheet(ctx, color) {
  const trader = color === 'trader';
  const rgb = trader ? [44, 82, 158] : CONCRETE_PALETTE[color] || CONCRETE_PALETTE.white;
  const css = (k) => `rgb(${rgb.map((v) => clampByte(v * k)).join(',')})`;
  const light = trader ? '#e0b040' : `rgb(${rgb.map((v) => clampByte(v * 0.55 + 112)).join(',')})`;
  const dark = trader ? '#8e2420' : css(0.58);
  // The box lies on its belly: face (61,10) is the back, and the side faces touch it at their outer edge.
  const cloth = (x, y, w, h, seed) => {
    for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) px(ctx, i, j, css(0.92 + hash2d(i, j, seed) * 0.16), 1, 1);
  };
  cloth(61, 12, 12, 14, 121); cloth(29, 12, 7, 14, 122); cloth(54, 12, 7, 14, 123);
  for (const y of [12, 25]) { px(ctx, 61, y, dark, 12, 1); px(ctx, 29, y, dark, 7, 1); px(ctx, 54, y, dark, 7, 1); }
  for (const y of [14, 23]) { px(ctx, 61, y, light, 12, 1); px(ctx, 29, y, light, 7, 1); px(ctx, 54, y, light, 7, 1); }
  for (let i = 0; i < 12; i++) {
    px(ctx, 61 + i, 17 + Math.abs((i % 4) - 2), light, 1, 1);
    px(ctx, 61 + i, 20 - Math.abs((i % 4) - 2) + 1, dark, 1, 1);
  }
  for (const x of [35, 54]) for (let y = 12; y < 26; y++) px(ctx, x, y, y % 2 ? light : dark, 1, 1);
  for (const x of [32, 57]) for (let y = 16; y < 22; y += 2) px(ctx, x, y, light, 1, 1);
}

function drawProceduralSheet(kind, ctx) {
  const name = kind.slice('sheet:'.length);
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  if (name.startsWith('llama_carpet_')) { drawLlamaCarpetSheet(ctx, name.slice('llama_carpet_'.length)); return true; }
  if (LLAMA_COAT_RGB[name.slice('llama_'.length)]) { drawLlamaSheet(ctx, LLAMA_COAT_RGB[name.slice('llama_'.length)]); return true; }
  if (name === 'llama_spit') {
    sheetBox(ctx, 0, 0, 2, 2, 2, [214, 236, 232], { seed: 131, grain: 14 });
    return true;
  }
  if (name === 'bat') {
    const fur = [84, 62, 48];
    sheetBox(ctx, 0, 0, 3, 5, 2, fur, { seed: 141 });
    sheetBox(ctx, 0, 7, 4, 3, 2, fur, { seed: 142 });
    px(ctx, 3, 9, '#0e0b0a', 1, 1); px(ctx, 4, 9, '#0e0b0a', 1, 1);
    px(ctx, 2, 10, '#6d4c3a', 4, 1); px(ctx, 3, 11, '#e9e2d6', 1, 1); px(ctx, 4, 11, '#3b2a22', 1, 1);
    px(ctx, 3, 3, '#a58466', 1, 3);
    // Ears, wings and feet are flat: only front (left) and back (right) of each box are painted
    for (const [x, y, w, h, rgb, pts] of [
      [1, 15, 3, 5, [92, 64, 52], 'ear'], [8, 15, 3, 5, [92, 64, 52], 'ear'],
      [12, 0, 2, 7, [58, 44, 40], ''], [16, 0, 6, 8, [58, 44, 40], 'tipR'],
      [12, 7, 2, 7, [58, 44, 40], ''], [16, 8, 6, 8, [58, 44, 40], 'tipL'],
      [16, 16, 3, 2, [46, 34, 30], 'feet'],
    ]) {
      for (const back of [0, 1]) for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
        const c = back ? w - 1 - i : i;
        const outer = pts === 'tipR' ? w - 1 - c : c;
        if (pts === 'ear' && j === 0 && c !== 1) continue;
        if (pts === 'feet' && c === 1) continue;
        if (pts.startsWith('tip') && (j >= h - 1 - (outer % 3 === 1 ? 1 : 0) - (outer >> 1) || (outer === 5 && j < 1))) continue;
        const bone = (j === 0 && pts !== 'ear' && pts !== 'feet') || (pts.startsWith('tip') && outer % 3 === 0);
        const k = (bone ? 1.45 : pts === 'ear' && c === 1 ? 1.35 : 1) + (hash2d(x + i, y + j, 143) - 0.5) * 0.2;
        px(ctx, x + back * w + i, y + j, `rgb(${rgb.map((v) => clampByte(v * k)).join(',')})`, 1, 1);
      }
    }
    return true;
  }
  const hm = /^horse_([a-z_]+?)(?:\+([a-z_]+))?$/.exec(name);
  if (hm && HORSE_COAT_RGB[hm[1]]) {
    const coat = HORSE_COAT_RGB[hm[1]];
    const light = hm[1] === 'white' || hm[1] === 'creamy';
    drawEquineSheet(ctx, coat, {
      mane: light ? [236, 232, 222] : [34, 28, 26],
      muzzle: [coat[0] * 0.78, coat[1] * 0.78, coat[2] * 0.80],
      hoof: 'rgb(74,58,48)',
      marking: hm[2] || null,
    });
    return true;
  }
  if (name === 'donkey') {
    drawEquineSheet(ctx, [122, 106, 92], { mane: [30, 28, 28], muzzle: [206, 200, 190], hoof: 'rgb(58,50,44)', donkey: true });
    return true;
  }
  if (name === 'mule') {
    drawEquineSheet(ctx, [88, 56, 38], { mane: [26, 20, 18], muzzle: [182, 160, 138], hoof: 'rgb(46,38,34)', donkey: true });
    return true;
  }
  if (name.startsWith('horse_armor_')) {
    const rgb = { leather: [160, 101, 64], iron: [196, 198, 202], gold: [238, 196, 62], diamond: [82, 214, 206] }[name.slice(12)] || [196, 198, 202];
    sheetBox(ctx, 0, 32, 10, 10, 22, rgb, { seed: 31, grain: 12, skip: 'b' });
    ctx.clearRect(0, 60, 64, 4);
    px(ctx, 22, 38, '#26262c', 10, 12); px(ctx, 5, 54, '#26262c', 10, 7); px(ctx, 39, 54, '#26262c', 10, 7);
    sheetBox(ctx, 0, 13, 6, 5, 7, rgb, { seed: 32, grain: 12, skip: 'bk' });
    ctx.clearRect(3, 21, 2, 2); ctx.clearRect(15, 21, 2, 2);
    sheetBox(ctx, 0, 25, 4, 5, 5, rgb, { seed: 33, grain: 12, skip: 'brlk' });
    sheetBox(ctx, 48, 21, 4, 4, 4, rgb, { seed: 34, grain: 12, skip: 'b' });
    return true;
  }
  if (name === 'camel') {
    const c = [226, 166, 84];
    const dk = [204, 142, 64];
    sheetBox(ctx, 0, 25, 15, 12, 27, c, { seed: 41 });
    sheetBox(ctx, 74, 0, 9, 5, 11, dk, { seed: 42 });
    px(ctx, 122, 0, 'rgb(150,98,44)', 3, 14);
    sheetBox(ctx, 60, 24, 7, 8, 19, c, { seed: 43 });
    sheetBox(ctx, 21, 0, 7, 14, 7, c, { seed: 44 });
    sheetBox(ctx, 50, 0, 5, 5, 6, [214, 160, 92], { seed: 45 });
    sheetBox(ctx, 45, 0, 3, 1, 2, dk, { seed: 46 });
    sheetBox(ctx, 67, 0, 3, 1, 2, dk, { seed: 46 });
    for (const [u, v] of [[58, 16], [94, 16], [0, 0], [0, 26]]) {
      sheetBox(ctx, u, v, 5, 21, 5, dk, { seed: 47 + u });
      px(ctx, u, v + 23, 'rgb(112,84,58)', 20, 3);
    }
    px(ctx, 25, 11, '#2a1c12', 2, 1); px(ctx, 36, 11, '#2a1c12', 2, 1);
    px(ctx, 57, 7, '#5a3c22', 1, 1); px(ctx, 59, 7, '#5a3c22', 1, 1);
    // Saddle blanket, cushion, bridle and reins (lower half of the sheet)
    const red = [196, 84, 30];
    sheetBox(ctx, 92, 114, 7, 3, 11, red, { seed: 51, skip: 'b' });
    sheetBox(ctx, 74, 64, 9, 5, 11, red, { seed: 52, skip: 'b' });
    px(ctx, 27, 100, 'rgb(196,84,30)', 15, 11);
    px(ctx, 0, 117, 'rgb(150,60,22)', 84, 2); px(ctx, 8, 116, 'rgb(150,60,22)', 2, 12); px(ctx, 58, 116, 'rgb(150,60,22)', 2, 12);
    px(ctx, 60, 108, 'rgb(150,60,22)', 52, 1); px(ctx, 21, 78, 'rgb(150,60,22)', 28, 1); px(ctx, 50, 72, 'rgb(150,60,22)', 22, 1);
    px(ctx, 74, 70, '#9aa0a8', 6, 4);
    px(ctx, 98, 58, 'rgb(150,60,22)', 30, 1); px(ctx, 84, 63, 'rgb(150,60,22)', 7, 1);
    return true;
  }
  if (name === 'bell') {
    sheetBox(ctx, 0, 0, 6, 7, 6, [236, 190, 52], { seed: 81 });
    sheetBox(ctx, 0, 13, 8, 2, 8, [218, 168, 40], { seed: 82 });
    px(ctx, 0, 6, '#f8dc74', 24, 1);
    px(ctx, 0, 22, '#a8781c', 32, 1);
    return true;
  }
  if (name === 'conduit_base') {
    sheetBox(ctx, 0, 0, 6, 6, 6, [160, 138, 112], { seed: 83 });
    for (let i = 0; i < 4; i++) px(ctx, 2 + i * 6, 8, '#5c4a3a', 2, 2);
    return true;
  }
  if (name === 'conduit_cage') {
    sheetBox(ctx, 0, 0, 8, 8, 8, [150, 128, 104], { seed: 84 });
    for (const [x, y] of [[8, 0], [16, 0], [0, 8], [8, 8], [16, 8], [24, 8]]) ctx.clearRect(x + 2, y + 2, 4, 4);
    return true;
  }
  if (name === 'conduit_wind') {
    for (let f = 0; f < 22; f++) {
      for (let s = 0; s < 18; s++) {
        const y = f * 32 + 16 + ((s * 7) % 16);
        const x = (s * 11 + f * 3) % 64;
        const w = 5 + (s % 4) * 3;
        ctx.fillStyle = s % 3 === 0 ? 'rgba(196,240,250,0.85)' : 'rgba(110,196,224,0.6)';
        ctx.fillRect(x, y, Math.min(w, 64 - x), 1);
        if (x + w > 64) ctx.fillRect(0, y, x + w - 64, 1);
      }
    }
    return true;
  }
  if (name === 'beacon_beam') {
    for (let y = 0; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        const edge = x < 2 || x > 13 ? 0.78 : 1;
        const v = Math.round((214 + 41 * hash2d(x >> 1, y >> 2, 85)) * edge);
        px(ctx, x, y, `rgb(${v},${v},${v})`, 1, 1);
      }
    }
    return false;
  }
  if (name.startsWith('bed_')) {
    const rgb = WOOL_PALETTE[`${name.slice(4)}_wool`] || [161, 39, 34];
    const wood = [162, 130, 78];
    for (const v of [0, 22]) {
      sheetBox(ctx, 0, v, 16, 16, 6, rgb, { seed: 86 + v });
      // Lower half of every side and the whole underside are the wooden frame
      const plank = (x, y, w, h) => {
        for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) {
          const n = (hash2d(i, j, 88) - 0.5) * 16;
          px(ctx, i, j, `rgb(${wood[0] + n | 0},${wood[1] + n | 0},${wood[2] + n | 0})`, 1, 1);
        }
      };
      plank(0, v + 6, 3, 16); plank(25, v + 6, 3, 16); plank(28, v + 6, 16, 16);
      if (v === 0) plank(6, 0, 16, 3); else plank(22, 22, 16, 3);
    }
    px(ctx, 6, 6, '#e6e6e6', 16, 8); px(ctx, 7, 7, '#f6f6f6', 14, 6);
    px(ctx, 3, 6, '#d8d8d8', 3, 8); px(ctx, 22, 6, '#d8d8d8', 3, 8); px(ctx, 6, 3, '#d8d8d8', 16, 3);
    for (const v of [0, 6, 12, 18]) sheetBox(ctx, 50, v, 3, 3, 3, [140, 108, 62], { seed: 90 + v });
    return true;
  }
  if (name === 'shulker' || name.startsWith('shulker_')) {
    const rgb = name === 'shulker' ? [150, 104, 150] : getCatalogFallbackRgb(`${name.slice(8)}_shulker_box`);
    sheetBox(ctx, 0, 0, 16, 12, 16, rgb, { seed: 95 });
    sheetBox(ctx, 0, 28, 16, 8, 16, [rgb[0] * 0.9, rgb[1] * 0.9, rgb[2] * 0.9], { seed: 96 });
    px(ctx, 0, 27, `rgb(${rgb[0] * 0.6 | 0},${rgb[1] * 0.6 | 0},${rgb[2] * 0.6 | 0})`, 64, 1);
    px(ctx, 32, 0, '#2c2230', 16, 16); px(ctx, 16, 28, '#2c2230', 16, 16);
    return true;
  }
  if (name === 'tadpole') {
    sheetBox(ctx, 0, 0, 3, 2, 3, [92, 66, 46], { seed: 61 });
    px(ctx, 2, 3, '#140c08', 1, 1); px(ctx, 3, 3, '#140c08', 1, 1); px(ctx, 5, 3, '#140c08', 1, 1); px(ctx, 6, 3, '#140c08', 1, 1);
    for (let y = 7; y < 9; y++) for (let x = 0; x < 7; x++) {
      if (y === 7 && (x < 2 || x > 5)) continue;
      const k = 92 - x * 6;
      px(ctx, x, y, `rgb(${k},${k * 0.72 | 0},${k * 0.5 | 0})`);
    }
    return true;
  }
  if (name === 'wandering_trader' || name === 'vindicator') {
    const wt = name === 'wandering_trader';
    const skin = wt ? [188, 132, 104] : [148, 156, 156];
    sheetBox(ctx, 0, 0, 8, 10, 8, skin, { seed: 71 });
    sheetBox(ctx, 24, 0, 2, 4, 2, [skin[0] * 0.9, skin[1] * 0.9, skin[2] * 0.9], { seed: 72 });
    sheetBox(ctx, 16, 20, 8, 12, 6, wt ? [70, 84, 44] : [74, 42, 44], { seed: 73 });
    sheetBox(ctx, 0, 22, 4, 12, 4, wt ? [110, 64, 46] : [38, 86, 84], { seed: 74 });
    sheetBox(ctx, 44, 22, 4, 8, 4, wt ? [60, 92, 158] : [64, 64, 60], { seed: 75 });
    sheetBox(ctx, 40, 38, 8, 4, 4, wt ? [188, 132, 104] : [64, 64, 60], { seed: 76 });
    if (wt) {
      sheetBox(ctx, 0, 0, 8, 6, 8, [50, 78, 142], { seed: 77, skip: 'b' });
      px(ctx, 0, 13, '#7a1410', 32, 4);
      px(ctx, 8, 13, 'rgb(188,132,104)', 8, 2);
      sheetBox(ctx, 0, 38, 8, 20, 6, [58, 88, 156], { seed: 78, skip: 'tb' });
      ctx.clearRect(9, 44, 2, 20);
      px(ctx, 0, 62, '#d8a428', 28, 2); px(ctx, 8, 44, '#d8a428', 1, 18); px(ctx, 11, 44, '#d8a428', 1, 18);
      px(ctx, 32, 11, '#d8a428', 32, 1);
      px(ctx, 9, 13, '#e8e8e8', 1, 1); px(ctx, 10, 13, '#20a048', 1, 1); px(ctx, 13, 13, '#20a048', 1, 1); px(ctx, 14, 13, '#e8e8e8', 1, 1);
    } else {
      sheetBox(ctx, 40, 46, 4, 12, 4, [64, 64, 60], { seed: 79 });
      sheetBox(ctx, 0, 38, 8, 12, 6, [58, 54, 52], { seed: 80, skip: 'tb' });
      ctx.clearRect(9, 44, 2, 20);
      px(ctx, 9, 12, '#2a2e32', 2, 1); px(ctx, 13, 12, '#2a2e32', 2, 1);
      px(ctx, 9, 13, '#e6ecec', 1, 1); px(ctx, 10, 13, '#16181a', 1, 1); px(ctx, 13, 13, '#16181a', 1, 1); px(ctx, 14, 13, '#e6ecec', 1, 1);
    }
    return true;
  }
  return true;
}

// ============================================================================
// Block catalog and optional resource pack textures
// ============================================================================

const mcAssetState = {
  catalog: [],
  catalogById: new Map(),
  catalogByTex: new Map(),
  packName: null,
  packBlobUrls: new Map(), // "block/smooth_stone" or "item/diamond" or "entity/..." -> blob URL
  imageCache: new Map(),   // cacheKey -> HTMLImageElement | 'loading' | 'failed'
  listeners: new Set(),
  sourceListeners: new Set(),
  _notifyTimer: null,
};

function hasResourcePack() {
  return mcAssetState.packBlobUrls.size > 0;
}

function notifySourceChanged() {
  miniTexCache.clear();
  iconCache.clear();
  itemIconCache.clear();
  for (const fn of mcAssetState.sourceListeners) {
    try { fn(); } catch {}
  }
}

function hashStr(s) {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0) % 9973;
}

function hexToRgb(hex) {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(hex || ''));
  if (!m) return [144, 146, 152];
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function getCatalogFallbackRgb(kind) {
  const e = mcAssetState.catalogById.get(kind) || mcAssetState.catalogByTex.get(kind);
  return e ? hexToRgb(e.c) : [144, 146, 152];
}

// Where a resource pack keeps the picture for each Studio texture key, plus the crop and tint to apply
const PACK_TEX_SPEC = {
  solid: { path: 'block/smooth_stone' },
  lamp_off: { path: 'block/redstone_lamp' },
  lamp_on: { path: 'block/redstone_lamp_on' },
  copper_bulb_off: { path: 'block/copper_bulb' },
  copper_bulb_on: { path: 'block/copper_bulb_lit' },
  piston_face: { path: 'block/piston_top' },
  sticky_piston_face: { path: 'block/piston_top_sticky' },
  piston_side: { path: 'block/piston_side' },
  piston_side_x: { path: 'block/piston_side', rot: 90 },
  piston_side_x_flip: { path: 'block/piston_side', rot: -90 },
  piston_back: { path: 'block/piston_bottom' },
  piston_inner: { path: 'block/piston_inner' },
  moving_piston: { path: 'block/piston_side' },
  observer_face: { path: 'block/observer_front' },
  observer_back_off: { path: 'block/observer_back' },
  observer_back_on: { path: 'block/observer_back_on' },
  // Exact vanilla Minecraft Java observer.json: arrow on top & bottom points toward RED OUTPUT DOT (-X in local mesh)!
  observer_top: { path: 'block/observer_top', rot: -90 },
  observer_top_icon: { path: 'block/observer_top' },
  observer_side: { path: 'block/observer_side' },
  repeater_top_off: { path: 'block/repeater', rot: 90 },
  repeater_top_on: { path: 'block/repeater_on', rot: 90 },
  comparator_top_off: { path: 'block/comparator', rot: 90 },
  comparator_top_on: { path: 'block/comparator_on', rot: 90 },
  diode_side: { path: 'block/smooth_stone' },
  dropper: { path: 'block/dropper_front' },
  dropper_vertical: { path: 'block/dropper_front_vertical' },
  dispenser: { path: 'block/dispenser_front' },
  dispenser_vertical: { path: 'block/dispenser_front_vertical' },
  barrel: { path: 'block/barrel_side' },
  barrel_side_x: { path: 'block/barrel_side', rot: 90 },
  barrel_side_x_flip: { path: 'block/barrel_side', rot: -90 },
  barrel_top: { path: 'block/barrel_top' },
  barrel_top_open: { path: 'block/barrel_top_open' },
  barrel_bottom: { path: 'block/barrel_bottom' },
  crafter: { path: 'block/crafter_north' },
  crafter_north: { path: 'block/crafter_north' },
  crafter_north_crafting: { path: 'block/crafter_north_crafting' },
  crafter_south: { path: 'block/crafter_south' },
  crafter_south_triggered: { path: 'block/crafter_south_triggered' },
  crafter_east: { path: 'block/crafter_east' },
  crafter_east_crafting: { path: 'block/crafter_east_crafting' },
  crafter_east_triggered: { path: 'block/crafter_east_triggered' },
  crafter_west: { path: 'block/crafter_west' },
  crafter_west_crafting: { path: 'block/crafter_west_crafting' },
  crafter_west_triggered: { path: 'block/crafter_west_triggered' },
  crafter_top: { path: 'block/crafter_top' },
  crafter_top_crafting: { path: 'block/crafter_top_crafting' },
  crafter_top_triggered: { path: 'block/crafter_top_triggered' },
  crafter_bottom: { path: 'block/crafter_bottom' },
  furnace: { path: 'block/furnace_front' },
  furnace_on: { path: 'block/furnace_front_on' },
  furnace_side: { path: 'block/furnace_side' },
  furnace_top: { path: 'block/furnace_top' },
  hopper: { path: 'block/hopper_outside' },
  hopper_top: { path: 'block/hopper_top' },
  hopper_inside: { path: 'block/hopper_inside' },
  slime: { path: 'block/slime_block', transparent: true },
  slime_block: { path: 'block/slime_block', transparent: true },
  honey: { path: 'block/honey_block_side', transparent: true },
  honey_block_side: { path: 'block/honey_block_side', transparent: true },
  honey_block_top: { path: 'block/honey_block_top', transparent: true },
  honey_block_bottom: { path: 'block/honey_block_bottom', transparent: true },
  target: { path: 'block/target_side' },
  target_top: { path: 'block/target_top' },
  glazed_terracotta: { path: 'block/cyan_glazed_terracotta' },
  redstone_dust_dot: { path: 'block/redstone_dust_dot', transparent: true },
  redstone_dust_arm: { path: 'block/redstone_dust_line0', rot: 90, clipRightHalf: true, transparent: true },
  redstone_dust_line: { path: 'block/redstone_dust_line0', transparent: true },
  barrier: { path: 'item/barrier', transparent: true },
  lectern: { path: 'block/lectern_top' },
  shulker_top: { path: 'entity/shulker/shulker', crop: [16, 0, 16, 16] },
  shulker_bottom: { path: 'entity/shulker/shulker', crop: [32, 28, 16, 16] },
  shulker_side: {
    path: 'entity/shulker/shulker',
    layers: [
      { crop: [0, 44, 16, 8], dst: [0, 8, 16, 8] },
      { crop: [0, 16, 16, 12], dst: [0, 0, 16, 12] },
    ],
  },
  shulker_box: {
    path: 'entity/shulker/shulker',
    layers: [
      { crop: [0, 44, 16, 8], dst: [0, 8, 16, 8] },
      { crop: [0, 16, 16, 12], dst: [0, 0, 16, 12] },
    ],
  },
  chest_top: { path: 'entity/chest/normal', crop: [28, 0, 14, 14] },
  chest_bottom: { path: 'entity/chest/normal', crop: [14, 19, 14, 14] },
  chest_side: {
    path: 'entity/chest/normal',
    layers: [
      { crop: [0, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [0, 34, 14, 9], dst: [0, 6, 16, 10] },
    ],
  },
  chest_front: {
    path: 'entity/chest/normal',
    layers: [
      { crop: [14, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [14, 34, 14, 9], dst: [0, 6, 16, 10] },
    ],
  },
  chest: {
    path: 'entity/chest/normal',
    layers: [
      { crop: [14, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [14, 34, 14, 9], dst: [0, 6, 16, 10] },
      { crop: [1, 1, 2, 4], dst: [7, 4, 2, 4] },
    ],
  },
  chest_latch: { path: 'entity/chest/normal', crop: [1, 1, 2, 4] },
  trapped_chest_top: { path: 'entity/chest/trapped', crop: [28, 0, 14, 14] },
  trapped_chest_bottom: { path: 'entity/chest/trapped', crop: [14, 19, 14, 14] },
  trapped_chest_side: {
    path: 'entity/chest/trapped',
    layers: [
      { crop: [0, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [0, 34, 14, 9], dst: [0, 6, 16, 10] },
    ],
  },
  trapped_chest_front: {
    path: 'entity/chest/trapped',
    layers: [
      { crop: [14, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [14, 34, 14, 9], dst: [0, 6, 16, 10] },
    ],
  },
  trapped_chest_latch: { path: 'entity/chest/trapped', crop: [1, 1, 2, 4] },
  ender_chest_top: { path: 'entity/chest/ender', crop: [28, 0, 14, 14] },
  ender_chest_bottom: { path: 'entity/chest/ender', crop: [14, 19, 14, 14] },
  ender_chest_side: {
    path: 'entity/chest/ender',
    layers: [
      { crop: [0, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [0, 34, 14, 9], dst: [0, 6, 16, 10] },
    ],
  },
  ender_chest_front: {
    path: 'entity/chest/ender',
    layers: [
      { crop: [14, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [14, 34, 14, 9], dst: [0, 6, 16, 10] },
    ],
  },
  ender_chest: {
    path: 'entity/chest/ender',
    layers: [
      { crop: [14, 14, 14, 5], dst: [0, 0, 16, 6] },
      { crop: [14, 34, 14, 9], dst: [0, 6, 16, 10] },
      { crop: [1, 1, 2, 4], dst: [7, 4, 2, 4] },
    ],
  },
  ender_chest_latch: { path: 'entity/chest/ender', crop: [1, 1, 2, 4] },
  grass_block_top: { path: 'block/grass_block_top', tint: [0x79, 0xc0, 0x5a] },
  grass_block_side: { path: 'block/grass_block_side', overlay: 'block/grass_block_side_overlay', overlayTint: [0x79, 0xc0, 0x5a] },
  water: { path: 'block/water_still', tint: [0x3f, 0x76, 0xe4], alpha: 0.72, transparent: true },
  water_still: { path: 'block/water_still', tint: [0x3f, 0x76, 0xe4], alpha: 0.72, transparent: true },
  lava: { path: 'block/lava_still' },
  tnt: { path: 'block/tnt_side' },
  sculk_sensor: { path: 'block/sculk_sensor_side' },
  copper_chest: { path: 'block/copper_block', copperChestPart: 'icon' },
  copper_chest_top: { path: 'block/copper_block', copperChestPart: 'top' },
  copper_chest_bottom: { path: 'block/copper_block', copperChestPart: 'bottom' },
  copper_chest_front: { path: 'block/copper_block', copperChestPart: 'front' },
  copper_chest_side: { path: 'block/copper_block', copperChestPart: 'side' },
  copper_chest_latch: { path: 'block/oxidized_copper', copperChestPart: 'latch' },
  shelf: { path: 'block/oak_planks' },
  shelf_top: { path: 'block/oak_planks' },
  shelf_front: { path: 'block/chiseled_bookshelf_empty' },
  shelf_side: { path: 'block/chiseled_bookshelf_side' },
  magma_block: { path: 'block/magma' },
  item_frame_back: { path: 'block/item_frame' },
  glow_item_frame_back: { path: 'block/glow_item_frame' },
  campfire_log_lit: { path: 'block/campfire_log_lit' },
  soul_campfire_log_lit: { path: 'block/soul_campfire_log_lit' },
  beehive_front_honey: { path: 'block/beehive_front_honey' },
  bee_nest_front_honey: { path: 'block/bee_nest_front_honey' },
  smooth_stone_slab_side: { path: 'block/smooth_stone_slab_side' },
  cocoa_stage0: { path: 'block/cocoa_stage0', transparent: true },
  cocoa_stage1: { path: 'block/cocoa_stage1', transparent: true },
  cocoa_stage2: { path: 'block/cocoa_stage2', transparent: true },
  command_block_front: { path: 'block/command_block_front' },
  command_block_back: { path: 'block/command_block_back' },
  command_block_side: { path: 'block/command_block_side' },
  command_block_conditional: { path: 'block/command_block_conditional' },
  repeating_command_block_front: { path: 'block/repeating_command_block_front' },
  repeating_command_block_back: { path: 'block/repeating_command_block_back' },
  repeating_command_block_side: { path: 'block/repeating_command_block_side' },
  repeating_command_block_conditional: { path: 'block/repeating_command_block_conditional' },
  chain_command_block_front: { path: 'block/chain_command_block_front' },
  chain_command_block_back: { path: 'block/chain_command_block_back' },
  chain_command_block_side: { path: 'block/chain_command_block_side' },
  chain_command_block_conditional: { path: 'block/chain_command_block_conditional' },
  armor_stand_wood: { path: 'entity/armorstand/wood', crop: [0, 26, 12, 6], sheet: [64, 64] },
  decorated_pot: { path: 'entity/decorated_pot/decorated_pot_side', crop: [1, 0, 14, 16], sheet: [16, 16] },
  decorated_pot_side: { path: 'entity/decorated_pot/decorated_pot_side', crop: [1, 0, 14, 16], sheet: [16, 16] },
  decorated_pot_top: { path: 'entity/decorated_pot/decorated_pot_base', crop: [0, 13, 14, 14], sheet: [32, 32] },
  decorated_pot_bottom: { path: 'entity/decorated_pot/decorated_pot_base', crop: [14, 13, 14, 14], sheet: [32, 32] },
  decorated_pot_neck_side: { path: 'entity/decorated_pot/decorated_pot_base', crop: [0, 8, 8, 3], sheet: [32, 32] },
  decorated_pot_neck_top: { path: 'entity/decorated_pot/decorated_pot_base', crop: [8, 0, 8, 8], sheet: [32, 32] },
  shulker_spark: { path: 'entity/shulker/spark', crop: [6, 2, 8, 8], sheet: [64, 32] },
  shulker_spark_alt: { path: 'entity/shulker/spark', crop: [6, 18, 8, 8], sheet: [64, 32] },
  conduit: { path: 'entity/conduit/base', crop: [6, 6, 6, 6], sheet: [32, 16] },
  conduit_cage: { path: 'entity/conduit/cage', crop: [8, 8, 8, 8], sheet: [32, 16], transparent: true },
  conduit_eye: { path: 'entity/conduit/open_eye', crop: [0, 0, 16, 16], sheet: [16, 16], transparent: true },
  conduit_eye_closed: { path: 'entity/conduit/closed_eye', crop: [0, 0, 16, 16], sheet: [16, 16], transparent: true },
  heavy_core: { path: 'block/heavy_core', crop: [0, 0, 8, 8], sheet: [32, 32] },
  heavy_core_top: { path: 'block/heavy_core', crop: [0, 0, 8, 8], sheet: [32, 32] },
  heavy_core_bottom: { path: 'block/heavy_core', crop: [8, 0, 8, 8], sheet: [32, 32] },
  heavy_core_side: { path: 'block/heavy_core', crop: [0, 8, 8, 8], sheet: [32, 32] },
  item_heavy_core: { path: 'block/heavy_core', crop: [0, 0, 8, 8], sheet: [32, 32] },
  item_shield: { path: 'entity/shield_base_nopattern', crop: [2, 2, 12, 20], sheet: [64, 64] },
  mob_shield_face: { path: 'entity/shield_base_nopattern', crop: [2, 2, 12, 20], sheet: [64, 64] },
  mob_creeper_armor: { path: 'entity/creeper/creeper_armor', transparent: true },
  snow_block: { path: 'block/snow' },
  creaking_heart: { path: 'block/creaking_heart' },
  creaking_heart_top: { path: 'block/creaking_heart_top' },
  creaking_heart_dormant: { path: 'block/creaking_heart' },
  creaking_heart_top_dormant: { path: 'block/creaking_heart_top' },
  creaking_heart_awake: { path: 'block/creaking_heart_active' },
  creaking_heart_top_awake: { path: 'block/creaking_heart_top_active' },
  creaking_heart_active: { path: 'block/creaking_heart_active' },
  creaking_heart_top_active: { path: 'block/creaking_heart_top_active' },
  pale_hanging_moss_tip: { path: 'block/pale_hanging_moss_tip', transparent: true },
  minecart_side: { path: 'entity/minecart', crop: [2, 2, 16, 8], sheet: [64, 32] },
  minecart_bottom: { path: 'entity/minecart', crop: [2, 12, 20, 16], sheet: [64, 32] },
  calibrated_sculk_sensor_amethyst: { path: 'block/calibrated_sculk_sensor_amethyst', transparent: true },
  sculk_sensor_tendril_active: { path: 'block/sculk_sensor_tendril_active', transparent: true },
  sculk_sensor_tendril_inactive: { path: 'block/sculk_sensor_tendril_inactive', transparent: true },
  stonecutter_saw: { path: 'block/stonecutter_saw', transparent: true },
  sculk_shrieker_inner_top: { path: 'block/sculk_shrieker_inner_top', transparent: true },
  sculk_shrieker_can_summon_inner_top: { path: 'block/sculk_shrieker_can_summon_inner_top', transparent: true },
  sculk_catalyst_top_bloom: { path: 'block/sculk_catalyst_top_bloom' },
  sculk_catalyst_side_bloom: { path: 'block/sculk_catalyst_side_bloom' },
  big_dripleaf_stem: { path: 'block/big_dripleaf_stem', transparent: true },
  emerald_block: { path: 'block/emerald_block' },
  trial_spawner_top_active: { path: 'block/trial_spawner_top_active', transparent: true },
  trial_spawner_side_active: { path: 'block/trial_spawner_side_active', transparent: true },
  trial_spawner_top_active_ominous: { path: 'block/trial_spawner_top_active_ominous', transparent: true },
  trial_spawner_side_active_ominous: { path: 'block/trial_spawner_side_active_ominous', transparent: true },
  trial_spawner_top_ejecting_reward: { path: 'block/trial_spawner_top_ejecting_reward', transparent: true },
  trial_spawner_top_ejecting_reward_ominous: { path: 'block/trial_spawner_top_ejecting_reward_ominous', transparent: true },
  trial_spawner_top_inactive: { path: 'block/trial_spawner_top_inactive', transparent: true },
  trial_spawner_side_inactive: { path: 'block/trial_spawner_side_inactive', transparent: true },
  trial_spawner_top_inactive_ominous: { path: 'block/trial_spawner_top_inactive_ominous', transparent: true },
  trial_spawner_side_inactive_ominous: { path: 'block/trial_spawner_side_inactive_ominous', transparent: true },
  trial_spawner_bottom: { path: 'block/trial_spawner_bottom' },
  vault_front_on: { path: 'block/vault_front_on' },
  vault_side_on: { path: 'block/vault_side_on', transparent: true },
  vault_front_off: { path: 'block/vault_front_off' },
  vault_side_off: { path: 'block/vault_side_off', transparent: true },
  vault_front_on_ominous: { path: 'block/vault_front_on_ominous' },
  vault_side_on_ominous: { path: 'block/vault_side_on_ominous', transparent: true },
  vault_front_off_ominous: { path: 'block/vault_front_off_ominous' },
  vault_side_off_ominous: { path: 'block/vault_side_off_ominous', transparent: true },
  vault_front_ejecting: { path: 'block/vault_front_ejecting' },
  vault_front_ejecting_ominous: { path: 'block/vault_front_ejecting_ominous' },
  vault_top: { path: 'block/vault_top' },
  vault_top_ejecting: { path: 'block/vault_top_ejecting' },
  vault_top_ominous: { path: 'block/vault_top_ominous' },
  vault_top_ejecting_ominous: { path: 'block/vault_top_ejecting_ominous' },
  vault_bottom: { path: 'block/vault_bottom' },
  vault_bottom_ominous: { path: 'block/vault_bottom_ominous' },
  // Official Mojang 1.21.4 Entity Texture UV crops (pack layout)
  mob_sheep_face: { path: 'entity/sheep/sheep', crop: [8, 8, 6, 6], sheet: [64, 32] },
  mob_sheep_head_side: { path: 'entity/sheep/sheep', crop: [0, 8, 8, 6], sheet: [64, 32] },
  mob_sheep_head_wool: { path: 'entity/sheep/sheep_fur', crop: [6, 6, 6, 6], sheet: [64, 32] },
  mob_sheep_skin: { path: 'entity/sheep/sheep', crop: [36, 14, 8, 16], sheet: [64, 32] },
  mob_sheep_leg: { path: 'entity/sheep/sheep', crop: [4, 20, 4, 12], sheet: [64, 32] },
  mob_sheep_leg_wool: { path: 'entity/sheep/sheep_fur', crop: [4, 20, 4, 6], sheet: [64, 32] },
  mob_sheep_wool: { path: 'entity/sheep/sheep_fur', crop: [36, 14, 8, 16], sheet: [64, 32] },
  mob_creeper_face: { path: 'entity/creeper/creeper', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_creeper_skin: { path: 'entity/creeper/creeper', crop: [20, 20, 8, 12], sheet: [64, 32] },
  mob_iron_golem_face: { path: 'entity/iron_golem/iron_golem', crop: [8, 8, 8, 10], sheet: [128, 128] },
  mob_iron_golem_body: { path: 'entity/iron_golem/iron_golem', crop: [11, 51, 18, 12], sheet: [128, 128] },
  mob_iron_golem_iron: { path: 'entity/iron_golem/iron_golem', crop: [66, 27, 4, 30], sheet: [128, 128] },
  mob_iron_golem_face_crack_low: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_low', crop: [8, 8, 8, 10], sheet: [128, 128] },
  mob_iron_golem_body_crack_low: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_low', crop: [11, 51, 18, 12], sheet: [128, 128] },
  mob_iron_golem_iron_crack_low: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_low', crop: [66, 27, 4, 30], sheet: [128, 128] },
  mob_iron_golem_face_crack_medium: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_medium', crop: [8, 8, 8, 10], sheet: [128, 128] },
  mob_iron_golem_body_crack_medium: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_medium', crop: [11, 51, 18, 12], sheet: [128, 128] },
  mob_iron_golem_iron_crack_medium: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_medium', crop: [66, 27, 4, 30], sheet: [128, 128] },
  mob_iron_golem_face_crack_high: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_high', crop: [8, 8, 8, 10], sheet: [128, 128] },
  mob_iron_golem_body_crack_high: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_high', crop: [11, 51, 18, 12], sheet: [128, 128] },
  mob_iron_golem_iron_crack_high: { path: 'entity/iron_golem/iron_golem', overlay: 'entity/iron_golem/iron_golem_crackiness_high', crop: [66, 27, 4, 30], sheet: [128, 128] },
  mob_zombie_face: { path: 'entity/zombie/zombie', crop: [8, 8, 8, 8], sheet: [64, 64] },
  mob_zombie_head: { path: 'entity/zombie/zombie', crop: [8, 0, 8, 8], sheet: [64, 64] },
  mob_zombie_skin: { path: 'entity/zombie/zombie', crop: [44, 24, 4, 8], sheet: [64, 64] },
  mob_zombie_arm: { path: 'entity/zombie/zombie', crop: [44, 20, 4, 12], sheet: [64, 64] },
  mob_zombie_body: { path: 'entity/zombie/zombie', crop: [20, 20, 8, 12], sheet: [64, 64] },
  mob_zombie_pants: { path: 'entity/zombie/zombie', crop: [4, 20, 4, 12], sheet: [64, 64] },
  mob_drowned_face: { path: 'entity/zombie/drowned', overlay: 'entity/zombie/drowned_outer_layer', crop: [8, 8, 8, 8], sheet: [64, 64] },
  mob_drowned_head: { path: 'entity/zombie/drowned', overlay: 'entity/zombie/drowned_outer_layer', crop: [8, 0, 8, 8], sheet: [64, 64] },
  mob_drowned_skin: { path: 'entity/zombie/drowned', overlay: 'entity/zombie/drowned_outer_layer', crop: [44, 20, 4, 12], sheet: [64, 64] },
  mob_drowned_body: { path: 'entity/zombie/drowned', overlay: 'entity/zombie/drowned_outer_layer', crop: [20, 20, 8, 12], sheet: [64, 64] },
  mob_drowned_pants: { path: 'entity/zombie/drowned', overlay: 'entity/zombie/drowned_outer_layer', crop: [4, 20, 4, 12], sheet: [64, 64] },
  mob_skeleton_face: { path: 'entity/skeleton/skeleton', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_skeleton_head: { path: 'entity/skeleton/skeleton', crop: [0, 8, 8, 8], sheet: [64, 32] },
  mob_skeleton_limb: { path: 'entity/skeleton/skeleton', crop: [0, 18, 2, 12], sheet: [64, 32] },
  mob_skeleton_body: { path: 'entity/skeleton/skeleton', crop: [20, 20, 8, 12], sheet: [64, 32], transparent: true },
  mob_wither_skeleton_face: { path: 'entity/skeleton/wither_skeleton', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_wither_skeleton_head: { path: 'entity/skeleton/wither_skeleton', crop: [0, 8, 8, 8], sheet: [64, 32] },
  mob_wither_skeleton_limb: { path: 'entity/skeleton/wither_skeleton', crop: [0, 18, 2, 12], sheet: [64, 32] },
  mob_wither_skeleton_body: { path: 'entity/skeleton/wither_skeleton', crop: [20, 20, 8, 12], sheet: [64, 32], transparent: true },
  mob_stray_face: { path: 'entity/skeleton/stray', overlay: 'entity/skeleton/stray_overlay', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_stray_head: { path: 'entity/skeleton/stray', overlay: 'entity/skeleton/stray_overlay', crop: [0, 8, 8, 8], sheet: [64, 32] },
  mob_stray_limb: { path: 'entity/skeleton/stray', overlay: 'entity/skeleton/stray_overlay', crop: [0, 18, 2, 12], sheet: [64, 32] },
  mob_stray_body: { path: 'entity/skeleton/stray', overlay: 'entity/skeleton/stray_overlay', crop: [20, 20, 8, 12], sheet: [64, 32], transparent: true },
  mob_spider_face: { path: 'entity/spider/spider', overlay: 'entity/spider_eyes', crop: [40, 12, 8, 8], sheet: [64, 32] },
  mob_spider_body: { path: 'entity/spider/spider', crop: [12, 12, 10, 8], sheet: [64, 32] },
  mob_cave_spider_face: { path: 'entity/spider/cave_spider', overlay: 'entity/spider_eyes', crop: [40, 12, 8, 8], sheet: [64, 32] },
  mob_cave_spider_body: { path: 'entity/spider/cave_spider', crop: [12, 12, 10, 8], sheet: [64, 32] },
  mob_enderman_face: { path: 'entity/enderman/enderman', overlay: 'entity/enderman/enderman_eyes', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_enderman_body: { path: 'entity/enderman/enderman', crop: [36, 20, 8, 12], sheet: [64, 32] },
  mob_endermite_body: { path: 'entity/endermite', crop: [6, 5, 6, 4], sheet: [64, 32] },
  mob_silverfish_body: { path: 'entity/silverfish', crop: [3, 3, 3, 2], sheet: [64, 32] },
  mob_blaze_face: { path: 'entity/blaze', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_blaze_head: { path: 'entity/blaze', crop: [0, 8, 8, 8], sheet: [64, 32] },
  mob_slime_outer: { path: 'entity/slime/slime', crop: [8, 8, 8, 8], sheet: [64, 32], transparent: true },
  mob_slime_inner: { path: 'entity/slime/slime', crop: [6, 22, 6, 6], sheet: [64, 32] },
  end_crystal_glass: { path: 'entity/end_crystal/end_crystal', crop: [8, 8, 8, 8], sheet: [64, 32], transparent: true },
  end_crystal_core: { path: 'entity/end_crystal/end_crystal', crop: [40, 8, 8, 8], sheet: [64, 32] },
  mob_slime_face: {
    path: 'entity/slime/slime',
    sheet: [64, 32],
    layers: [
      { crop: [6, 22, 6, 6], dst: [0, 0, 16, 16] },
      { crop: [34, 2, 2, 2], dst: [2, 3, 4, 4] },
      { crop: [34, 6, 2, 2], dst: [10, 3, 4, 4] },
      { crop: [33, 9, 1, 1], dst: [8, 10, 2, 2] },
    ],
  },
  mob_magma_cube_face: {
    path: 'entity/slime/magmacube',
    sheet: [64, 32],
    layers: [
      { crop: [8, 8, 8, 8], dst: [0, 0, 16, 16] },
      { crop: [32, 18, 8, 1], dst: [0, 4, 16, 2] },
      { crop: [32, 27, 8, 1], dst: [0, 6, 16, 2] },
    ],
  },
  mob_magma_cube_body: { path: 'entity/slime/magmacube', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_magma_cube_core: { path: 'entity/slime/magmacube', crop: [4, 20, 4, 4], sheet: [64, 32] },
  mob_shulker_head: { path: 'entity/shulker/shulker', crop: [6, 58, 6, 6], sheet: [64, 64] },
  mob_shulker_head_side: { path: 'entity/shulker/shulker', crop: [0, 58, 6, 6], sheet: [64, 64] },
  mob_villager_face: { path: 'entity/villager/villager', crop: [8, 8, 8, 10], sheet: [64, 64] },
  mob_villager_head: { path: 'entity/villager/villager', crop: [0, 8, 8, 10], sheet: [64, 64] },
  mob_villager_head_top: { path: 'entity/villager/villager', crop: [8, 0, 8, 8], sheet: [64, 64] },
  mob_villager_robe: { path: 'entity/villager/villager', overlay: 'entity/villager/type/plains', crop: [22, 26, 8, 12], sheet: [64, 64] },
  mob_villager_legs: { path: 'entity/villager/villager', overlay: 'entity/villager/type/plains', crop: [4, 26, 4, 12], sheet: [64, 64] },
  mob_witch_face: { path: 'entity/witch', crop: [8, 8, 8, 10], sheet: [64, 128] },
  mob_witch_head: { path: 'entity/witch', crop: [0, 8, 8, 10], sheet: [64, 128] },
  mob_witch_robe: { path: 'entity/witch', crop: [22, 26, 8, 12], sheet: [64, 128] },
  mob_piglin_face: { path: 'entity/piglin/piglin', crop: [8, 8, 10, 8], sheet: [64, 64] },
  mob_piglin_head: { path: 'entity/piglin/piglin', crop: [8, 0, 10, 8], sheet: [64, 64] },
  mob_piglin_body: { path: 'entity/piglin/piglin', crop: [20, 20, 8, 12], sheet: [64, 64] },
  mob_zombified_piglin_face: { path: 'entity/piglin/zombified_piglin', crop: [8, 8, 10, 8], sheet: [64, 64] },
  mob_zombified_piglin_head: { path: 'entity/piglin/zombified_piglin', crop: [8, 0, 10, 8], sheet: [64, 64] },
  mob_zombified_piglin_body: { path: 'entity/piglin/zombified_piglin', crop: [20, 20, 8, 12], sheet: [64, 64] },
  mob_hoglin_face: { path: 'entity/hoglin/hoglin', crop: [80, 2, 24, 18], sheet: [128, 64] },
  mob_hoglin_body: { path: 'entity/hoglin/hoglin', crop: [28, 28, 24, 12], sheet: [128, 64] },
  mob_cow_face: { path: 'entity/cow/cow', crop: [6, 6, 8, 8], sheet: [64, 32] },
  mob_cow_hide: { path: 'entity/cow/cow', crop: [28, 14, 12, 18], sheet: [64, 32] },
  mob_mooshroom_red_face: { path: 'entity/cow/red_mooshroom', crop: [6, 6, 8, 8], sheet: [64, 32] },
  mob_mooshroom_red_hide: { path: 'entity/cow/red_mooshroom', crop: [28, 14, 12, 18], sheet: [64, 32] },
  mob_mooshroom_brown_face: { path: 'entity/cow/brown_mooshroom', crop: [6, 6, 8, 8], sheet: [64, 32] },
  mob_mooshroom_brown_hide: { path: 'entity/cow/brown_mooshroom', crop: [28, 14, 12, 18], sheet: [64, 32] },
  waxed_lightning_rod: { path: 'block/lightning_rod' },
  lightning_rod_on: { path: 'block/lightning_rod_on' },
  mob_pig_face: { path: 'entity/pig/pig', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_pig_snout: { path: 'entity/pig/pig', crop: [17, 17, 4, 3], sheet: [64, 32] },
  mob_pig_skin: { path: 'entity/pig/pig', crop: [36, 16, 10, 16], sheet: [64, 32] },
  mob_chicken_face: { path: 'entity/chicken', crop: [3, 3, 4, 6], sheet: [64, 32] },
  mob_chicken_feather: { path: 'entity/chicken', crop: [6, 15, 6, 8], sheet: [64, 32] },
  mob_cat_face: { path: 'entity/cat/tabby', crop: [5, 5, 5, 4], sheet: [64, 32] },
  mob_cat_fur: { path: 'entity/cat/tabby', crop: [26, 6, 6, 16], sheet: [64, 32] },
  mob_allay_face: { path: 'entity/allay/allay', crop: [5, 5, 5, 5], sheet: [32, 32] },
  mob_allay_head: { path: 'entity/allay/allay', crop: [0, 5, 5, 5], sheet: [32, 32] },
  mob_allay_body: { path: 'entity/allay/allay', crop: [4, 14, 4, 5], sheet: [32, 32] },
  mob_iron_golem_nose: { path: 'entity/iron_golem/iron_golem', crop: [26, 2, 2, 4], sheet: [128, 128] },
  mob_snow_golem_body: { path: 'entity/snow_golem', crop: [12, 28, 12, 12], sheet: [64, 64] },
  mob_snow_golem_face: { path: 'entity/snow_golem', crop: [8, 8, 8, 8], sheet: [64, 64] },
  mob_wither_face: { path: 'entity/wither/wither', crop: [8, 8, 8, 8], sheet: [64, 64] },
  mob_wither_head: { path: 'entity/wither/wither', crop: [0, 8, 8, 8], sheet: [64, 64] },
  mob_wither_body: { path: 'entity/wither/wither', crop: [0, 22, 12, 10], sheet: [64, 64] },
  mob_wither_armor: { path: 'entity/wither/wither_armor', crop: [8, 8, 16, 16], sheet: [64, 64], transparent: true },
  mob_ravager_face: { path: 'entity/illager/ravager', crop: [16, 16, 16, 20], sheet: [128, 128] },
  mob_ravager_body: { path: 'entity/illager/ravager', crop: [16, 71, 16, 20], sheet: [128, 128] },
  mob_ravager_armor: { path: 'entity/illager/ravager', crop: [16, 51, 16, 16], sheet: [128, 128] },
  mob_vex_face: { path: 'entity/illager/vex', crop: [5, 5, 5, 5], sheet: [32, 32] },
  mob_vex_head: { path: 'entity/illager/vex', crop: [0, 5, 5, 5], sheet: [32, 32] },
  mob_vex_body: { path: 'entity/illager/vex', crop: [4, 14, 4, 5], sheet: [32, 32] },
  mob_vex_charging_face: { path: 'entity/illager/vex_charging', crop: [5, 5, 5, 5], sheet: [32, 32] },
  mob_vex_charging_body: { path: 'entity/illager/vex_charging', crop: [4, 14, 4, 5], sheet: [32, 32] },
  mob_zombie_villager_face: { path: 'entity/zombie_villager/zombie_villager', crop: [8, 8, 8, 10], sheet: [64, 64] },
  mob_zombie_villager_head: { path: 'entity/zombie_villager/zombie_villager', crop: [0, 8, 8, 10], sheet: [64, 64] },
  mob_zombie_villager_robe: { path: 'entity/zombie_villager/zombie_villager', crop: [22, 26, 8, 12], sheet: [64, 64] },
  mob_zombie_villager_legs: { path: 'entity/zombie_villager/zombie_villager', crop: [4, 26, 4, 12], sheet: [64, 64] },
  mob_copper_golem_body: { path: 'block/copper_block' },
  mob_copper_golem_face: { path: 'block/copper_block', copperGolemFace: true },
  mob_copper_golem_exposed_body: { path: 'block/exposed_copper' },
  mob_copper_golem_exposed_face: { path: 'block/exposed_copper', copperGolemFace: true },
  mob_copper_golem_weathered_body: { path: 'block/weathered_copper' },
  mob_copper_golem_weathered_face: { path: 'block/weathered_copper', copperGolemFace: true },
  mob_copper_golem_oxidized_body: { path: 'block/oxidized_copper' },
  mob_copper_golem_oxidized_face: { path: 'block/oxidized_copper', copperGolemFace: true },
  mob_bee_face: { path: 'entity/bee/bee', crop: [10, 10, 7, 7], sheet: [64, 64] },
  mob_bee_side: { path: 'entity/bee/bee', crop: [0, 10, 10, 7], sheet: [64, 64] },
  mob_bee_body: { path: 'entity/bee/bee', crop: [10, 0, 7, 10], sheet: [64, 64] },
  mob_frog_face: { path: 'entity/frog/temperate_frog', crop: [19, 10, 9, 3], sheet: [48, 48] },
  mob_frog_body: { path: 'entity/frog/temperate_frog', crop: [19, 5, 9, 5], sheet: [48, 48] },
  mob_frog_cold_face: { path: 'entity/frog/cold_frog', crop: [19, 10, 9, 3], sheet: [48, 48] },
  mob_frog_cold_body: { path: 'entity/frog/cold_frog', crop: [19, 5, 9, 5], sheet: [48, 48] },
  mob_frog_warm_face: { path: 'entity/frog/warm_frog', crop: [19, 10, 9, 3], sheet: [48, 48] },
  mob_frog_warm_body: { path: 'entity/frog/warm_frog', crop: [19, 5, 9, 5], sheet: [48, 48] },
  mob_bogged_face: { path: 'entity/skeleton/bogged', overlay: 'entity/skeleton/bogged_overlay', crop: [8, 8, 8, 8], sheet: [64, 32] },
  mob_bogged_head: { path: 'entity/skeleton/bogged', overlay: 'entity/skeleton/bogged_overlay', crop: [0, 8, 8, 8], sheet: [64, 32] },
  mob_bogged_limb: { path: 'entity/skeleton/bogged', overlay: 'entity/skeleton/bogged_overlay', crop: [0, 18, 2, 12], sheet: [64, 32] },
  mob_bogged_body: { path: 'entity/skeleton/bogged', overlay: 'entity/skeleton/bogged_overlay', crop: [20, 20, 8, 12], sheet: [64, 32], transparent: true },
  mob_creaking_face: { path: 'entity/creaking/creaking', overlay: 'entity/creaking/creaking_eyes', crop: [6, 6, 6, 10], sheet: [64, 64] },
  mob_creaking_bark: { path: 'entity/creaking/creaking', crop: [0, 22, 6, 12], sheet: [64, 64] },
  mob_creaking_body: { path: 'entity/creaking/creaking', overlay: 'entity/creaking/creaking_eyes', crop: [6, 22, 10, 12], sheet: [64, 64] },
  mob_zoglin_face: { path: 'entity/hoglin/zoglin', crop: [80, 2, 24, 18], sheet: [128, 64] },
  mob_zoglin_body: { path: 'entity/hoglin/zoglin', crop: [28, 28, 24, 12], sheet: [128, 64] },
  mob_husk_face: { path: 'entity/zombie/husk', crop: [8, 8, 8, 8], sheet: [64, 64] },
  mob_husk_head: { path: 'entity/zombie/husk', crop: [8, 0, 8, 8], sheet: [64, 64] },
  mob_husk_arm: { path: 'entity/zombie/husk', crop: [44, 20, 4, 12], sheet: [64, 64] },
  mob_husk_body: { path: 'entity/zombie/husk', crop: [20, 20, 8, 12], sheet: [64, 64] },
  mob_husk_pants: { path: 'entity/zombie/husk', crop: [4, 20, 4, 12], sheet: [64, 64] },
  mob_phantom_face: { path: 'entity/phantom', overlay: 'entity/phantom_eyes', crop: [5, 5, 7, 3], sheet: [64, 64] },
  mob_phantom_body: { path: 'entity/phantom', crop: [8, 16, 5, 9], sheet: [64, 64] },
  mob_phantom_wing: { path: 'entity/phantom', crop: [31, 20, 6, 9], sheet: [64, 64] },
  mob_pillager_face: { path: 'entity/illager/pillager', crop: [8, 8, 8, 10], sheet: [64, 64] },
  mob_pillager_head: { path: 'entity/illager/pillager', crop: [0, 8, 8, 10], sheet: [64, 64] },
  mob_pillager_robe: { path: 'entity/illager/pillager', crop: [22, 26, 8, 12], sheet: [64, 64] },
  mob_evoker_face: { path: 'entity/illager/evoker', crop: [8, 8, 8, 10], sheet: [64, 64] },
  mob_evoker_head: { path: 'entity/illager/evoker', crop: [0, 8, 8, 10], sheet: [64, 64] },
  mob_evoker_robe: { path: 'entity/illager/evoker', crop: [22, 26, 8, 12], sheet: [64, 64] },
  mob_vindicator_face: { path: 'entity/illager/vindicator', crop: [8, 8, 8, 10], sheet: [64, 64] },
  mob_vindicator_head: { path: 'entity/illager/vindicator', crop: [0, 8, 8, 10], sheet: [64, 64] },
  mob_vindicator_robe: { path: 'entity/illager/vindicator', crop: [22, 26, 8, 12], sheet: [64, 64] },
  mob_breeze_face: { path: 'entity/breeze/breeze', overlay: 'entity/breeze/breeze_eyes', crop: [8, 8, 8, 8], sheet: [32, 32] },
  mob_breeze_head: { path: 'entity/breeze/breeze', crop: [0, 8, 8, 8], sheet: [32, 32] },
  mob_breeze_wind: { path: 'entity/breeze/breeze_wind', crop: [0, 0, 32, 16], sheet: [128, 32], transparent: true },
  mob_breeze_eyes: { path: 'entity/breeze/breeze_eyes', crop: [8, 8, 8, 8], sheet: [32, 32], transparent: true },
  mob_guardian_face: { path: 'entity/guardian', crop: [16, 16, 12, 12], sheet: [64, 64] },
  mob_guardian_body: { path: 'entity/guardian', crop: [28, 40, 12, 12], sheet: [64, 64] },
  mob_warden_face: { path: 'entity/warden/warden', overlay: 'entity/warden/warden_bioluminescent_layer', crop: [10, 42, 16, 16], sheet: [128, 128] },
  mob_warden_body: { path: 'entity/warden/warden', overlay: 'entity/warden/warden_heart', crop: [11, 11, 18, 21], sheet: [128, 128] },
  mob_player_face: { path: 'entity/player/wide/steve', crop: [8, 8, 8, 8], sheet: [64, 64] },
  mob_player_head: { path: 'entity/player/wide/steve', crop: [8, 0, 8, 8], sheet: [64, 64] },
  mob_dragon_face: { path: 'entity/enderdragon/dragon', overlay: 'entity/enderdragon/dragon_eyes', crop: [128, 46, 16, 16], sheet: [256, 256] },
  mob_dragon_head: { path: 'entity/enderdragon/dragon', crop: [112, 46, 16, 16], sheet: [256, 256] },
  mob_ghast_face: { path: 'entity/ghast/ghast', crop: [16, 16, 16, 16], sheet: [64, 32] },
  mob_ghast_shooting_face: { path: 'entity/ghast/ghast_shooting', crop: [16, 16, 16, 16], sheet: [64, 32] },
  mob_ghast_side: { path: 'entity/ghast/ghast', crop: [0, 16, 16, 16], sheet: [64, 32] },
  mob_ghast_top: { path: 'entity/ghast/ghast', crop: [16, 0, 16, 16], sheet: [64, 32] },
  mob_ghast_bottom: { path: 'entity/ghast/ghast', crop: [32, 0, 16, 16], sheet: [64, 32] },
  mob_ghast_tentacle: { path: 'entity/ghast/ghast', crop: [0, 0, 2, 12], sheet: [64, 32] },
  fire_0: { path: 'block/fire_0', transparent: true },
  soul_fire_0: { path: 'block/soul_fire_0', transparent: true },
  chorus_flower_dead: { path: 'block/chorus_flower_dead' },
  turtle_egg_slightly_cracked: { path: 'block/turtle_egg_slightly_cracked', transparent: true },
  turtle_egg_very_cracked: { path: 'block/turtle_egg_very_cracked', transparent: true },
  mob_elder_guardian_face: { path: 'entity/guardian_elder', crop: [16, 16, 12, 12], sheet: [64, 64] },
  mob_elder_guardian_body: { path: 'entity/guardian_elder', crop: [28, 40, 12, 12], sheet: [64, 64] },
  mob_piglin_brute_face: { path: 'entity/piglin/piglin_brute', crop: [8, 8, 10, 8], sheet: [64, 64] },
  mob_piglin_brute_head: { path: 'entity/piglin/piglin_brute', crop: [8, 0, 10, 8], sheet: [64, 64] },
  mob_piglin_brute_body: { path: 'entity/piglin/piglin_brute', crop: [20, 20, 8, 12], sheet: [64, 64] },
  mob_fox_face: { path: 'entity/fox/fox', crop: [7, 11, 8, 6], sheet: [48, 32] },
  mob_fox_fur: { path: 'entity/fox/fox', crop: [30, 21, 6, 11], sheet: [48, 32] },
  mob_fox_tail: { path: 'entity/fox/fox', crop: [35, 5, 4, 9], sheet: [48, 32] },
  mob_snow_fox_face: { path: 'entity/fox/snow_fox', crop: [7, 11, 8, 6], sheet: [48, 32] },
  mob_snow_fox_fur: { path: 'entity/fox/snow_fox', crop: [30, 21, 6, 11], sheet: [48, 32] },
  mob_snow_fox_tail: { path: 'entity/fox/snow_fox', crop: [35, 5, 4, 9], sheet: [48, 32] },
  mob_turtle_face: { path: 'entity/turtle/big_sea_turtle', crop: [9, 6, 6, 5], sheet: [128, 64] },
  mob_turtle_skin: { path: 'entity/turtle/big_sea_turtle', crop: [3, 6, 6, 5], sheet: [128, 64] },
  mob_turtle_shell: { path: 'entity/turtle/big_sea_turtle', crop: [14, 44, 16, 16], sheet: [128, 64] },
  mob_axolotl_face: { path: 'entity/axolotl/axolotl_lucy', crop: [5, 6, 8, 5], sheet: [64, 64] },
  mob_axolotl_body: { path: 'entity/axolotl/axolotl_lucy', crop: [10, 11, 8, 10], sheet: [64, 64] },
  mob_strider_face: { path: 'entity/strider/strider', crop: [16, 16, 16, 14], sheet: [64, 128] },
  mob_strider_body: { path: 'entity/strider/strider', crop: [0, 16, 16, 14], sheet: [64, 128] },
  mob_strider_top: { path: 'entity/strider/strider', crop: [16, 0, 16, 16], sheet: [64, 128] },
  mob_strider_leg: { path: 'entity/strider/strider', crop: [4, 36, 4, 17], sheet: [64, 128] },
  mob_strider_saddled_face: { path: 'entity/strider/strider', overlay: 'entity/strider/strider_saddle', crop: [16, 16, 16, 14], sheet: [64, 128] },
  mob_strider_saddled_body: { path: 'entity/strider/strider', overlay: 'entity/strider/strider_saddle', crop: [0, 16, 16, 14], sheet: [64, 128] },
  mob_strider_saddled_top: { path: 'entity/strider/strider', overlay: 'entity/strider/strider_saddle', crop: [16, 0, 16, 16], sheet: [64, 128] },
  mob_strider_cold_face: { path: 'entity/strider/strider_cold', crop: [16, 16, 16, 14], sheet: [64, 128] },
  mob_strider_cold_body: { path: 'entity/strider/strider_cold', crop: [0, 16, 16, 14], sheet: [64, 128] },
  mob_strider_cold_top: { path: 'entity/strider/strider_cold', crop: [16, 0, 16, 16], sheet: [64, 128] },
  mob_strider_cold_leg: { path: 'entity/strider/strider_cold', crop: [4, 36, 4, 17], sheet: [64, 128] },
  mob_strider_cold_saddled_face: { path: 'entity/strider/strider_cold', overlay: 'entity/strider/strider_saddle', crop: [16, 16, 16, 14], sheet: [64, 128] },
  mob_strider_cold_saddled_body: { path: 'entity/strider/strider_cold', overlay: 'entity/strider/strider_saddle', crop: [0, 16, 16, 14], sheet: [64, 128] },
  mob_strider_cold_saddled_top: { path: 'entity/strider/strider_cold', overlay: 'entity/strider/strider_saddle', crop: [16, 0, 16, 16], sheet: [64, 128] },
  mob_dolphin_face: { path: 'entity/dolphin', crop: [6, 6, 8, 7], sheet: [64, 64] },
  mob_dolphin_head: { path: 'entity/dolphin', crop: [0, 6, 6, 7], sheet: [64, 64] },
  mob_dolphin_body: { path: 'entity/dolphin', crop: [22, 13, 13, 7], sheet: [64, 64] },
  mob_dolphin_top: { path: 'entity/dolphin', crop: [35, 0, 8, 13], sheet: [64, 64] },
  mob_dolphin_belly: { path: 'entity/dolphin', crop: [43, 0, 8, 13], sheet: [64, 64] },
  mob_sniffer_body: { path: 'entity/sniffer/sniffer', crop: [64, 108, 32, 24], sheet: [192, 192] },
  mob_sniffer_moss: { path: 'entity/sniffer/sniffer', crop: [102, 0, 25, 32], sheet: [192, 192] },
  mob_sniffer_moss_side: { path: 'entity/sniffer/sniffer', crop: [102, 38, 25, 20], sheet: [192, 192] },
  mob_sniffer_head: { path: 'entity/sniffer/sniffer', crop: [2, 8, 16, 14], sheet: [192, 192] },
  mob_sniffer_head_eye: { path: 'entity/sniffer/sniffer', crop: [36, 26, 16, 14], sheet: [192, 192] },
  mob_sniffer_snout: { path: 'entity/sniffer/sniffer', crop: [10, 66, 24, 12], sheet: [192, 192] },
  mob_sniffer_snout_top: { path: 'entity/sniffer/sniffer', crop: [20, 46, 12, 8], sheet: [192, 192] },
  mob_sniffer_leg: { path: 'entity/sniffer/sniffer', crop: [8, 92, 7, 10], sheet: [192, 192] },
  mob_squid_body: { path: 'entity/squid/squid', crop: [12, 12, 12, 16], sheet: [64, 32] },
  mob_squid_top: { path: 'entity/squid/squid', crop: [12, 0, 12, 12], sheet: [64, 32] },
  mob_squid_tentacle: { path: 'entity/squid/squid', crop: [48, 2, 2, 18], sheet: [64, 32] },
  mob_glow_squid_body: { path: 'entity/squid/glow_squid', crop: [12, 12, 12, 16], sheet: [64, 32] },
  mob_glow_squid_top: { path: 'entity/squid/glow_squid', crop: [12, 0, 12, 12], sheet: [64, 32] },
  mob_glow_squid_tentacle: { path: 'entity/squid/glow_squid', crop: [48, 2, 2, 18], sheet: [64, 32] },
  mob_wolf_face: { path: 'entity/wolf/wolf', crop: [4, 4, 6, 6], sheet: [64, 32] },
  mob_wolf_fur: { path: 'entity/wolf/wolf', crop: [24, 20, 6, 9], sheet: [64, 32] },
  mob_wolf_mane: { path: 'entity/wolf/wolf', crop: [28, 7, 8, 6], sheet: [64, 32] },
  mob_armadillo_face: { path: 'entity/armadillo', crop: [45, 17, 3, 5], sheet: [64, 64] },
  mob_armadillo_head_side: { path: 'entity/armadillo', crop: [43, 17, 2, 5], sheet: [64, 64] },
  mob_armadillo_shell_top: { path: 'entity/armadillo', crop: [12, 40, 8, 12], sheet: [64, 64] },
  mob_armadillo_shell_side: { path: 'entity/armadillo', crop: [0, 52, 12, 8], sheet: [64, 64] },
  mob_armadillo_rolled_top: { path: 'entity/armadillo', crop: [10, 0, 10, 10], sheet: [64, 64] },
  mob_armadillo_rolled_front: { path: 'entity/armadillo', crop: [10, 10, 10, 10], sheet: [64, 64] },
  mob_armadillo_rolled_side: { path: 'entity/armadillo', crop: [0, 10, 10, 10], sheet: [64, 64] },
  mob_armadillo_leg: { path: 'entity/armadillo', crop: [44, 33, 2, 3], sheet: [64, 64] },
  enchanting_book_cover: { path: 'entity/enchanting_table_book', crop: [1, 1, 6, 10], sheet: [64, 32] },
  enchanting_book_spine: { path: 'entity/enchanting_table_book', crop: [12, 1, 2, 10], sheet: [64, 32] },
  enchanting_book_page: { path: 'entity/enchanting_table_book', crop: [1, 11, 5, 8], sheet: [64, 32] },
  underwater_tnt: { path: 'block/tnt_side', tint: [0x58, 0xb8, 0xff] },
  tnt_underwater_side: { path: 'block/tnt_side', tint: [0x58, 0xb8, 0xff] },
  tnt_underwater_top: { path: 'block/tnt_top', tint: [0x58, 0xb8, 0xff] },
  tnt_underwater_bottom: { path: 'block/tnt_bottom', tint: [0x58, 0xb8, 0xff] },
  pale_moss_carpet_side_small: { path: 'block/pale_moss_carpet_side_small', transparent: true },
  pale_moss_carpet_side_tall: { path: 'block/pale_moss_carpet_side_tall', transparent: true },
  particle_bubble: { path: 'particle/bubble', transparent: true },
  particle_flame: { path: 'particle/flame', transparent: true },
  proj_trident_shaft: { path: 'entity/trident', crop: [0, 6, 2, 26], sheet: [32, 32] },
  proj_trident_head: { path: 'entity/trident', crop: [4, 0, 6, 8], sheet: [32, 32], transparent: true },
  proj_arrow_shaft: { path: 'entity/projectiles/arrow', crop: [0, 0, 16, 5], sheet: [32, 32], transparent: true },
  proj_arrow_fletch: { path: 'entity/projectiles/arrow', crop: [0, 5, 5, 5], sheet: [32, 32], transparent: true },
  proj_spectral_arrow_shaft: { path: 'entity/projectiles/spectral_arrow', crop: [0, 0, 16, 5], sheet: [32, 32], transparent: true },
  proj_spectral_arrow_fletch: { path: 'entity/projectiles/spectral_arrow', crop: [0, 5, 5, 5], sheet: [32, 32], transparent: true },
  entity_experience_orb: { path: 'entity/experience_orb', crop: [0, 0, 16, 16], sheet: [64, 64], transparent: true },
  entity_evoker_fangs_base: { path: 'entity/illager/evoker_fangs', crop: [10, 10, 10, 12], sheet: [64, 32] },
  entity_evoker_fangs_top: { path: 'entity/illager/evoker_fangs', crop: [10, 0, 10, 10], sheet: [64, 32] },
  entity_evoker_fangs_jaw: { path: 'entity/illager/evoker_fangs', crop: [50, 8, 8, 14], sheet: [64, 32], transparent: true },
  mob_goat_face: { path: 'entity/goat/goat', crop: [44, 56, 5, 7], sheet: [64, 64] },
  mob_goat_head_side: { path: 'entity/goat/goat', crop: [34, 56, 10, 7], sheet: [64, 64] },
  mob_goat_head_top: { path: 'entity/goat/goat', crop: [44, 46, 5, 10], sheet: [64, 64] },
  mob_goat_body_side: { path: 'entity/goat/goat', crop: [17, 17, 16, 11], sheet: [64, 64] },
  mob_goat_body_top: { path: 'entity/goat/goat', crop: [17, 1, 9, 16], sheet: [64, 64] },
  mob_goat_horn: { path: 'entity/goat/goat', crop: [14, 57, 2, 7], sheet: [64, 64] },
  mob_goat_leg: { path: 'entity/goat/goat', crop: [49, 32, 3, 6], sheet: [64, 64] },
  mob_ocelot_face: { path: 'entity/cat/ocelot', crop: [5, 5, 5, 4], sheet: [64, 32] },
  mob_ocelot_fur: { path: 'entity/cat/ocelot', crop: [26, 6, 6, 16], sheet: [64, 32] },
  mob_pufferfish_big_front: { path: 'entity/fish/pufferfish', crop: [8, 8, 8, 8], sheet: [32, 32] },
  mob_pufferfish_big_side: { path: 'entity/fish/pufferfish', crop: [0, 8, 8, 8], sheet: [32, 32] },
  mob_pufferfish_big_top: { path: 'entity/fish/pufferfish', crop: [8, 0, 8, 8], sheet: [32, 32] },
  mob_pufferfish_med_front: { path: 'entity/fish/pufferfish', crop: [17, 27, 5, 5], sheet: [32, 32] },
  mob_pufferfish_med_top: { path: 'entity/fish/pufferfish', crop: [17, 22, 5, 5], sheet: [32, 32] },
  mob_pufferfish_small_front: { path: 'entity/fish/pufferfish', crop: [3, 27, 3, 2], sheet: [32, 32] },
  mob_pufferfish_small_body: { path: 'entity/fish/pufferfish', crop: [2, 30, 3, 2], sheet: [32, 32] },
};

// Humanoid armor crops in a resource pack
for (const mat of ['iron', 'diamond', 'gold', 'netherite', 'leather', 'chainmail', 'turtle_scute']) {
  const hPath = `entity/equipment/humanoid/${mat}`;
  const lPath = mat === 'turtle_scute' ? hPath : `entity/equipment/humanoid_leggings/${mat}`;
  const tintOpt = mat === 'leather' ? { tint: [0xa0, 0x65, 0x40] } : {};
  PACK_TEX_SPEC[`armor_${mat}_helm_front`] = { path: hPath, crop: [8, 8, 8, 8], sheet: [64, 32], transparent: true, ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_helm_top`] = { path: hPath, crop: [8, 0, 8, 8], sheet: [64, 32], ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_helm_side`] = { path: hPath, crop: [0, 8, 8, 8], sheet: [64, 32], transparent: true, ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_chest_front`] = { path: hPath, crop: [20, 20, 8, 10], sheet: [64, 32], transparent: true, ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_chest_side`] = { path: hPath, crop: [16, 20, 4, 10], sheet: [64, 32], transparent: true, ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_chest_arm`] = { path: hPath, crop: [44, 20, 4, 6], sheet: [64, 32], transparent: true, ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_boot`] = { path: hPath, crop: [4, 26, 4, 6], sheet: [64, 32], ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_leg_waist`] = { path: lPath, crop: [20, 27, 8, 5], sheet: [64, 32], ...tintOpt };
  PACK_TEX_SPEC[`armor_${mat}_leg`] = { path: lPath, crop: [4, 20, 4, 10], sheet: [64, 32], transparent: true, ...tintOpt };
}

const FOLIAGE_TINT_TEX = new Set([
  'oak_leaves', 'jungle_leaves', 'acacia_leaves', 'dark_oak_leaves', 'mangrove_leaves', 'vine', 'lily_pad',
]);
const GRASS_TINT_TEX = new Set([
  'grass_block_top', 'short_grass', 'tall_grass_top', 'tall_grass_bottom', 'fern', 'large_fern_top', 'large_fern_bottom', 'sugar_cane',
]);

// Exact Minecraft 1.21.4 Chiseled Bookshelf 6-slot pixel rectangles on the 16x16 front face
const CHISELED_BOOKSHELF_SLOTS = [
  [1, 1, 4, 6],   // slot 0: top_left
  [6, 1, 4, 6],   // slot 1: top_mid
  [11, 1, 4, 6],  // slot 2: top_right
  [1, 9, 4, 6],   // slot 3: bottom_left
  [6, 9, 4, 6],   // slot 4: bottom_mid
  [11, 9, 4, 6],  // slot 5: bottom_right
];

const POTTERY_SHERDS = new Set([
  'angler', 'archer', 'arms_up', 'blade', 'brewer', 'burn', 'danger', 'explorer',
  'flow', 'friend', 'guster', 'heart', 'heartbreak', 'howl', 'miner', 'mourner',
  'plenty', 'prize', 'scrape', 'sheaf', 'shelter', 'skull', 'snort',
]);
const SHULKER_COLORS = new Set([
  'white', 'orange', 'magenta', 'light_blue', 'yellow', 'lime', 'pink', 'gray',
  'light_gray', 'cyan', 'purple', 'blue', 'brown', 'green', 'red', 'black',
]);

function resolvePackSpec(kind) {
  if (kind && kind.startsWith('sheet:')) return resolveSheetSpec(kind);
  if (kind && kind.startsWith('win:')) return resolveWindowSpec(kind);
  if (
    !kind || kind === 'torch_wood' || kind === 'torch_head_on' || kind === 'torch_head_off' ||
    kind === 'powered_rail_on_emissive' || kind === 'detector_rail_on_emissive' || kind === 'activator_rail_on_emissive' ||
    kind === 'lectern_book_cover' || kind === 'lectern_book_page' ||
    kind === 'exposed_lightning_rod' || kind === 'waxed_exposed_lightning_rod' ||
    kind === 'weathered_lightning_rod' || kind === 'waxed_weathered_lightning_rod' ||
    kind === 'oxidized_lightning_rod' || kind === 'waxed_oxidized_lightning_rod' ||
    kind === 'end_portal_void' || kind.startsWith('banner_pat_')
  ) {
    return null; // Keep crisp dedicated procedural textures (zero network 404s)
  }
  if (kind.startsWith('pottery_')) {
    const sh = kind.slice('pottery_'.length);
    if (POTTERY_SHERDS.has(sh)) {
      return { path: `entity/decorated_pot/${sh}_pottery_pattern`, crop: [1, 0, 14, 16], sheet: [16, 16] };
    }
    return { path: 'entity/decorated_pot/decorated_pot_side', crop: [1, 0, 14, 16], sheet: [16, 16] };
  }
  const beeSpecM = /^mob_bee_(nectar|angry|angry_nectar)_(face|side|body)$/.exec(kind);
  if (beeSpecM) {
    const [, variant, part] = beeSpecM;
    const crop = part === 'face' ? [10, 10, 7, 7] : (part === 'side' ? [0, 10, 10, 7] : [10, 0, 7, 10]);
    return { path: `entity/bee/bee_${variant}`, crop, sheet: [64, 64] };
  }
  const stemM = /^(attached_)?(melon|pumpkin)_stem(?:_age(\d))?$/.exec(kind);
  if (stemM) {
    const isAtt = !!stemM[1];
    const plant = stemM[2];
    const age = stemM[3] !== undefined ? Math.max(0, Math.min(7, Number(stemM[3]))) : (isAtt ? 7 : 5);
    return {
      path: `block/${isAtt ? 'attached_' : ''}${plant}_stem`,
      tint: [Math.min(255, age * 32), Math.max(0, 255 - age * 8), Math.min(255, age * 4)],
      transparent: true,
    };
  }
  const wolfSpecM = /^mob_wolf(?:_(woods|ashen|black|chestnut|rusty|snowy|spotted|striped))?(?:_(tame|angry))?_(face|fur|mane)$/.exec(kind);
  if (wolfSpecM) {
    const [, vName, mood, part] = wolfSpecM;
    const path = `entity/wolf/wolf${vName ? `_${vName}` : ''}${mood ? `_${mood}` : ''}`;
    const crop = part === 'face' ? [4, 4, 6, 6] : (part === 'mane' ? [28, 7, 8, 6] : [24, 20, 6, 9]);
    return { path, crop, sheet: [64, 32] };
  }
  const axoSpecM = /^mob_axolotl_(lucy|wild|gold|cyan|blue)_(face|body)$/.exec(kind);
  if (axoSpecM) {
    const [, vName, part] = axoSpecM;
    return {
      path: `entity/axolotl/axolotl_${vName}`,
      crop: part === 'face' ? [5, 6, 8, 5] : [10, 11, 8, 10],
      sheet: [64, 64],
    };
  }
  const parrotSpecM = /^mob_parrot_(red_blue|blue|green|yellow_blue|grey)_(face|head|body|wing)$/.exec(kind);
  if (parrotSpecM) {
    const [, vName, part] = parrotSpecM;
    const crop = part === 'face' ? [4, 4, 2, 3]
      : (part === 'head' ? [4, 2, 2, 2]
      : (part === 'wing' ? [20, 8, 1, 5] : [6, 11, 3, 6]));
    return { path: `entity/parrot/parrot_${vName}`, crop, sheet: [32, 32] };
  }
  const rabbitSpecM = /^mob_rabbit_(brown|white|black|white_splotched|gold|salt|evil)_(face|fur)$/.exec(kind);
  if (rabbitSpecM) {
    const [, vName, part] = rabbitSpecM;
    const file = vName === 'evil' ? 'caerbannog' : vName;
    return {
      path: `entity/rabbit/${file}`,
      crop: part === 'face' ? [37, 5, 5, 4] : [17, 15, 6, 9],
      sheet: [64, 32],
    };
  }
  const catSpecM = /^mob_cat_(tabby|black|red|siamese|british_shorthair|calico|persian|ragdoll|white|jellie|all_black)_(face|fur)$/.exec(kind);
  if (catSpecM) {
    const [, vName, part] = catSpecM;
    return {
      path: `entity/cat/${vName}`,
      crop: part === 'face' ? [5, 5, 5, 4] : [26, 6, 6, 16],
      sheet: [64, 32],
    };
  }
  if (kind.startsWith('chiseled_bookshelf_slots_')) {
    const bits = kind.slice('chiseled_bookshelf_slots_'.length);
    return {
      path: 'block/chiseled_bookshelf_empty',
      overlay: 'block/chiseled_bookshelf_occupied',
      chiseledSlots: bits,
    };
  }
  if (kind.startsWith('bed_')) {
    const bm = /^bed_([a-z_]+?)_(head_top|foot_top|head_side|foot_side|head_end|foot_end|side|end)$/.exec(kind);
    if (bm) {
      const path = `entity/bed/${bm[1]}`;
      const part = bm[2];
      if (part === 'head_top') return { path, crop: [6, 6, 16, 16], sheet: [64, 64] };
      if (part === 'foot_top') return { path, crop: [6, 28, 16, 16], sheet: [64, 64] };
      if (part === 'foot_side') return { path, crop: [0, 28, 6, 16], rot: -90, sheet: [64, 64] };
      if (part === 'head_side' || part === 'side') return { path, crop: [0, 6, 6, 16], rot: -90, sheet: [64, 64] };
      if (part === 'foot_end') return { path, crop: [22, 22, 16, 6], rot: 180, sheet: [64, 64] };
      return { path, crop: [6, 0, 16, 6], rot: 180, sheet: [64, 64] };
    }
  }
  if (kind.startsWith('shulker_') && (kind.endsWith('_top') || kind.endsWith('_side') || kind.endsWith('_bottom'))) {
    const m = /^shulker_([a-z_]+)_(top|side|bottom)$/.exec(kind);
    if (m && SHULKER_COLORS.has(m[1])) {
      const col = m[1];
      const part = m[2];
      const path = `entity/shulker/shulker_${col}`;
      if (part === 'top') return { path, crop: [16, 0, 16, 16] };
      if (part === 'bottom') return { path, crop: [32, 28, 16, 16] };
      return {
        path,
        layers: [
          { crop: [0, 44, 16, 8], dst: [0, 8, 16, 8] },
          { crop: [0, 16, 16, 12], dst: [0, 0, 16, 12] },
        ],
      };
    }
  }
  const dcm = /^(chest|trapped_chest|copper_chest)_(front|side|top|bottom)_open_(left|right)$/.exec(kind);
  if (dcm) {
    const [, pfx, part, openSide] = dcm;
    if (pfx === 'copper_chest') {
      return { path: 'block/copper_block', copperChestPart: part, copperChestOpen: openSide };
    }
    const baseSpec = PACK_TEX_SPEC[`${pfx}_${part}`];
    if (baseSpec) {
      const dx = openSide === 'left' ? 1 : 0;
      if (baseSpec.layers) {
        return {
          ...baseSpec,
          layers: baseSpec.layers.map((lyr) => ({
            ...lyr,
            crop: [lyr.crop[0] + dx, lyr.crop[1], Math.max(1, lyr.crop[2] - 1), lyr.crop[3]],
          })),
        };
      }
      if (baseSpec.crop) {
        return {
          ...baseSpec,
          crop: [baseSpec.crop[0] + dx, baseSpec.crop[1], Math.max(1, baseSpec.crop[2] - 1), baseSpec.crop[3]],
        };
      }
    }
  }
  if (kind.startsWith('mob_villager_prof_') || kind.startsWith('mob_zombie_villager_prof_')) {
    const isZomb = kind.startsWith('mob_zombie_villager_prof_');
    const rest = kind.slice(isZomb ? 'mob_zombie_villager_prof_'.length : 'mob_villager_prof_'.length);
    const lvlM = /^(.*)_lvl_(stone|iron|gold|emerald|diamond)$/.exec(rest);
    const prof = lvlM ? lvlM[1] : rest;
    const lvl = lvlM ? lvlM[2] : '';
    const baseDir = isZomb ? 'entity/zombie_villager' : 'entity/villager';
    const baseTex = isZomb ? 'entity/zombie_villager/zombie_villager' : 'entity/villager/villager';
    if (prof in VILLAGER_PROF_STYLES) {
      return {
        path: baseTex,
        overlay: `${baseDir}/profession/${prof}`,
        ...(lvl ? { overlay2: `${baseDir}/profession_level/${lvl}` } : {}),
        crop: [22, 26, 8, 12],
        sheet: [64, 64],
      };
    }
  }
  if (kind.startsWith('mob_villager_biome_') || kind.startsWith('mob_zombie_villager_biome_')) {
    const isZomb = kind.startsWith('mob_zombie_villager_biome_');
    const biome = kind.slice(isZomb ? 'mob_zombie_villager_biome_'.length : 'mob_villager_biome_'.length);
    const baseDir = isZomb ? 'entity/zombie_villager' : 'entity/villager';
    const baseTex = isZomb ? 'entity/zombie_villager/zombie_villager' : 'entity/villager/villager';
    if (biome in VILLAGER_BIOME_STYLES) {
      return { path: baseTex, overlay: `${baseDir}/type/${biome}`, crop: [22, 26, 8, 12], sheet: [64, 64] };
    }
  }
  if (kind.startsWith('mob_villager_legs_') || kind.startsWith('mob_zombie_villager_legs_')) {
    const isZomb = kind.startsWith('mob_zombie_villager_legs_');
    const biome = kind.slice(isZomb ? 'mob_zombie_villager_legs_'.length : 'mob_villager_legs_'.length);
    const baseDir = isZomb ? 'entity/zombie_villager' : 'entity/villager';
    const baseTex = isZomb ? 'entity/zombie_villager/zombie_villager' : 'entity/villager/villager';
    if (biome in VILLAGER_BIOME_STYLES) {
      return { path: baseTex, overlay: `${baseDir}/type/${biome}`, crop: [4, 26, 4, 12], sheet: [64, 64] };
    }
  }
  if (kind.startsWith('mob_villager_hat_')) {
    return null;
  }
  if (PACK_TEX_SPEC[kind]) return PACK_TEX_SPEC[kind];
  // Java 1.21.9–26.1 Copper Age blocks (not yet in 1.21.4 CDN packs): map to real 1.21.4 copper textures so zero 404s occur!
  const copperStatueM = /^(?:waxed_)?(?:(exposed|weathered|oxidized)_)?copper_golem_statue$/.exec(kind);
  if (copperStatueM) {
    const stage = copperStatueM[1];
    return { path: stage ? `block/${stage}_copper` : 'block/copper_block' };
  }
  const copperChestM = /^(?:waxed_)?(?:(exposed|weathered|oxidized)_)?copper_chest(?:_(top|bottom|front|side|latch))?$/.exec(kind);
  if (copperChestM) {
    const stage = copperChestM[1];
    const part = copperChestM[2] || 'icon';
    if (part === 'latch') return { path: 'block/oxidized_copper', copperChestPart: 'latch' };
    return { path: stage ? `block/${stage}_copper` : 'block/copper_block', copperChestPart: part };
  }
  const copperRodM = /^(?:waxed_)?(exposed|weathered|oxidized)_lightning_rod$/.exec(kind);
  if (copperRodM) {
    return { path: `block/${copperRodM[1]}_copper` };
  }
  if (kind === 'waxed_lightning_rod') {
    return { path: 'block/lightning_rod' };
  }
  if (/^(?:waxed_)?(?:(?:exposed|weathered|oxidized)_)?copper_bars$/.test(kind)) {
    const st = /(exposed|weathered|oxidized)/.exec(kind)?.[1];
    return { path: st ? `block/${st}_copper_grate` : 'block/copper_grate', transparent: true };
  }
  if (/^(?:waxed_)?(?:(?:exposed|weathered|oxidized)_)?copper_chain$/.test(kind)) {
    return { path: 'block/chain', transparent: true };
  }
  if (/^(?:waxed_)?(?:(?:exposed|weathered|oxidized)_)?copper_lantern$/.test(kind)) {
    return { path: 'block/lantern', transparent: true };
  }
  if (kind === 'copper_torch' || kind === 'copper_wall_torch') {
    return { path: 'block/torch', transparent: true };
  }
  if (kind === 'shelf' || kind.endsWith('_shelf')) {
    const wood = kind.endsWith('_shelf') ? kind.slice(0, -'_shelf'.length) : 'oak';
    return { path: `block/${wood}_planks` };
  }
  if (kind.startsWith('item_')) {
    const raw = kind.slice(5).replace(/^minecraft:/, '');
    const mapped = raw.includes('filter') ? 'stick' : raw;
    return { path: `item/${mapped}`, transparent: true };
  }
  if (/^[a-z0-9_]+$/.test(kind)) {
    const texPath = kind.endsWith('_coral_wall_fan') ? kind.replace(/_wall_fan$/, '_fan') : kind;
    const spec = { path: `block/${texPath}` };
    if (GRASS_TINT_TEX.has(kind)) spec.tint = [0x79, 0xc0, 0x5a];
    else if (FOLIAGE_TINT_TEX.has(kind)) spec.tint = [0x59, 0xae, 0x30];
    else if (kind === 'spruce_leaves') spec.tint = [0x61, 0x99, 0x61];
    else if (kind === 'birch_leaves') spec.tint = [0x80, 0xa7, 0x55];
    if (
      mcAssetState.catalogById.get(kind)?.tr ||
      mcAssetState.catalogByTex.get(kind)?.tr ||
      kind.includes('glass') || kind.includes('leaves') || kind.includes('bars') || kind.includes('lantern') ||
      kind.includes('chain') || kind.includes('torch') || kind.includes('rail') || kind.includes('door') ||
      kind.includes('trapdoor') || kind.includes('grate') || kind.includes('cobweb') || kind.includes('spawner') ||
      kind.includes('scaffolding') || kind.includes('coral_fan') || kind.includes('coral_wall_fan') || kind.includes('dripleaf') ||
      kind.includes('tendril') || kind.includes('amethyst_cluster') || kind.includes('amethyst_bud') || kind.includes('sculk_sensor_amethyst') || kind.includes('vine') || kind.includes('lichen') ||
      kind.includes('frogspawn') || kind.includes('resin_clump') || kind.includes('brewing_stand') ||
      kind.includes('campfire_fire') || kind.includes('ladder') || kind === 'ice' || kind.startsWith('frosted_ice') || kind === 'nether_portal' ||
      kind === 'wither_rose' || kind.includes('pointed_dripstone') || kind.includes('sweet_berry_bush') ||
      kind === 'pink_petals' || kind === 'pink_petals_stem' || kind === 'spore_blossom' || kind === 'spore_blossom_base' ||
      kind === 'tripwire' || kind === 'sculk_vein' || kind === 'lily_pad' || kind.startsWith('vault') || kind.startsWith('mangrove_roots') ||
      kind.includes('kelp') || kind.includes('seagrass') || kind === 'red_mushroom' || kind === 'brown_mushroom' ||
      kind.includes('pale_hanging_moss') || kind.includes('eyeblossom') ||
      kind.startsWith('pitcher_crop_') || kind.startsWith('torchflower_crop_') ||
      kind === 'bamboo_small_leaves' || kind === 'bamboo_large_leaves' || kind === 'bamboo_stage0' ||
      /_stage\d+$/.test(kind) || kind === 'soul_fire_0' || kind === 'fire_0' || kind.startsWith('turtle_egg')
    ) {
      spec.transparent = true;
    }
    return spec;
  }
  return null;
}

function getPackUrl(relPath) {
  return mcAssetState.packBlobUrls.get(relPath) || null;
}

function scheduleAssetNotify() {
  clearTimeout(mcAssetState._notifyTimer);
  mcAssetState._notifyTimer = setTimeout(() => {
    iconCache.clear();
    itemIconCache.clear();
    for (const fn of mcAssetState.listeners) {
      try { fn(); } catch {}
    }
  }, 60);
}

let _overlayScratchCanvas = null;
let _overlayScratchCtx = null;
let _procScratchCanvas = null;
let _procScratchCtx = null;

function getOverlayScratchCtx(w = 16, h = 16) {
  if (!_overlayScratchCanvas) {
    _overlayScratchCanvas = document.createElement('canvas');
    _overlayScratchCanvas.width = w;
    _overlayScratchCanvas.height = h;
    _overlayScratchCtx = _overlayScratchCanvas.getContext('2d', { willReadFrequently: true });
  }
  if (_overlayScratchCanvas.width !== w || _overlayScratchCanvas.height !== h) {
    _overlayScratchCanvas.width = w;
    _overlayScratchCanvas.height = h;
  }
  _overlayScratchCtx.clearRect(0, 0, w, h);
  _overlayScratchCtx.imageSmoothingEnabled = false;
  return _overlayScratchCtx;
}

function drawProceduralFit(kind, ctx) {
  if (kind.startsWith('sheet:')) return drawProceduralSheet(kind, ctx);
  if (kind.startsWith('win:')) return drawProceduralWindow(kind, ctx);
  const dw = ctx.canvas.width || 16;
  const dh = ctx.canvas.height || 16;
  if (dw === 16 && dh === 16) {
    return drawTextureToCanvas(kind, ctx);
  }
  if (!_procScratchCanvas) {
    _procScratchCanvas = document.createElement('canvas');
    _procScratchCanvas.width = 16;
    _procScratchCanvas.height = 16;
    _procScratchCtx = _procScratchCanvas.getContext('2d', { willReadFrequently: true });
  }
  _procScratchCtx.clearRect(0, 0, 16, 16);
  const trans = drawTextureToCanvas(kind, _procScratchCtx);
  ctx.clearRect(0, 0, dw, dh);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(_procScratchCanvas, 0, 0, 16, 16, 0, 0, dw, dh);
  return trans;
}

function drawPackImageToCanvas(ctx, img, spec, overlayImg = null, overlayImg2 = null) {
  const sw = img.naturalWidth || img.width || 16;
  const sh = img.naturalHeight || img.height || 16;
  const dw = ctx.canvas.width || 16;
  const dh = ctx.canvas.height || 16;

  ctx.save();
  ctx.clearRect(0, 0, dw, dh);
  ctx.imageSmoothingEnabled = false;
  if (spec.rot) {
    ctx.translate(dw / 2, dh / 2);
    ctx.rotate((spec.rot * Math.PI) / 180);
    ctx.translate(-dw / 2, -dh / 2);
  }
  if (spec.layers && Array.isArray(spec.layers)) {
    const [baseW, baseH] = spec.sheet || [64, 64];
    const scaleX = sw / baseW;
    const scaleY = sh / baseH;
    for (const lyr of spec.layers) {
      const [cx, cy, cw, ch] = lyr.crop;
      const [dx, dy, dww, dhh] = lyr.dst || [0, 0, 16, 16];
      ctx.drawImage(
        img,
        cx * scaleX, cy * scaleY, cw * scaleX, ch * scaleY,
        (dx * dw) / 16, (dy * dh) / 16, (dww * dw) / 16, (dhh * dh) / 16,
      );
    }
  } else if (spec.crop) {
    const [cx, cy, cw, ch] = spec.crop;
    const isEntity = spec.path && spec.path.startsWith('entity/');
    const [baseW, baseH] = spec.sheet || (isEntity ? [64, 64] : [16, 16]);
    const sx = (cx * sw) / baseW;
    const sy = (cy * (isEntity ? sh : Math.min(sh, sw))) / baseH;
    const sww = (cw * sw) / baseW;
    const shh = (ch * (isEntity ? sh : Math.min(sh, sw))) / baseH;
    ctx.drawImage(img, sx, sy, sww, shh, 0, 0, dw, dh);
  } else {
    // Crop frame 0 of vertical animated texture strips (e.g. water_still, lava_still, magma, sea_lantern)
    const frameH = sh > sw ? sw : sh;
    ctx.drawImage(img, 0, 0, sw, frameH, 0, 0, dw, dh);
  }
  ctx.restore();

  if (spec.clipRightHalf) {
    ctx.clearRect(0, 0, Math.floor(dw / 2), dh);
  }

  if (spec.tint || spec.alpha !== undefined) {
    const id = ctx.getImageData(0, 0, dw, dh);
    const d = id.data;
    const [tr, tg, tb] = spec.tint || [255, 255, 255];
    const alphaMul = spec.alpha !== undefined ? spec.alpha : 1;
    for (let i = 0; i < d.length; i += 4) {
      d[i] = (d[i] * tr) >> 8;
      d[i + 1] = (d[i + 1] * tg) >> 8;
      d[i + 2] = (d[i + 2] * tb) >> 8;
      d[i + 3] = Math.round(d[i + 3] * alphaMul);
    }
    ctx.putImageData(id, 0, 0);
  }

  if (spec.chiseledSlots && overlayImg) {
    const ow = overlayImg.naturalWidth || overlayImg.width || 16;
    const oh = Math.min(overlayImg.naturalHeight || overlayImg.height || 16, ow);
    ctx.imageSmoothingEnabled = false;
    for (let i = 0; i < 6; i++) {
      if (spec.chiseledSlots[i] === '1') {
        const [rx, ry, rw, rh] = CHISELED_BOOKSHELF_SLOTS[i];
        ctx.drawImage(
          overlayImg,
          (rx * ow) / 16, (ry * oh) / 16, (rw * ow) / 16, (rh * oh) / 16,
          (rx * dw) / 16, (ry * dh) / 16, (rw * dw) / 16, (rh * dh) / 16,
        );
      }
    }
  } else if (overlayImg) {
    const tctx = getOverlayScratchCtx(dw, dh);
    const ow = overlayImg.naturalWidth || overlayImg.width || 16;
    const oh = overlayImg.naturalHeight || overlayImg.height || 16;
    if (spec.crop) {
      const [cx, cy, cw, ch] = spec.crop;
      const isEntity = (spec.overlay && spec.overlay.startsWith('entity/')) || (spec.path && spec.path.startsWith('entity/'));
      const [baseW, baseH] = spec.sheet || (isEntity ? [64, 64] : [16, 16]);
      tctx.drawImage(
        overlayImg,
        (cx * ow) / baseW,
        (cy * (isEntity ? oh : Math.min(oh, ow))) / baseH,
        (cw * ow) / baseW,
        (ch * (isEntity ? oh : Math.min(oh, ow))) / baseH,
        0, 0, dw, dh,
      );
    } else {
      tctx.drawImage(overlayImg, 0, 0, ow, oh > ow ? ow : oh, 0, 0, dw, dh);
    }
    if (spec.overlayTint) {
      const id = tctx.getImageData(0, 0, dw, dh);
      const d = id.data;
      const [tr, tg, tb] = spec.overlayTint;
      for (let i = 0; i < d.length; i += 4) {
        d[i] = (d[i] * tr) >> 8;
        d[i + 1] = (d[i + 1] * tg) >> 8;
        d[i + 2] = (d[i + 2] * tb) >> 8;
      }
      tctx.putImageData(id, 0, 0);
    }
    ctx.drawImage(_overlayScratchCanvas, 0, 0);
  }
  if (overlayImg2) {
    const tctx = getOverlayScratchCtx(dw, dh);
    const ow = overlayImg2.naturalWidth || overlayImg2.width || 16;
    const oh = overlayImg2.naturalHeight || overlayImg2.height || 16;
    if (spec.crop) {
      const [cx, cy, cw, ch] = spec.crop;
      const isEntity = (spec.overlay2 && spec.overlay2.startsWith('entity/')) || (spec.path && spec.path.startsWith('entity/'));
      const [baseW, baseH] = spec.sheet || (isEntity ? [64, 64] : [16, 16]);
      tctx.drawImage(
        overlayImg2,
        (cx * ow) / baseW,
        (cy * (isEntity ? oh : Math.min(oh, ow))) / baseH,
        (cw * ow) / baseW,
        (ch * (isEntity ? oh : Math.min(oh, ow))) / baseH,
        0, 0, dw, dh,
      );
    } else {
      tctx.drawImage(overlayImg2, 0, 0, ow, oh > ow ? ow : oh, 0, 0, dw, dh);
    }
    ctx.drawImage(_overlayScratchCanvas, 0, 0);
  }

  if (spec.copperChestPart) {
    const p = spec.copperChestPart;
    const sx = dw / 16;
    const sy = dh / 16;
    const rect = (x, y, w, h, col) => {
      ctx.fillStyle = col;
      ctx.fillRect(Math.round(x * sx), Math.round(y * sy), Math.max(1, Math.round(w * sx)), Math.max(1, Math.round(h * sy)));
    };
    if (p === 'latch') {
      rect(0, 0, 16, 2, 'rgba(220, 250, 240, 0.35)');
      rect(0, 8, 16, 8, 'rgba(18, 52, 44, 0.55)');
      rect(0, 0, 16, 1, 'rgba(24, 58, 48, 0.72)');
      rect(0, 15, 16, 1, 'rgba(24, 58, 48, 0.72)');
    } else {
      const openSide = spec.copperChestOpen || null;
      rect(0, 0, 16, 1, 'rgba(64, 30, 14, 0.82)');
      rect(0, 15, 16, 1, 'rgba(64, 30, 14, 0.82)');
      if (openSide !== 'left') rect(0, 0, 1, 16, 'rgba(64, 30, 14, 0.82)');
      if (openSide !== 'right') rect(15, 0, 1, 16, 'rgba(64, 30, 14, 0.82)');
      rect(openSide === 'left' ? 0 : 1, 1, openSide ? 15 : 14, 1, 'rgba(255, 200, 165, 0.22)');
      if (p === 'front' || p === 'side' || p === 'icon') {
        rect(0, 5, 16, 1, 'rgba(32, 14, 6, 0.90)');
        rect(openSide === 'left' ? 0 : 1, 6, openSide ? 15 : 14, 1, 'rgba(92, 178, 154, 0.30)');
      }
      if ((p === 'front' && !openSide) || p === 'icon') {
        rect(6, 4, 4, 5, 'rgba(32, 14, 6, 0.45)');
        rect(7, 4, 2, 4, p === 'icon' ? '#58c0a2' : 'rgba(88, 192, 162, 0.85)');
        rect(7, 6, 2, 2, 'rgba(38, 104, 88, 0.90)');
      }
    }
  }

  if (spec.copperGolemFace) {
    const sx = dw / 16;
    const sy = dh / 16;
    const rect = (x, y, w, h, col) => {
      ctx.fillStyle = col;
      ctx.fillRect(Math.round(x * sx), Math.round(y * sy), Math.max(1, Math.round(w * sx)), Math.max(1, Math.round(h * sy)));
    };
    // Carved dark copper brow ridge + riveted framing
    rect(0, 0, 16, 1, 'rgba(64, 30, 14, 0.78)');
    rect(0, 15, 16, 1, 'rgba(64, 30, 14, 0.78)');
    rect(1, 3, 14, 2, 'rgba(58, 28, 14, 0.85)');
    rect(2, 2, 3, 1, 'rgba(86, 168, 144, 0.65)');
    rect(11, 2, 3, 1, 'rgba(86, 168, 144, 0.65)');
    // Deep teal recessed sockets + glowing emerald eyes
    rect(2, 5, 4, 3, '#134e4a');
    rect(10, 5, 4, 3, '#134e4a');
    rect(3, 6, 2, 2, '#34d399');
    rect(11, 6, 2, 2, '#34d399');
    rect(3, 6, 1, 1, '#a7f3d0');
    rect(11, 6, 1, 1, '#a7f3d0');
    // Subtle center nose bridge shadow
    rect(6, 9, 4, 5, 'rgba(72, 34, 16, 0.55)');
  }
}

function fetchImageCached(url, onReady) {
  if (typeof Image === 'undefined' || !url) return null;
  const cached = mcAssetState.imageCache.get(url);
  if (cached && cached !== 'loading' && cached !== 'failed') return cached;
  if (cached === 'failed') return null;
  if (cached === 'loading') {
    const waitList = fetchImageCached._waiters.get(url);
    if (waitList && onReady) waitList.push(onReady);
    return null;
  }
  mcAssetState.imageCache.set(url, 'loading');
  fetchImageCached._waiters.set(url, onReady ? [onReady] : []);
  const img = new Image();
  img.onload = () => {
    mcAssetState.imageCache.set(url, img);
    const waiters = fetchImageCached._waiters.get(url) || [];
    fetchImageCached._waiters.delete(url);
    for (const cb of waiters) { try { cb(img); } catch {} }
    scheduleAssetNotify();
  };
  img.onerror = () => {
    mcAssetState.imageCache.set(url, 'failed');
    fetchImageCached._waiters.delete(url);
  };
  img.src = url;
  return null;
}
fetchImageCached._waiters = new Map();

function applyPackTexture(kind, ctx, tex = null, onAsyncApplied = null) {
  const spec = resolvePackSpec(kind);
  if (!spec) return false;
  const url = getPackUrl(spec.path);
  if (!url) return false;
  const overlayUrl = spec.overlay ? getPackUrl(spec.overlay) : null;
  const overlay2Url = spec.overlay2 ? getPackUrl(spec.overlay2) : null;

  const paintAll = (mainImg, ovImg, ovImg2, isAsync) => {
    drawPackImageToCanvas(ctx, mainImg, spec, ovImg || null, ovImg2 || null);
    if (tex) tex.needsUpdate = true;
    if (isAsync && onAsyncApplied) onAsyncApplied(kind);
  };

  const resolveOverlaysAndPaint = (mainImg, isAsync) => {
    let curOv1 = null;
    let curOv2 = null;
    if (overlayUrl) {
      curOv1 = fetchImageCached(overlayUrl, (loadedOv1) => {
        curOv1 = loadedOv1;
        paintAll(mainImg, curOv1, curOv2, true);
      });
    }
    if (overlay2Url) {
      curOv2 = fetchImageCached(overlay2Url, (loadedOv2) => {
        curOv2 = loadedOv2;
        paintAll(mainImg, curOv1, curOv2, true);
      });
    }
    paintAll(mainImg, curOv1, curOv2, isAsync);
  };

  const mainImg = fetchImageCached(url, (loadedMain) => {
    resolveOverlaysAndPaint(loadedMain, true);
  });
  if (mainImg) {
    resolveOverlaysAndPaint(mainImg, false);
    return true;
  }
  return false;
}

function indexCatalog(cat) {
  const list = Array.isArray(cat?.blocks) ? cat.blocks : [];
  mcAssetState.catalog = list;
  mcAssetState.catalogById.clear();
  mcAssetState.catalogByTex.clear();
  for (const b of list) {
    mcAssetState.catalogById.set(b.id, b);
    if (typeof b.f === 'string' && b.f) mcAssetState.catalogByTex.set(b.f, b);
    else if (Array.isArray(b.f)) {
      for (const tf of b.f) {
        if (tf && !mcAssetState.catalogByTex.has(tf)) mcAssetState.catalogByTex.set(tf, b);
      }
    }
  }
}

/** Load the block catalog (ids, shapes, face names and base colours). Textures are drawn in code, never fetched. */
export async function initMinecraftAssets(onUpdate = null) {
  if (onUpdate) mcAssetState.listeners.add(onUpdate);
  if (typeof fetch === 'undefined') return getAssetStatus();
  const cat = await fetch('./mc_catalog.json')
    .then((r) => (r.ok ? r.json() : null))
    .catch(() => null);
  if (cat) indexCatalog(cat);
  notifySourceChanged();
  scheduleAssetNotify();
  return getAssetStatus();
}

export function onAssetsUpdated(cb) {
  if (cb) mcAssetState.listeners.add(cb);
  return () => mcAssetState.listeners.delete(cb);
}

export function getBlockCatalog() {
  return mcAssetState.catalog;
}

export function getCatalogEntry(blockId) {
  return mcAssetState.catalogById.get(blockId) || null;
}

export function getAssetStatus() {
  return {
    pack: hasResourcePack(),
    source: hasResourcePack() ? (mcAssetState.packName || 'Resource Pack') : 'Built-in',
    blockCount: mcAssetState.catalog.length,
    packTextureCount: mcAssetState.packBlobUrls.size,
  };
}

/**
 * Zero-dependency browser ZIP/JAR Resource Pack loader!
 * Extracts `assets/minecraft/textures/{block,item}/*.png` directly in browser memory via DecompressionStream('deflate-raw').
 */
export async function loadResourcePackZip(arrayBuffer, packName = 'Resource Pack') {
  const u8 = new Uint8Array(arrayBuffer);
  const view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);

  // Locate End of Central Directory record (PK\x05\x06)
  let eocd = -1;
  const minPos = Math.max(0, u8.length - 65557);
  for (let i = u8.length - 22; i >= minPos; i--) {
    if (view.getUint32(i, true) === 0x06054b50) { eocd = i; break; }
  }
  if (eocd < 0) throw new Error('Not a valid .zip or .jar Minecraft resource pack.');

  const cdEntries = view.getUint16(eocd + 10, true);
  let ptr = view.getUint32(eocd + 16, true);
  const dec = new TextDecoder('utf-8');

  // Revoke any previous pack Blob URLs
  for (const url of mcAssetState.packBlobUrls.values()) URL.revokeObjectURL(url);
  mcAssetState.packBlobUrls.clear();
  mcAssetState.imageCache.clear();

  // Parse Central Directory synchronously into matching entries, then decompress in parallel batches of 32
  const entries = [];
  for (let i = 0; i < cdEntries && ptr + 46 <= u8.length; i++) {
    if (view.getUint32(ptr, true) !== 0x02014b50) break;
    const method = view.getUint16(ptr + 10, true);
    const compSize = view.getUint32(ptr + 20, true);
    const nameLen = view.getUint16(ptr + 28, true);
    const extraLen = view.getUint16(ptr + 30, true);
    const commentLen = view.getUint16(ptr + 32, true);
    const localOff = view.getUint32(ptr + 42, true);
    const name = dec.decode(u8.subarray(ptr + 46, ptr + 46 + nameLen));
    ptr += 46 + nameLen + extraLen + commentLen;

    const m = /^assets\/minecraft\/textures\/(block|item|particle|entity(?:\/[a-z0-9_]+)*)\/([a-z0-9_]+)\.png$/i.exec(name);
    if (!m) continue;
    if (method !== 0 && method !== 8) continue;

    // Read local file header to find exact payload offset
    if (localOff + 30 > u8.length || view.getUint32(localOff, true) !== 0x04034b50) continue;
    const lNameLen = view.getUint16(localOff + 26, true);
    const lExtraLen = view.getUint16(localOff + 28, true);
    const dataStart = localOff + 30 + lNameLen + lExtraLen;
    const compBytes = u8.subarray(dataStart, dataStart + compSize);
    const key = `${m[1].toLowerCase()}/${m[2].toLowerCase()}`;
    entries.push({ key, method, compBytes });
  }

  let loaded = 0;
  const hasDecomp = typeof DecompressionStream !== 'undefined';
  const BATCH = 32;
  for (let i = 0; i < entries.length; i += BATCH) {
    const slice = entries.slice(i, i + BATCH);
    await Promise.all(slice.map(async ({ key, method, compBytes }) => {
      let pngBytes;
      if (method === 0) {
        pngBytes = compBytes;
      } else if (hasDecomp) {
        try {
          const ds = new DecompressionStream('deflate-raw');
          const buf = await new Response(new Blob([compBytes]).stream().pipeThrough(ds)).arrayBuffer();
          pngBytes = new Uint8Array(buf);
        } catch {
          return;
        }
      } else {
        return;
      }
      const blobUrl = URL.createObjectURL(new Blob([pngBytes], { type: 'image/png' }));
      mcAssetState.packBlobUrls.set(key, blobUrl);
      loaded++;
    }));
  }

  if (loaded === 0) {
    throw new Error('No assets/minecraft/textures/block/*.png files found inside that archive.');
  }
  mcAssetState.packName = packName;
  notifySourceChanged();
  scheduleAssetNotify();
  return { loaded, packName };
}

export function createBlockTextures(THREE, onTextureUpdated = null) {
  const cache = new Map();
  const handleAsyncTexReady = (kind) => {
    if (onTextureUpdated) {
      try { onTextureUpdated(kind); } catch {}
    }
  };

  function refreshAll() {
    for (const [kind, entry] of cache.entries()) {
      const ctx = entry.ctx;
      ctx.imageSmoothingEnabled = false;
      const appliedSync = applyPackTexture(kind, ctx, entry.tex, handleAsyncTexReady);
      if (!appliedSync) {
        drawProceduralFit(kind, ctx);
        entry.tex.needsUpdate = true;
      }
    }
    if (onTextureUpdated) {
      try { onTextureUpdated(null); } catch {}
    }
  }

  // Only refresh all cached textures on global source changes (catalog load or pack swap),
  // NEVER on individual image arrivals (each PNG updates only its own CanvasTexture directly!)
  mcAssetState.sourceListeners.add(refreshAll);

  function getTexture(kind) {
    if (cache.has(kind)) return cache.get(kind);
    const spec = resolvePackSpec(kind);
    const canvas = document.createElement('canvas');
    // Use exact native Mojang pixel dimensions for cropped entity UV textures (6x6 sheep face, 8x10 villager/golem, 18x12 chest, etc.)
    if (spec?.sheetSize) {
      canvas.width = spec.sheetSize[0];
      canvas.height = spec.sheetSize[1];
    } else if (spec?.crop && !spec.rot && spec.crop[2] >= 2 && spec.crop[3] >= 2) {
      canvas.width = spec.crop[2];
      canvas.height = spec.crop[3];
    } else {
      canvas.width = 16;
      canvas.height = 16;
    }
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    ctx.imageSmoothingEnabled = false;
    const tex = new THREE.CanvasTexture(canvas);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.NearestFilter;
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.generateMipmaps = false;

    const appliedSync = applyPackTexture(kind, ctx, tex, handleAsyncTexReady);
    let transparent = !!spec?.transparent;
    if (!appliedSync) {
      const procTrans = drawProceduralFit(kind, ctx);
      transparent = procTrans || transparent;
    }
    tex.needsUpdate = true;
    const entry = { tex, transparent, canvas, ctx };
    cache.set(kind, entry);
    return entry;
  }

  let _scrollScratch = null;
  function animateStripTile(kind, frameIdx) {
    const entry = cache.get(kind);
    if (!entry?.canvas || !entry?.ctx) return false;
    const dw = entry.canvas.width || 16;
    const dh = entry.canvas.height || 16;
    const ctx = entry.ctx;
    ctx.imageSmoothingEnabled = false;
    if (kind === 'end_portal_void') {
      drawEndPortalVoidFrame(ctx, frameIdx, dw, dh);
      entry.tex.needsUpdate = true;
      return true;
    }
    const spec = resolvePackSpec(kind);
    const url = spec ? getPackUrl(spec.path) : null;
    const img = url ? mcAssetState.imageCache.get(url) : null;
    if (img && img !== 'loading' && img !== 'failed') {
      const sw = img.naturalWidth || img.width || 16;
      const sh = img.naturalHeight || img.height || 16;
      if (sh > sw) {
        const frames = Math.max(1, Math.floor(sh / sw));
        const fy = (((frameIdx | 0) % frames) + frames) % frames * sw;
        ctx.clearRect(0, 0, dw, dh);
        ctx.drawImage(img, 0, fy, sw, sw, 0, 0, dw, dh);
        if (spec?.tint || spec?.alpha !== undefined) {
          const id = ctx.getImageData(0, 0, dw, dh);
          const d = id.data;
          const [tr, tg, tb] = spec.tint || [255, 255, 255];
          const alphaMul = spec.alpha !== undefined ? spec.alpha : 1;
          for (let i = 0; i < d.length; i += 4) {
            d[i] = (d[i] * tr) >> 8;
            d[i + 1] = (d[i + 1] * tg) >> 8;
            d[i + 2] = (d[i + 2] * tb) >> 8;
            d[i + 3] = Math.round(d[i + 3] * alphaMul);
          }
          ctx.putImageData(id, 0, 0);
        }
        entry.tex.needsUpdate = true;
        return true;
      }
    }
    // Procedural smooth vertical scroll fallback (zero extra draw calls!)
    if (!_scrollScratch) {
      _scrollScratch = document.createElement('canvas');
      _scrollScratch.width = 16;
      _scrollScratch.height = 16;
    }
    if (_scrollScratch.width !== dw || _scrollScratch.height !== dh) {
      _scrollScratch.width = dw;
      _scrollScratch.height = dh;
    }
    const sctx = _scrollScratch.getContext('2d');
    sctx.imageSmoothingEnabled = false;
    sctx.clearRect(0, 0, dw, dh);
    sctx.drawImage(entry.canvas, 0, 0);
    const shift = 1;
    ctx.clearRect(0, 0, dw, dh);
    if (kind === 'stonecutter_saw') {
      // The blade stays in place; only the teeth travel along its rim
      ctx.save();
      ctx.scale(dw / 16, dh / 16);
      drawSawBlade(ctx, frameIdx | 0);
      ctx.restore();
      entry.tex.needsUpdate = true;
      return true;
    }
    ctx.drawImage(_scrollScratch, 0, shift, dw, dh - shift, 0, 0, dw, dh - shift);
    ctx.drawImage(_scrollScratch, 0, 0, dw, shift, 0, dh - shift, dw, shift);
    entry.tex.needsUpdate = true;
    return true;
  }

  function dispose() {
    mcAssetState.sourceListeners.delete(refreshAll);
    for (const entry of cache.values()) {
      try { entry.tex?.dispose?.(); } catch {}
    }
    cache.clear();
  }

  /** Queue every cached texture for re-upload, e.g. after the WebGL context was restored. */
  function markAllNeedsUpdate() {
    for (const entry of cache.values()) entry.tex.needsUpdate = true;
  }

  return { getTexture, refreshAll, animateStripTile, markAllNeedsUpdate, dispose };
}

/**
 * Dynamic 512x512 2D Static-Chunk Texture Atlas (32x32 = 1,024 crisp 16x16 tiles).
 * Packs eligible 16x16 block textures on demand and auto-repaints tiles via `syncTile` / `syncAll`
 * whenever async Minecraft 1.21.4 PNGs or Resource Pack swaps arrive.
 */
export function createChunkTextureAtlas(THREE, blockTextures) {
  const ATLAS_SIZE = 512;
  const TILE_SIZE = 16;
  const GRID_COLS = ATLAS_SIZE / TILE_SIZE; // 32
  const MAX_TILES = GRID_COLS * GRID_COLS;  // 1,024
  const TILE_SPAN = TILE_SIZE / ATLAS_SIZE; // 0.03125

  const canvas = document.createElement('canvas');
  canvas.width = ATLAS_SIZE;
  canvas.height = ATLAS_SIZE;
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingEnabled = false;

  const tex = new THREE.CanvasTexture(canvas);
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.generateMipmaps = false;

  const tiles = new Map();

  function blitTile(tile) {
    const px0 = tile.col * TILE_SIZE;
    const py0 = tile.row * TILE_SIZE;
    ctx.clearRect(px0, py0, TILE_SIZE, TILE_SIZE);
    ctx.imageSmoothingEnabled = false;
    const src = tile.customCanvas || tile.entry?.canvas;
    if (!src) return;
    const cw = src.width || TILE_SIZE;
    const ch = src.height || TILE_SIZE;
    ctx.drawImage(src, 0, 0, cw, ch, px0, py0, TILE_SIZE, TILE_SIZE);
  }

  function registerCanvasTile(texKey, srcCanvas) {
    if (!texKey || !srcCanvas) return null;
    const existing = tiles.get(texKey);
    if (existing) {
      existing.customCanvas = srcCanvas;
      blitTile(existing);
      tex.needsUpdate = true;
      return existing;
    }
    if (tiles.size >= MAX_TILES) return null;
    const idx = tiles.size;
    const col = idx % GRID_COLS;
    const row = (idx / GRID_COLS) | 0;
    const u0 = (col * TILE_SIZE) / ATLAS_SIZE;
    const u1 = ((col + 1) * TILE_SIZE) / ATLAS_SIZE;
    const v1 = 1 - (row * TILE_SIZE) / ATLAS_SIZE;
    const v0 = 1 - ((row + 1) * TILE_SIZE) / ATLAS_SIZE;
    const tile = { col, row, u0, v0, u1, v1, span: TILE_SPAN, entry: null, customCanvas: srcCanvas };
    tiles.set(texKey, tile);
    blitTile(tile);
    tex.needsUpdate = true;
    return tile;
  }

  function getTile(texKey) {
    if (!texKey) return null;
    const existing = tiles.get(texKey);
    if (existing) return existing;
    if (tiles.size >= MAX_TILES) return null;
    const entry = blockTextures.getTexture(texKey);
    if (
      !entry?.canvas ||
      entry.canvas.width < 1 || entry.canvas.height < 1 ||
      entry.canvas.width > TILE_SIZE || entry.canvas.height > TILE_SIZE
    ) {
      return null;
    }
    const idx = tiles.size;
    const col = idx % GRID_COLS;
    const row = (idx / GRID_COLS) | 0;
    const u0 = (col * TILE_SIZE) / ATLAS_SIZE;
    const u1 = ((col + 1) * TILE_SIZE) / ATLAS_SIZE;
    const v1 = 1 - (row * TILE_SIZE) / ATLAS_SIZE;
    const v0 = 1 - ((row + 1) * TILE_SIZE) / ATLAS_SIZE;
    const tile = { col, row, u0, v0, u1, v1, span: TILE_SPAN, entry };
    tiles.set(texKey, tile);
    blitTile(tile);
    tex.needsUpdate = true;
    return tile;
  }

  function syncTile(texKey) {
    const tile = tiles.get(texKey);
    if (!tile) return false;
    blitTile(tile);
    tex.needsUpdate = true;
    return true;
  }

  function syncAll() {
    if (!tiles.size) return;
    for (const tile of tiles.values()) blitTile(tile);
    tex.needsUpdate = true;
  }

  function dispose() {
    tiles.clear();
    tex.dispose();
  }

  return { tex, canvas, getTile, registerCanvasTile, syncTile, syncAll, dispose, get size() { return tiles.size; } };
}

/**
 * Dynamic 512x512 1:1 Native-Pixel Entity Texture Atlas (16x16 grid of 32x32 cells = 256 slots).
 * Packs native Mojang entity UV crops (4x12, 8x10, 8x12, 16x20, 4x30, etc.) at exact 1:1 pixel ratio
 * with 1px edge clamp padding (zero distortion, zero bleed) plus slot 0 solid white tile for vertex colors.
 */
export function createEntityTextureAtlas(THREE, blockTextures) {
  const ATLAS_SIZE = 1024;
  const CELL_SIZE = 32;
  const GRID_COLS = ATLAS_SIZE / CELL_SIZE; // 32
  const MAX_TILES = GRID_COLS * GRID_COLS;  // 1,024

  const canvas = document.createElement('canvas');
  canvas.width = ATLAS_SIZE;
  canvas.height = ATLAS_SIZE;
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingEnabled = false;

  // Reserve cell 0 (0,0) as a crisp solid white 4x4 tile for vertex-colored solid entity boxes
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, 8, 8);

  const tex = new THREE.CanvasTexture(canvas);
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.generateMipmaps = false;

  const whiteTile = {
    col: 0, row: 0, cw: 4, ch: 4,
    u0: 1 / ATLAS_SIZE, u1: 5 / ATLAS_SIZE,
    v0: 1 - 5 / ATLAS_SIZE, v1: 1 - 1 / ATLAS_SIZE,
    entry: null,
  };
  const tiles = new Map();
  let nextIdx = 1;
  // Whole entity sheets are shelved upward from the bottom rows; single-face cells keep growing downward from the top.
  let sheetTopRow = GRID_COLS;
  const sheetShelves = []; // { row, rows, nextCol }
  const subTiles = new Map();

  function allocSheetCells(cols, rows) {
    for (const s of sheetShelves) {
      if (s.rows === rows && s.nextCol + cols <= GRID_COLS) {
        const col = s.nextCol;
        s.nextCol += cols;
        return { col, row: s.row };
      }
    }
    const row = sheetTopRow - rows;
    if (row <= (((nextIdx - 1) / GRID_COLS) | 0)) return null;
    sheetTopRow = row;
    sheetShelves.push({ row, rows, nextCol: cols });
    return { col: 0, row };
  }

  function getSheetTile(texKey) {
    const existing = tiles.get(texKey);
    if (existing) return existing;
    const entry = blockTextures.getTexture(texKey);
    const cw = entry?.canvas?.width || 0;
    const ch = entry?.canvas?.height || 0;
    if (!cw || !ch || cw > 256 || ch > 256) return null;
    const at = allocSheetCells(Math.ceil(cw / CELL_SIZE), Math.ceil(ch / CELL_SIZE));
    if (!at) return null;
    const tile = { ...at, cw, ch, entry, isSheet: true };
    tiles.set(texKey, tile);
    blitTile(tile);
    tex.needsUpdate = true;
    return tile;
  }

  // `sheet:<name>#x,y,w,h[,flags]` -> UV rectangle inside the shelved sheet (flags: h = mirror U, v = mirror V)
  function getSheetFaceTile(texKey) {
    const cached = subTiles.get(texKey);
    if (cached) return cached;
    const hash = texKey.indexOf('#');
    const sheet = getSheetTile(texKey.slice(0, hash));
    if (!sheet) return null;
    const [xs, ys, ws, hs, fl = ''] = texKey.slice(hash + 1).split(',');
    const x0 = sheet.col * CELL_SIZE + Number(xs);
    const y0 = sheet.row * CELL_SIZE + Number(ys);
    const eps = 0.06;
    let u0 = (x0 + eps) / ATLAS_SIZE;
    let u1 = (x0 + Number(ws) - eps) / ATLAS_SIZE;
    let v1 = 1 - (y0 + eps) / ATLAS_SIZE;
    let v0 = 1 - (y0 + Number(hs) - eps) / ATLAS_SIZE;
    if (fl.includes('h')) { const s = u0; u0 = u1; u1 = s; }
    if (fl.includes('v')) { const s = v0; v0 = v1; v1 = s; }
    const t = { u0, u1, v0, v1 };
    subTiles.set(texKey, t);
    return t;
  }

  function blitTile(tile) {
    if (!tile.entry?.canvas) return;
    const px0 = tile.col * CELL_SIZE;
    const py0 = tile.row * CELL_SIZE;
    const cw = tile.cw;
    const ch = tile.ch;
    if (tile.isSheet) {
      ctx.clearRect(px0, py0, cw, ch);
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(tile.entry.canvas, px0, py0);
      return;
    }
    ctx.clearRect(px0, py0, CELL_SIZE, CELL_SIZE);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(tile.entry.canvas, 0, 0, cw, ch, px0, py0, cw, ch);
    // 1px edge clamp padding on right/bottom when texture is smaller than cell
    if (cw < CELL_SIZE) {
      ctx.drawImage(tile.entry.canvas, cw - 1, 0, 1, ch, px0 + cw, py0, 1, ch);
    }
    if (ch < CELL_SIZE) {
      ctx.drawImage(tile.entry.canvas, 0, ch - 1, cw, 1, px0, py0 + ch, cw, 1);
    }
  }

  function getWhiteTile() {
    return whiteTile;
  }

  function getTile(texKey) {
    if (!texKey) return null;
    if (texKey === '__white__') return whiteTile;
    if (texKey.startsWith('sheet:')) return texKey.includes('#') ? getSheetFaceTile(texKey) : getSheetTile(texKey);
    const existing = tiles.get(texKey);
    if (existing) return existing;
    if (nextIdx >= Math.min(MAX_TILES, sheetTopRow * GRID_COLS)) return null;
    const entry = blockTextures.getTexture(texKey);
    const cw = entry?.canvas?.width || 0;
    const ch = entry?.canvas?.height || 0;
    if (!entry?.canvas || cw < 1 || ch < 1 || cw > CELL_SIZE || ch > CELL_SIZE) {
      return null;
    }
    const idx = nextIdx++;
    const col = idx % GRID_COLS;
    const row = (idx / GRID_COLS) | 0;
    const px0 = col * CELL_SIZE;
    const py0 = row * CELL_SIZE;
    const eps = 0.02 / ATLAS_SIZE;
    const tile = {
      col, row, cw, ch, entry,
      u0: px0 / ATLAS_SIZE + eps,
      u1: (px0 + cw) / ATLAS_SIZE - eps,
      v1: 1 - py0 / ATLAS_SIZE - eps,
      v0: 1 - (py0 + ch) / ATLAS_SIZE + eps,
    };
    tiles.set(texKey, tile);
    blitTile(tile);
    tex.needsUpdate = true;
    return tile;
  }

  function syncTile(texKey) {
    const tile = tiles.get(texKey);
    if (!tile) return false;
    blitTile(tile);
    tex.needsUpdate = true;
    return true;
  }

  function syncAll() {
    if (!tiles.size) return;
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, 8, 8);
    for (const tile of tiles.values()) blitTile(tile);
    tex.needsUpdate = true;
  }

  function dispose() {
    tiles.clear();
    tex.dispose();
  }

  return { tex, canvas, getTile, getWhiteTile, syncTile, syncAll, dispose, get size() { return tiles.size; } };
}

/**
 * Composite multi-slot CanvasTexture (e.g., 48x16 Redstone Dust sheet or 32x32 Minecart hull sheet)
 * that stays synced whenever any source texture finishes loading asynchronously.
 */
export function createCompositeTexture(THREE, blockTextures, width, height, slots) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingEnabled = false;

  const resolved = slots.map((s) => ({ ...s, entry: blockTextures.getTexture(s.kind) }));
  const tex = new THREE.CanvasTexture(canvas);
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.generateMipmaps = false;

  function drawSlot(s) {
    ctx.clearRect(s.x, s.y, s.w, s.h);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(s.entry.canvas, 0, 0, s.entry.canvas.width, s.entry.canvas.height, s.x, s.y, s.w, s.h);
  }

  for (const s of resolved) drawSlot(s);
  tex.needsUpdate = true;

  function sync(updatedKind = null) {
    let dirty = false;
    for (const s of resolved) {
      if (!updatedKind || s.kind === updatedKind) {
        drawSlot(s);
        dirty = true;
      }
    }
    if (dirty) tex.needsUpdate = true;
  }

  return { tex, canvas, sync };
}

// --- Crisp 48x48 Minecraft-style Hotbar, Creative Browser & Inventory Icon Renderers ---
const iconCache = new Map();
const itemIconCache = new Map();
const miniTexCache = new Map();
const miniTexIconDeps = new Map(); // miniTexKind -> Set<hotbarKind>
const miniTexItemDeps = new Map(); // miniTexKind -> Set<itemKey>
let _activeHotbarRenderKey = null;
let _activeItemRenderKey = null;

mcAssetState.sourceListeners.add(() => {
  iconCache.clear();
  itemIconCache.clear();
  miniTexCache.clear();
  miniTexIconDeps.clear();
  miniTexItemDeps.clear();
});

let _itemScratchCanvas = null;
let _itemScratchCtx = null;
let _itemIsoScratchCanvas = null;
let _itemIsoScratchCtx = null;
let _hotbarScratchCanvas = null;
let _hotbarScratchCtx = null;

function getItemScratch() {
  if (!_itemScratchCanvas) {
    _itemScratchCanvas = document.createElement('canvas');
    _itemScratchCanvas.width = 32;
    _itemScratchCanvas.height = 32;
    _itemScratchCtx = _itemScratchCanvas.getContext('2d');
  }
  _itemScratchCtx.setTransform(1, 0, 0, 1, 0, 0);
  _itemScratchCtx.clearRect(0, 0, 32, 32);
  _itemScratchCtx.imageSmoothingEnabled = false;
  return { canvas: _itemScratchCanvas, ctx: _itemScratchCtx };
}

function getItemIsoScratch() {
  if (!_itemIsoScratchCanvas) {
    _itemIsoScratchCanvas = document.createElement('canvas');
    _itemIsoScratchCanvas.width = 48;
    _itemIsoScratchCanvas.height = 48;
    _itemIsoScratchCtx = _itemIsoScratchCanvas.getContext('2d');
  }
  _itemIsoScratchCtx.setTransform(1, 0, 0, 1, 0, 0);
  _itemIsoScratchCtx.clearRect(0, 0, 48, 48);
  _itemIsoScratchCtx.imageSmoothingEnabled = false;
  return { canvas: _itemIsoScratchCanvas, ctx: _itemIsoScratchCtx };
}

function getHotbarScratch() {
  if (!_hotbarScratchCanvas) {
    _hotbarScratchCanvas = document.createElement('canvas');
    _hotbarScratchCanvas.width = 48;
    _hotbarScratchCanvas.height = 48;
    _hotbarScratchCtx = _hotbarScratchCanvas.getContext('2d');
  }
  _hotbarScratchCtx.setTransform(1, 0, 0, 1, 0, 0);
  _hotbarScratchCtx.clearRect(0, 0, 48, 48);
  _hotbarScratchCtx.imageSmoothingEnabled = false;
  return { canvas: _hotbarScratchCanvas, ctx: _hotbarScratchCtx };
}

function drawIsoCube(ctx, topTex, leftTex, rightTex) {
  const drawFace = (srcCanvas, a, b, c, d, e, f, shade) => {
    ctx.save();
    ctx.transform(a, b, c, d, e, f);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(srcCanvas, 0, 0, 16, 16);
    if (shade > 0) {
      ctx.fillStyle = `rgba(0,0,0,${shade})`;
      ctx.fillRect(0, 0, 16, 16);
    }
    ctx.restore();
  };
  const s = 1.08;
  drawFace(topTex, s, 0.52 * s, -s, 0.52 * s, 24, 6.5, 0.0);
  drawFace(leftTex, s, 0.52 * s, 0, 1.18 * s, 24 - 16 * s, 6.5 + 8.32 * s, 0.2);
  drawFace(rightTex, s, -0.52 * s, 0, 1.18 * s, 24, 6.5 + 16.64 * s, 0.34);
}

function drawIsoSlab(ctx, topTex, sideTex) {
  const drawFace = (srcCanvas, a, b, c, d, e, f, shade) => {
    ctx.save();
    ctx.transform(a, b, c, d, e, f);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(srcCanvas, 0, 0, 16, 16);
    if (shade > 0) { ctx.fillStyle = `rgba(0,0,0,${shade})`; ctx.fillRect(0, 0, 16, 16); }
    ctx.restore();
  };
  const s = 1.08;
  drawFace(topTex, s, 0.52 * s, -s, 0.52 * s, 24, 15.5, 0.0);
  drawFace(sideTex, s, 0.52 * s, 0, 0.58 * s, 24 - 16 * s, 15.5 + 8.32 * s, 0.2);
  drawFace(sideTex, s, -0.52 * s, 0, 0.58 * s, 24, 15.5 + 16.64 * s, 0.34);
}

/**
 * W20-V1: Painter's-order isometric multi-box renderer in 16px Minecraft coordinates -> 48x48 crisp icon!
 * Each box: { from: [x1,y1,z1], to: [x2,y2,z2], top, left, right, uvTop?, uvLeft?, uvRight? }
 */
function drawIsoBoxes(ctx, boxes) {
  const s = 1.08;
  const isoX = (x, z) => 24 + (x - z) * s;
  const isoY = (x, y, z) => 6.5 + (x + z) * 0.52 * s + (16 - y) * 1.18 * s;

  const drawQuad = (texKey, sx0, sy0, ax, ay, bx, by, uv, shade) => {
    if (!texKey) return;
    const src = typeof texKey === 'string' ? makeMiniTex(texKey) : texKey;
    const [u0, v0, u1, v1] = uv || [0, 0, 16, 16];
    const sw = Math.max(0.1, u1 - u0);
    const sh = Math.max(0.1, v1 - v0);
    ctx.save();
    ctx.transform(ax / sw, ay / sw, bx / sh, by / sh, sx0, sy0);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(src, u0, v0, sw, sh, 0, 0, sw, sh);
    if (shade > 0) {
      ctx.fillStyle = `rgba(0,0,0,${shade})`;
      ctx.fillRect(0, 0, sw, sh);
    }
    ctx.restore();
  };

  const sorted = boxes.slice().sort((a, b) => {
    const ka = (a.from[0] + a.to[0]) + (a.from[2] + a.to[2]) + (a.from[1] + a.to[1]) * 0.85;
    const kb = (b.from[0] + b.to[0]) + (b.from[2] + b.to[2]) + (b.from[1] + b.to[1]) * 0.85;
    return ka - kb;
  });

  for (let i = 0; i < sorted.length; i++) {
    const b = sorted[i];
    const [x1, y1, z1] = b.from;
    const [x2, y2, z2] = b.to;
    const dx = x2 - x1;
    const dy = y2 - y1;
    const dz = z2 - z1;
    if (dx <= 0 || dy <= 0 || dz <= 0) continue;
    const topTex = b.top || b.tex;
    const leftTex = b.left || b.side || b.tex;
    const rightTex = b.right || b.side || b.tex;
    // Left face (+Z at z=z2): x goes x1->x2, y goes y2->y1
    drawQuad(
      leftTex,
      isoX(x1, z2), isoY(x1, y2, z2),
      dx * s, dx * 0.52 * s,
      0, dy * 1.18 * s,
      b.uvLeft || [x1, 16 - y2, x2, 16 - y1],
      0.20,
    );
    // Right face (+X at x=x2): z goes z2->z1, y goes y2->y1
    drawQuad(
      rightTex,
      isoX(x2, z2), isoY(x2, y2, z2),
      dz * s, -dz * 0.52 * s,
      0, dy * 1.18 * s,
      b.uvRight || [16 - z2, 16 - y2, 16 - z1, 16 - y1],
      0.34,
    );
    // Top face (+Y at y=y2): x goes x1->x2, z goes z1->z2
    drawQuad(
      topTex,
      isoX(x1, z1), isoY(x1, y2, z1),
      dx * s, dx * 0.52 * s,
      -dz * s, dz * 0.52 * s,
      b.uvTop || [x1, z1, x2, z2],
      0.0,
    );
  }
}

const HEAD_TEX = {
  skeleton_skull: { face: 'mob_skeleton_face', head: 'mob_skeleton_head' },
  skeleton_wall_skull: { face: 'mob_skeleton_face', head: 'mob_skeleton_head' },
  wither_skeleton_skull: { face: 'mob_wither_skeleton_face', head: 'mob_wither_skeleton_head' },
  wither_skeleton_wall_skull: { face: 'mob_wither_skeleton_face', head: 'mob_wither_skeleton_head' },
  zombie_head: { face: 'mob_zombie_face', head: 'mob_zombie_head' },
  zombie_wall_head: { face: 'mob_zombie_face', head: 'mob_zombie_head' },
  creeper_head: { face: 'mob_creeper_face', head: 'mob_creeper_head' },
  creeper_wall_head: { face: 'mob_creeper_face', head: 'mob_creeper_head' },
  player_head: { face: 'mob_player_face', head: 'mob_player_head' },
  player_wall_head: { face: 'mob_player_face', head: 'mob_player_head' },
  dragon_head: { face: 'mob_dragon_face', head: 'mob_dragon_head' },
  dragon_wall_head: { face: 'mob_dragon_face', head: 'mob_dragon_head' },
  piglin_head: { face: 'mob_piglin_face', head: 'mob_piglin_head' },
  piglin_wall_head: { face: 'mob_piglin_face', head: 'mob_piglin_head' },
};

const ICON_SPRITES = new Set([
  'ladder', 'chain', 'iron_bars', 'pointed_dripstone', 'cobweb', 'vine',
  'torch', 'wall_torch', 'soul_torch', 'soul_wall_torch', 'redstone_torch', 'redstone_wall_torch',
  'rail', 'powered_rail', 'detector_rail', 'activator_rail',
  'lantern', 'soul_lantern', 'tripwire_hook', 'lever', 'bamboo', 'sugar_cane', 'kelp',
  'lily_pad', 'glow_lichen', 'sculk_vein', 'seagrass', 'dead_bush', 'fern', 'short_grass', 'tall_grass',
  'brown_mushroom', 'red_mushroom', 'crimson_fungus', 'warped_fungus', 'nether_wart', 'sweet_berry_bush',
  'resin_clump', 'frogspawn',
]);

const ICON_BOXES = {
  cauldron: (kind) => {
    const boxes = [
      { from: [0, 0, 0], to: [4, 3, 4], tex: 'cauldron_side' },
      { from: [12, 0, 0], to: [16, 3, 4], tex: 'cauldron_side' },
      { from: [0, 0, 12], to: [4, 3, 16], tex: 'cauldron_side' },
      { from: [12, 0, 12], to: [16, 3, 16], tex: 'cauldron_side' },
      { from: [2, 3, 2], to: [14, 4, 14], top: 'cauldron_inner', side: 'cauldron_side' },
      { from: [0, 3, 0], to: [16, 16, 2], top: 'cauldron_top', side: 'cauldron_side' },
      { from: [0, 3, 2], to: [2, 16, 14], top: 'cauldron_top', side: 'cauldron_side' },
    ];
    if (kind === 'water_cauldron' || kind === 'lava_cauldron' || kind === 'powder_snow_cauldron' || kind === 'potion_cauldron') {
      const ftex = kind === 'lava_cauldron' ? 'lava' : (kind === 'powder_snow_cauldron' ? 'powder_snow' : 'water');
      boxes.push({ from: [2, 4, 2], to: [14, 13, 14], top: ftex, side: ftex });
    }
    boxes.push(
      { from: [14, 3, 2], to: [16, 16, 14], top: 'cauldron_top', side: 'cauldron_side' },
      { from: [0, 3, 14], to: [16, 16, 16], top: 'cauldron_top', side: 'cauldron_side' },
    );
    return boxes;
  },
  composter: () => [
    { from: [2, 0, 2], to: [14, 2, 14], top: 'composter_compost', side: 'composter_side' },
    { from: [0, 0, 0], to: [16, 16, 2], top: 'composter_top', side: 'composter_side' },
    { from: [0, 0, 2], to: [2, 16, 14], top: 'composter_top', side: 'composter_side' },
    { from: [14, 0, 2], to: [16, 16, 14], top: 'composter_top', side: 'composter_side' },
    { from: [0, 0, 14], to: [16, 16, 16], top: 'composter_top', side: 'composter_side' },
  ],
  anvil: (kind) => {
    const topT = kind === 'chipped_anvil' ? 'chipped_anvil_top' : (kind === 'damaged_anvil' ? 'damaged_anvil_top' : 'anvil_top');
    return [
      { from: [2, 0, 2], to: [14, 4, 14], tex: 'anvil' },
      { from: [3, 4, 4], to: [13, 5, 12], tex: 'anvil' },
      { from: [4, 5, 6], to: [12, 10, 10], tex: 'anvil' },
      { from: [0, 10, 3], to: [16, 16, 13], top: topT, side: 'anvil' },
    ];
  },
  bell: () => [
    { from: [0, 0, 6], to: [2, 16, 10], tex: 'stone' },
    { from: [14, 0, 6], to: [16, 16, 10], tex: 'stone' },
    { from: [2, 13, 7], to: [14, 15, 9], tex: 'dark_oak_planks' },
    { from: [4, 3, 4], to: [12, 5, 12], tex: 'gold_block' },
    { from: [5, 5, 5], to: [11, 12, 11], tex: 'gold_block' },
  ],
  scaffolding: () => [
    { from: [0, 0, 0], to: [2, 14, 2], tex: 'scaffolding_side' },
    { from: [14, 0, 0], to: [16, 14, 2], tex: 'scaffolding_side' },
    { from: [0, 0, 14], to: [2, 14, 16], tex: 'scaffolding_side' },
    { from: [14, 0, 14], to: [16, 14, 16], tex: 'scaffolding_side' },
    { from: [0, 14, 0], to: [16, 16, 16], top: 'scaffolding_top', side: 'scaffolding_side' },
  ],
  grindstone: () => [
    { from: [2, 0, 6], to: [4, 7, 10], tex: 'dark_oak_log' },
    { from: [12, 0, 6], to: [14, 7, 10], tex: 'dark_oak_log' },
    { from: [2, 7, 5], to: [4, 13, 11], tex: 'grindstone_pivot' },
    { from: [12, 7, 5], to: [14, 13, 11], tex: 'grindstone_pivot' },
    { from: [4, 4, 2], to: [12, 16, 14], top: 'grindstone_round', left: 'grindstone_round', right: 'grindstone_side' },
  ],
  campfire: (kind) => {
    const isSoul = kind.includes('soul');
    const log = isSoul ? 'soul_campfire_log_lit' : 'campfire_log_lit';
    const fire = isSoul ? 'soul_campfire_fire' : 'campfire_fire';
    return [
      { from: [0, 0, 1], to: [16, 4, 5], tex: log },
      { from: [0, 0, 11], to: [16, 4, 15], tex: log },
      { from: [1, 3, 0], to: [5, 7, 16], tex: log },
      { from: [11, 3, 0], to: [15, 7, 16], tex: log },
      { from: [5, 5, 5], to: [11, 14, 11], tex: fire },
    ];
  },
  brewing_stand: () => [
    { from: [9, 0, 5], to: [15, 2, 11], tex: 'brewing_stand_base' },
    { from: [1, 0, 1], to: [7, 2, 7], tex: 'brewing_stand_base' },
    { from: [1, 0, 9], to: [7, 2, 15], tex: 'brewing_stand_base' },
    { from: [7, 0, 7], to: [9, 14, 9], tex: 'brewing_stand', uvTop: [7, 7, 9, 9], uvLeft: [7, 2, 9, 16], uvRight: [7, 2, 9, 16] },
  ],
  enchanting_table: () => [
    { from: [0, 0, 0], to: [16, 12, 16], top: 'enchanting_table_top', side: 'enchanting_table_side', uvLeft: [0, 4, 16, 16], uvRight: [0, 4, 16, 16] },
    { from: [4, 13, 5], to: [12, 15.5, 11], top: 'enchanting_book_page', side: 'enchanting_book_cover' },
  ],
  sculk_sensor: (kind) => {
    const boxes = [
      { from: [0, 0, 0], to: [16, 8, 16], top: 'sculk_sensor_top', side: 'sculk_sensor_side', uvLeft: [0, 8, 16, 16], uvRight: [0, 8, 16, 16] },
      { from: [2, 8, 2], to: [5, 15, 5], tex: 'sculk_sensor_tendril_active' },
      { from: [11, 8, 2], to: [14, 15, 5], tex: 'sculk_sensor_tendril_active' },
      { from: [2, 8, 11], to: [5, 15, 14], tex: 'sculk_sensor_tendril_active' },
      { from: [11, 8, 11], to: [14, 15, 14], tex: 'sculk_sensor_tendril_active' },
    ];
    if (kind === 'calibrated_sculk_sensor') {
      boxes.push({ from: [6, 8, 6], to: [10, 16, 10], tex: 'amethyst_block' });
    }
    return boxes;
  },
  daylight_detector: () => [
    { from: [0, 0, 0], to: [16, 6, 16], top: 'daylight_detector_top', side: 'daylight_detector_side', uvLeft: [0, 10, 16, 16], uvRight: [0, 10, 16, 16] },
  ],
  heavy_core: () => [
    { from: [4, 2, 4], to: [12, 10, 12], top: 'heavy_core_top', side: 'heavy_core_side', uvTop: [0, 0, 16, 16], uvLeft: [0, 0, 16, 16], uvRight: [0, 0, 16, 16] },
  ],
  cake: () => [
    { from: [1, 0, 1], to: [15, 8, 15], top: 'cake_top', side: 'cake_side', uvTop: [1, 1, 15, 15], uvLeft: [1, 8, 15, 16], uvRight: [1, 8, 15, 16] },
  ],
  piston: (kind) => {
    const face = kind === 'sticky_piston' ? 'sticky_piston_face' : 'piston_face';
    return [
      { from: [0, 0, 0], to: [16, 12, 16], top: 'piston_back', side: 'piston_side', uvLeft: [0, 4, 16, 16], uvRight: [0, 4, 16, 16] },
      { from: [0, 12, 0], to: [16, 16, 16], top: face, side: 'piston_side', uvLeft: [0, 0, 16, 4], uvRight: [0, 0, 16, 4] },
    ];
  },
  stairs: (kind) => {
    const [top, left, right] = resolveCatalogFaceKeys(kind);
    return [
      { from: [0, 0, 0], to: [16, 8, 16], top, left, right },
      { from: [0, 8, 0], to: [16, 16, 8], top, left, right },
    ];
  },
  slab: (kind) => {
    if (kind === 'top_slab' || kind === 'smooth_stone_slab') {
      return [{ from: [0, 0, 0], to: [16, 8, 16], top: 'smooth_stone', side: 'smooth_stone_slab_side', uvLeft: [0, 8, 16, 16], uvRight: [0, 8, 16, 16] }];
    }
    const [top, left, right] = resolveCatalogFaceKeys(kind);
    return [{ from: [0, 0, 0], to: [16, 8, 16], top, left, right }];
  },
  fence: (kind) => {
    const [tex] = resolveCatalogFaceKeys(kind);
    return [
      { from: [6, 0, 1], to: [10, 16, 5], tex },
      { from: [6, 0, 11], to: [10, 16, 15], tex },
      { from: [7, 12, 5], to: [9, 15, 11], tex },
      { from: [7, 6, 5], to: [9, 9, 11], tex },
    ];
  },
  wall: (kind) => {
    const [tex] = resolveCatalogFaceKeys(kind);
    return [
      { from: [4, 0, 4], to: [12, 16, 12], tex },
      { from: [5, 0, 0], to: [11, 13, 4], tex },
      { from: [5, 0, 12], to: [11, 13, 16], tex },
    ];
  },
  trapdoor: (kind) => {
    const tex = kind === 'trapdoor' ? 'oak_trapdoor' : kind.replace(/^waxed_/, '');
    return [{ from: [0, 0, 0], to: [16, 3, 16], tex, uvTop: [0, 0, 16, 16], uvLeft: [0, 13, 16, 16], uvRight: [0, 13, 16, 16] }];
  },
  pressure_plate: (kind) => {
    const [tex] = resolveCatalogFaceKeys(kind === 'pressure_plate' ? 'stone' : kind);
    return [{ from: [1, 0, 1], to: [15, 2, 15], tex }];
  },
};

function makeMiniTex(kind) {
  if (_activeHotbarRenderKey) {
    let set = miniTexIconDeps.get(kind);
    if (!set) { set = new Set(); miniTexIconDeps.set(kind, set); }
    set.add(_activeHotbarRenderKey);
  }
  if (_activeItemRenderKey) {
    let set = miniTexItemDeps.get(kind);
    if (!set) { set = new Set(); miniTexItemDeps.set(kind, set); }
    set.add(_activeItemRenderKey);
  }
  if (miniTexCache.has(kind)) return miniTexCache.get(kind);
  const c = document.createElement('canvas');
  c.width = 16;
  c.height = 16;
  const ctx = c.getContext('2d', { willReadFrequently: true });
  ctx.imageSmoothingEnabled = false;
  const appliedSync = applyPackTexture(kind, ctx, null, () => {
    const hDeps = miniTexIconDeps.get(kind);
    if (hDeps) { for (const k of hDeps) iconCache.delete(k); }
    const iDeps = miniTexItemDeps.get(kind);
    if (iDeps) { for (const k of iDeps) itemIconCache.delete(k); }
  });
  if (!appliedSync) {
    drawTextureToCanvas(kind, ctx);
  }
  miniTexCache.set(kind, c);
  return c;
}

/** Resolve [top, left, right] texture keys for any of the 1,087 Minecraft blocks. */
export function resolveCatalogFaceKeys(blockId) {
  const entry = mcAssetState.catalogById.get(blockId);
  if (!entry || !entry.f) return [blockId, blockId, blockId];
  const f = entry.f;
  if (typeof f === 'string') return [f, f, f];
  if (Array.isArray(f) && f.length === 3) return [f[0], f[2], f[2]];
  if (Array.isArray(f) && f.length === 6) return [f[2], f[5], f[0]];
  return [blockId, blockId, blockId];
}

/**
 * Render a crisp 32x32 Minecraft pixel-art item icon data URL for inventory slots.
 */
export function renderItemIcon(itemName) {
  const key = String(itemName || 'generic').toLowerCase().replace(/^minecraft:/, '');
  if (itemIconCache.has(key)) return itemIconCache.get(key);

  const { canvas, ctx } = getItemScratch();
  const prevItemKey = _activeItemRenderKey;
  _activeItemRenderKey = key;
  try {
    const catBlock = mcAssetState.catalogById.get(key);
    if (key.includes('shulker') || key.includes('cobble') || key.includes('stone') || (catBlock && catBlock.shape === 'cube')) {
      const { canvas: tmp, ctx: tctx } = getItemIsoScratch();
      if (key.includes('shulker')) {
        const dyed = /^([a-z_]+)_shulker_box$/.exec(key.replace(/^minecraft:/, ''));
        const pfx = dyed && SHULKER_COLORS.has(dyed[1]) ? `shulker_${dyed[1]}` : 'shulker';
        drawIsoCube(tctx, makeMiniTex(`${pfx}_top`), makeMiniTex(`${pfx}_side`), makeMiniTex(`${pfx}_side`));
      } else if (catBlock) {
        const [topK, leftK, rightK] = resolveCatalogFaceKeys(key);
        drawIsoCube(tctx, makeMiniTex(topK), makeMiniTex(leftK), makeMiniTex(rightK));
      } else {
        const texKey = key.includes('cobble') ? 'cobblestone' : 'smooth_stone';
        drawIsoCube(tctx, makeMiniTex(texKey), makeMiniTex(texKey), makeMiniTex(texKey));
      }
      ctx.drawImage(tmp, 0, 0, 32, 32);
    } else {
      const sprite = makeMiniTex(`item_${key}`);
      ctx.drawImage(sprite, 0, 0, 32, 32);
    }
  } finally {
    _activeItemRenderKey = prevItemKey;
  }

  const url = canvas.toDataURL('image/png');
  itemIconCache.set(key, url);
  return url;
}

/**
 * Render a crisp 48x48 Minecraft-style hotbar / Creative Browser thumbnail for ANY of the 1,087 blocks.
 */
export function renderHotbarIcon(kind) {
  if (iconCache.has(kind)) return iconCache.get(kind);
  const { canvas, ctx } = getHotbarScratch();
  const prevHotbarKey = _activeHotbarRenderKey;
  _activeHotbarRenderKey = kind;
  try {
    const catEntry = mcAssetState.catalogById.get(kind);

    if (kind === 'dust' || kind === 'redstone_wire') {
      ctx.drawImage(makeMiniTex('item_redstone'), 0, 0, 48, 48);
    } else if (kind === 'torch' || kind === 'redstone_torch') {
      const t = makeMiniTex('redstone_torch');
      if (hasResourcePack()) {
        ctx.drawImage(t, 0, 0, 48, 48);
      } else {
        const p = (x, y, w, h, col) => { ctx.fillStyle = col; ctx.fillRect(x * 3, y * 3, w * 3, h * 3); };
        p(7, 6, 2, 8, '#7a5229'); p(8, 6, 1, 8, '#5c3c1c');
        p(6, 3, 4, 4, '#c81610'); p(7, 4, 2, 2, '#ff7a6b');
      }
    } else if (kind === 'lever') {
      if (hasResourcePack()) {
        ctx.drawImage(makeMiniTex('lever'), 0, 0, 48, 48);
      } else {
        const p = (x, y, w, h, col) => { ctx.fillStyle = col; ctx.fillRect(x * 3, y * 3, w * 3, h * 3); };
        p(5, 11, 6, 3, '#78787c'); p(6, 11, 4, 1, '#9c9ca0');
        p(7, 4, 2, 8, '#8a5f32'); p(7, 4, 2, 2, '#b07b42');
      }
    } else if (kind === 'button' || kind.endsWith('_button')) {
      const [top] = resolveCatalogFaceKeys(kind === 'button' ? 'stone' : kind);
      const t = makeMiniTex(top);
      ctx.drawImage(t, 0, 0, 16, 16, 10, 17, 28, 14);
      ctx.strokeStyle = 'rgba(0,0,0,0.45)'; ctx.lineWidth = 2; ctx.strokeRect(10, 17, 28, 14);
    } else if (kind === 'repeater' || kind === 'comparator') {
      const top = makeMiniTex(kind === 'repeater' ? 'repeater_top_on' : 'comparator_top_on');
      const side = makeMiniTex('diode_side');
      ctx.save();
      const s = 1.08;
      ctx.save(); ctx.transform(s, 0.5 * s, -s, 0.5 * s, 24, 17); ctx.drawImage(top, 0, 0, 16, 16); ctx.restore();
      ctx.save(); ctx.transform(s, 0.5 * s, 0, 0.25 * s, 24 - 16 * s, 17 + 8 * s); ctx.drawImage(side, 0, 0, 16, 16); ctx.fillStyle = 'rgba(0,0,0,0.22)'; ctx.fillRect(0, 0, 16, 16); ctx.restore();
      ctx.save(); ctx.transform(s, -0.5 * s, 0, 0.25 * s, 24, 17 + 16 * s); ctx.drawImage(side, 0, 0, 16, 16); ctx.fillStyle = 'rgba(0,0,0,0.35)'; ctx.fillRect(0, 0, 16, 16); ctx.restore();
      const drawPeg = (x, y, lit) => {
        ctx.fillStyle = '#6c4924'; ctx.fillRect(x, y, 4, 9);
        ctx.fillStyle = lit ? '#d91a12' : '#52120f'; ctx.fillRect(x - 1, y - 3, 6, 4);
        if (lit) { ctx.fillStyle = '#ff9688'; ctx.fillRect(x + 1, y - 2, 2, 2); }
      };
      if (kind === 'repeater') { drawPeg(16, 20, true); drawPeg(28, 14, true); }
      else { drawPeg(15, 22, true); drawPeg(22, 25, true); drawPeg(29, 16, true); }
      ctx.restore();
    } else if (kind === 'piston' || kind === 'sticky_piston') {
      drawIsoBoxes(ctx, ICON_BOXES.piston(kind));
    } else if (HEAD_TEX[kind]) {
      const ht = HEAD_TEX[kind];
      drawIsoBoxes(ctx, [{
        from: [3, 2, 3], to: [13, 12, 13],
        top: ht.head, left: ht.face, right: ht.head,
        uvTop: [0, 0, 16, 16], uvLeft: [0, 0, 16, 16], uvRight: [0, 0, 16, 16],
      }]);
    } else if (kind === 'cauldron' || kind === 'water_cauldron' || kind === 'lava_cauldron' || kind === 'powder_snow_cauldron' || kind === 'potion_cauldron') {
      drawIsoBoxes(ctx, ICON_BOXES.cauldron(kind));
    } else if (kind === 'composter') {
      drawIsoBoxes(ctx, ICON_BOXES.composter(kind));
    } else if (kind === 'anvil' || kind === 'chipped_anvil' || kind === 'damaged_anvil') {
      drawIsoBoxes(ctx, ICON_BOXES.anvil(kind));
    } else if (kind === 'bell') {
      drawIsoBoxes(ctx, ICON_BOXES.bell(kind));
    } else if (kind === 'scaffolding') {
      drawIsoBoxes(ctx, ICON_BOXES.scaffolding(kind));
    } else if (kind === 'grindstone') {
      drawIsoBoxes(ctx, ICON_BOXES.grindstone(kind));
    } else if (kind === 'campfire' || kind === 'soul_campfire') {
      drawIsoBoxes(ctx, ICON_BOXES.campfire(kind));
    } else if (kind === 'brewing_stand') {
      drawIsoBoxes(ctx, ICON_BOXES.brewing_stand(kind));
    } else if (kind === 'enchanting_table') {
      drawIsoBoxes(ctx, ICON_BOXES.enchanting_table(kind));
    } else if (kind === 'sculk_sensor' || kind === 'calibrated_sculk_sensor') {
      drawIsoBoxes(ctx, ICON_BOXES.sculk_sensor(kind));
    } else if (kind === 'daylight_detector') {
      drawIsoBoxes(ctx, ICON_BOXES.daylight_detector(kind));
    } else if (kind === 'heavy_core') {
      drawIsoBoxes(ctx, ICON_BOXES.heavy_core(kind));
    } else if (kind === 'cake') {
      drawIsoBoxes(ctx, ICON_BOXES.cake(kind));
    } else if (kind === 'trapdoor' || kind.endsWith('_trapdoor') || catEntry?.shape === 'trapdoor') {
      drawIsoBoxes(ctx, ICON_BOXES.trapdoor(kind));
    } else if (kind === 'pressure_plate' || kind.endsWith('_pressure_plate') || catEntry?.shape === 'plate') {
      drawIsoBoxes(ctx, ICON_BOXES.pressure_plate(kind));
    } else if (catEntry?.shape === 'stairs' || kind.endsWith('_stairs')) {
      drawIsoBoxes(ctx, ICON_BOXES.stairs(kind));
    } else if (catEntry?.shape === 'fence' || kind.endsWith('_fence')) {
      drawIsoBoxes(ctx, ICON_BOXES.fence(kind));
    } else if (catEntry?.shape === 'wall' || kind.endsWith('_wall')) {
      drawIsoBoxes(ctx, ICON_BOXES.wall(kind));
    } else if (kind === 'observer') {
      drawIsoCube(ctx, makeMiniTex('observer_top_icon'), makeMiniTex('observer_face'), makeMiniTex('observer_side'));
    } else if (kind === 'lamp' || kind === 'redstone_lamp') {
      drawIsoCube(ctx, makeMiniTex('lamp_on'), makeMiniTex('lamp_on'), makeMiniTex('lamp_on'));
    } else if (kind === 'copper_bulb') {
      drawIsoCube(ctx, makeMiniTex('copper_bulb_on'), makeMiniTex('copper_bulb_on'), makeMiniTex('copper_bulb_on'));
    } else if (kind === 'barrel') {
      drawIsoCube(ctx, makeMiniTex('barrel_top'), makeMiniTex('barrel'), makeMiniTex('barrel'));
    } else if (kind === 'chest' || kind === 'trapped_chest') {
      const pfx = kind === 'trapped_chest' ? 'trapped_chest' : 'chest';
      drawIsoCube(ctx, makeMiniTex(`${pfx}_top`), makeMiniTex(kind === 'chest' ? 'chest' : `${pfx}_front`), makeMiniTex(`${pfx}_side`));
    } else if (kind === 'copper_chest') {
      drawIsoCube(ctx, makeMiniTex('copper_chest_top'), makeMiniTex('copper_chest_front'), makeMiniTex('copper_chest_side'));
    } else if (kind === 'shelf') {
      drawIsoCube(ctx, makeMiniTex('shelf_top'), makeMiniTex('shelf_front'), makeMiniTex('shelf_side'));
    } else if (kind === 'ender_chest') {
      drawIsoCube(ctx, makeMiniTex('ender_chest_top'), makeMiniTex('ender_chest'), makeMiniTex('ender_chest_side'));
    } else if (kind === 'shulker_box') {
      drawIsoCube(ctx, makeMiniTex('shulker_top'), makeMiniTex('shulker_side'), makeMiniTex('shulker_side'));
    } else if (kind.endsWith('_shulker_box')) {
      const col = kind.slice(0, -'_shulker_box'.length);
      drawIsoCube(ctx, makeMiniTex(`shulker_${col}_top`), makeMiniTex(`shulker_${col}_side`), makeMiniTex(`shulker_${col}_side`));
    } else if (kind === 'chiseled_bookshelf') {
      drawIsoCube(ctx, makeMiniTex('chiseled_bookshelf_top'), makeMiniTex('chiseled_bookshelf_occupied'), makeMiniTex('chiseled_bookshelf_side'));
    } else if (kind === 'lectern') {
      const topT = makeMiniTex('lectern_top');
      const frontT = makeMiniTex('lectern_front');
      const sideT = makeMiniTex('lectern_sides');
      const baseT = makeMiniTex('lectern_base');
      drawIsoSlab(ctx, baseT, sideT);
      ctx.drawImage(frontT, 0, 0, 8, 12, 18, 18, 12, 18);
      ctx.save();
      ctx.transform(1.05, 0.35, -0.95, 0.55, 24, 9);
      ctx.drawImage(topT, 0, 0, 16, 16);
      ctx.restore();
    } else if (kind === 'hopper') {
      const hSide = makeMiniTex('hopper');
      const hTop = makeMiniTex('hopper_top');
      const hIn = makeMiniTex('hopper_inside');
      // Isometric tapered hopper bowl + funnel + spout rendered from live Mojang / procedural hopper textures
      ctx.save();
      ctx.save(); ctx.transform(1.08, 0.54, -1.08, 0.54, 24, 5); ctx.drawImage(hTop, 0, 0, 16, 16); ctx.restore();
      ctx.save(); ctx.transform(0.76, 0.38, -0.76, 0.38, 24, 8.5); ctx.drawImage(hIn, 0, 0, 16, 16); ctx.restore();
      ctx.save(); ctx.transform(1.08, 0.54, 0, 0.45, 6.7, 13.6); ctx.drawImage(hSide, 0, 0, 16, 16); ctx.fillStyle = 'rgba(0,0,0,0.16)'; ctx.fillRect(0, 0, 16, 16); ctx.restore();
      ctx.save(); ctx.transform(1.08, -0.54, 0, 0.45, 24, 22.2); ctx.drawImage(hSide, 0, 0, 16, 16); ctx.fillStyle = 'rgba(0,0,0,0.32)'; ctx.fillRect(0, 0, 16, 16); ctx.restore();
      ctx.drawImage(hSide, 0, 0, 16, 16, 15, 27, 18, 7);
      ctx.fillStyle = 'rgba(0,0,0,0.24)'; ctx.fillRect(24, 27, 9, 7);
      ctx.drawImage(hSide, 0, 0, 16, 16, 20, 34, 8, 8);
      ctx.fillStyle = 'rgba(0,0,0,0.28)'; ctx.fillRect(24, 34, 4, 8);
      ctx.restore();
    } else if (kind.endsWith('_bed')) {
      const col = kind.slice(0, -4);
      drawIsoSlab(ctx, makeMiniTex(`bed_${col}_head_top`), makeMiniTex(`bed_${col}_side`));
    } else if (kind === 'top_slab' || catEntry?.shape === 'slab' || kind.endsWith('_slab')) {
      drawIsoBoxes(ctx, ICON_BOXES.slab(kind));
    } else if (
      ICON_SPRITES.has(kind) ||
      kind.endsWith('_door') || kind.endsWith('_sapling') || kind.endsWith('_coral') || kind.endsWith('_coral_fan') ||
      kind.endsWith('_pane') || kind.endsWith('_bars') || kind.endsWith('_torch') || kind.endsWith('_rail') ||
      (catEntry && ['cross', 'torch', 'lantern', 'chain', 'rod', 'rail', 'pane', 'door', 'candle', 'pot', 'ladder'].includes(catEntry.shape))
    ) {
      const spriteKey = kind.endsWith('_door') ? `item_${kind}` : resolveCatalogFaceKeys(kind)[0];
      ctx.drawImage(makeMiniTex(spriteKey), 4, 4, 40, 40);
    } else if (catEntry) {
      const [topK, leftK, rightK] = resolveCatalogFaceKeys(kind);
      drawIsoCube(ctx, makeMiniTex(topK), makeMiniTex(leftK), makeMiniTex(rightK));
    } else {
      const tex = makeMiniTex(kind);
      drawIsoCube(ctx, tex, tex, tex);
    }
  } finally {
    _activeHotbarRenderKey = prevHotbarKey;
  }

  const url = canvas.toDataURL('image/png');
  iconCache.set(kind, url);
  return url;
}
