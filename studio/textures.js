/**
 * Official Minecraft 1.21.4 Texture Loader + Browser Resource Pack (.zip/.jar) Unpacker +
 * Full 1,087-Block Procedural Pixel-Art Fallback + Hotbar/Creative Browser Icon Renderer.
 *
 * Zero copyrighted assets are bundled in the repo:
 *  - When served via `python cli.py studio`, auto-loads real Mojang 1.21.4 PNGs from the
 *    user's local client jar via `/api/mc/assets/tex/{block,item,entity}/...`.
 *  - In standalone static browser mode, users can drag-and-drop any Minecraft `.jar` or
 *    Resource Pack `.zip` straight into the viewport (`loadResourcePackZip`).
 *  - Offline without a jar, every one of Minecraft's 1,087 blocks still renders with
 *    authentic material pixel art in its exact Mojang RGB color from `mc_catalog.json`.
 */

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

function hash2d(x, y, seed = 1) {
  let h = (x * 374761393 + y * 668265263 + seed * 1442695041) | 0;
  h = ((h ^ (h >> 13)) * 1274126177) | 0;
  return ((h ^ (h >> 16)) >>> 0) / 4294967295;
}

function clampByte(v) {
  return Math.max(0, Math.min(255, Math.round(v)));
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
    px(ctx, 0, 5, '#5a5a5a', 11, 1);
    px(ctx, 0, 11, '#5a5a5a', 11, 1);
    px(ctx, 11, 0, '#4c4c50', 2, 16);
    px(ctx, 11, 2, '#888890', 1, 3);
    px(ctx, 11, 11, '#888890', 1, 3);
    px(ctx, 13, 0, '#b8945f', 3, 16);
    px(ctx, 15, 0, '#caa873', 1, 16);
    px(ctx, 13, 0, '#7d6038', 1, 16);
  } else {
    px(ctx, 7, 0, '#5a5a5a', 1, 16);
    px(ctx, 11, 0, '#5a5a5a', 1, 16);
    px(ctx, 5, 5, '#5a5a5a', 11, 1);
    px(ctx, 5, 11, '#5a5a5a', 11, 1);
    px(ctx, 3, 0, '#4c4c50', 2, 16);
    px(ctx, 4, 2, '#888890', 1, 3);
    px(ctx, 4, 11, '#888890', 1, 3);
    px(ctx, 0, 0, '#b8945f', 3, 16);
    px(ctx, 0, 0, '#caa873', 1, 16);
    px(ctx, 2, 0, '#7d6038', 1, 16);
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

function drawTextureToCanvas(kind, ctx) {
  ctx.clearRect(0, 0, 16, 16);

  if (kind.startsWith('item_')) {
    return drawItemSprite(kind.slice(5), ctx);
  }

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
  if (kind.endsWith('_concrete')) {
    const w = kind.replace('_concrete', '_wool');
    fillGrain(ctx, WOOL_PALETTE[w] || [130, 134, 140], 4, kind.length * 17);
    return false;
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
      for (const y of [0, 4, 8, 12]) px(ctx, 0, y, '#6b512e', 16, 1);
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
    case 'copper_bulb_off': {
      fillGrain(ctx, [178, 96, 68], 10, 10);
      px(ctx, 0, 0, '#6e3826', 16, 1); px(ctx, 0, 15, '#6e3826', 16, 1);
      px(ctx, 0, 0, '#6e3826', 1, 16); px(ctx, 15, 0, '#6e3826', 1, 16);
      px(ctx, 3, 3, '#4a2b20', 10, 10);
      px(ctx, 4, 4, '#2f1c16', 8, 8);
      px(ctx, 6, 6, '#5c382c', 4, 4);
      px(ctx, 7, 3, '#884733', 2, 10);
      px(ctx, 3, 7, '#884733', 10, 2);
      return false;
    }
    case 'copper_bulb_on': {
      fillGrain(ctx, [196, 108, 74], 10, 11);
      px(ctx, 0, 0, '#7d3e28', 16, 1); px(ctx, 0, 15, '#7d3e28', 16, 1);
      px(ctx, 0, 0, '#7d3e28', 1, 16); px(ctx, 15, 0, '#7d3e28', 1, 16);
      px(ctx, 3, 3, '#e89535', 10, 10);
      px(ctx, 4, 4, '#ffd264', 8, 8);
      px(ctx, 6, 6, '#fff6cc', 4, 4);
      px(ctx, 7, 3, '#c86f34', 2, 10);
      px(ctx, 3, 7, '#c86f34', 10, 2);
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
      px(ctx, 0, 8, '#5a5a5a', 16, 1);
      px(ctx, 0, 12, '#5a5a5a', 16, 1);
      px(ctx, 5, 5, '#5a5a5a', 1, 4);
      px(ctx, 11, 5, '#5a5a5a', 1, 4);
      px(ctx, 8, 9, '#5a5a5a', 1, 4);
      px(ctx, 0, 3, '#4c4c50', 16, 2);
      px(ctx, 2, 3, '#888890', 3, 1);
      px(ctx, 11, 3, '#888890', 3, 1);
      px(ctx, 0, 0, '#b8945f', 16, 3);
      px(ctx, 0, 0, '#caa873', 16, 1);
      px(ctx, 0, 2, '#7d6038', 16, 1);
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
    case 'piston_face': {
      fillGrain(ctx, [178, 144, 92], 10, 14, 6);
      px(ctx, 0, 0, '#7c5d32', 16, 1); px(ctx, 0, 15, '#7c5d32', 16, 1);
      px(ctx, 0, 0, '#7c5d32', 1, 16); px(ctx, 15, 0, '#7c5d32', 1, 16);
      px(ctx, 4, 4, '#9e7a48', 8, 8);
      px(ctx, 5, 5, '#bd965e', 6, 6);
      return false;
    }
    case 'sticky_piston_face': {
      drawTextureToCanvas('piston_face', ctx);
      px(ctx, 3, 3, '#69b34c', 10, 10);
      px(ctx, 2, 5, '#69b34c', 12, 6);
      px(ctx, 5, 2, '#69b34c', 6, 12);
      px(ctx, 4, 4, '#88d466', 7, 6);
      px(ctx, 5, 5, '#a6ea84', 3, 3);
      px(ctx, 10, 9, '#55963b', 2, 2);
      return false;
    }
    case 'piston_back': {
      fillGrain(ctx, [96, 96, 98], 12, 15);
      px(ctx, 0, 0, '#444448', 16, 2); px(ctx, 0, 14, '#444448', 16, 2);
      px(ctx, 0, 0, '#444448', 2, 16); px(ctx, 14, 0, '#444448', 2, 16);
      px(ctx, 3, 3, '#646468', 10, 10);
      return false;
    }
    case 'observer_face': {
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
    case 'slime': {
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
    case 'honey': {
      px(ctx, 0, 0, 'rgba(235, 164, 34, 0.78)', 16, 16);
      px(ctx, 2, 2, 'rgba(250, 196, 56, 0.9)', 12, 12);
      px(ctx, 4, 4, 'rgba(255, 224, 112, 0.94)', 8, 7);
      px(ctx, 0, 0, 'rgba(186, 116, 18, 0.94)', 16, 1);
      px(ctx, 0, 15, 'rgba(186, 116, 18, 0.94)', 16, 1);
      px(ctx, 0, 0, 'rgba(186, 116, 18, 0.94)', 1, 16);
      px(ctx, 15, 0, 'rgba(186, 116, 18, 0.94)', 1, 16);
      return true;
    }
    case 'glass': {
      // Clean modern Minecraft 1.14+ Glass: crisp light-blue edge + delicate 1px diagonal corner glints
      px(ctx, 0, 0, 'rgba(205, 232, 248, 0.14)', 16, 16);
      px(ctx, 0, 0, 'rgba(218, 240, 252, 0.86)', 16, 1);
      px(ctx, 0, 15, 'rgba(186, 218, 238, 0.86)', 16, 1);
      px(ctx, 0, 0, 'rgba(218, 240, 252, 0.86)', 1, 16);
      px(ctx, 15, 0, 'rgba(186, 218, 238, 0.86)', 1, 16);
      px(ctx, 2, 2, 'rgba(255, 255, 255, 0.72)', 1, 1);
      px(ctx, 3, 2, 'rgba(255, 255, 255, 0.55)', 1, 1);
      px(ctx, 2, 3, 'rgba(255, 255, 255, 0.55)', 1, 1);
      px(ctx, 13, 13, 'rgba(255, 255, 255, 0.52)', 1, 1);
      px(ctx, 12, 13, 'rgba(255, 255, 255, 0.36)', 1, 1);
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
    case 'target': {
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
    case 'hopper': {
      fillGrain(ctx, [72, 74, 78], 8, 22);
      px(ctx, 0, 0, '#36383d', 16, 1); px(ctx, 0, 15, '#36383d', 16, 1);
      px(ctx, 0, 0, '#36383d', 1, 16); px(ctx, 15, 0, '#36383d', 1, 16);
      px(ctx, 2, 2, '#5c5e66', 12, 1);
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
    case 'furnace_top': {
      fillGrain(ctx, [112, 114, 118], 9, 50);
      px(ctx, 0, 0, '#5a5c60', 16, 1); px(ctx, 0, 15, '#5a5c60', 16, 1);
      px(ctx, 0, 0, '#5a5c60', 1, 16); px(ctx, 15, 0, '#5a5c60', 1, 16);
      px(ctx, 2, 2, '#92949a', 12, 1); px(ctx, 2, 2, '#92949a', 1, 12);
      return false;
    }
    case 'furnace': {
      fillGrain(ctx, [118, 120, 124], 11, 51);
      px(ctx, 0, 0, '#54565a', 16, 1); px(ctx, 0, 15, '#54565a', 16, 1);
      px(ctx, 0, 0, '#54565a', 1, 16); px(ctx, 15, 0, '#54565a', 1, 16);
      px(ctx, 3, 2, '#1f2024', 10, 5);
      px(ctx, 3, 10, '#1f2024', 10, 4);
      return false;
    }
    case 'crafter': {
      fillGrain(ctx, [132, 134, 138], 8, 24);
      px(ctx, 0, 0, '#505258', 16, 1); px(ctx, 0, 15, '#505258', 16, 1);
      px(ctx, 0, 0, '#505258', 1, 16); px(ctx, 15, 0, '#505258', 1, 16);
      px(ctx, 3, 4, '#a63428', 10, 8);
      px(ctx, 5, 6, '#23252b', 6, 4);
      return false;
    }
    case 'crafter_top': {
      fillGrain(ctx, [138, 140, 144], 6, 52);
      px(ctx, 0, 0, '#4f5158', 16, 1); px(ctx, 0, 15, '#4f5158', 16, 1);
      px(ctx, 0, 0, '#4f5158', 1, 16); px(ctx, 15, 0, '#4f5158', 1, 16);
      px(ctx, 2, 2, '#7d5734', 12, 12);
      for (const p of [5, 9]) {
        px(ctx, p, 2, '#3d2a18', 1, 12);
        px(ctx, 2, p, '#3d2a18', 12, 1);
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
    case 'tnt': {
      fillGrain(ctx, [202, 50, 38], 10, 26);
      px(ctx, 0, 5, '#ececec', 16, 6);
      px(ctx, 2, 6, '#1a1a1a', 3, 1); px(ctx, 3, 6, '#1a1a1a', 1, 4);
      px(ctx, 6, 6, '#1a1a1a', 1, 4); px(ctx, 7, 7, '#1a1a1a', 1, 1);
      px(ctx, 8, 8, '#1a1a1a', 1, 1); px(ctx, 9, 6, '#1a1a1a', 1, 4);
      px(ctx, 11, 6, '#1a1a1a', 3, 1); px(ctx, 12, 6, '#1a1a1a', 1, 4);
      return false;
    }
    case 'sand': {
      fillGrain(ctx, [220, 206, 154], 12, 27);
      return false;
    }
    case 'blue_ice': {
      fillGrain(ctx, [118, 170, 242], 12, 28);
      px(ctx, 2, 2, '#9ecaff', 5, 2);
      px(ctx, 9, 10, '#9ecaff', 4, 2);
      return false;
    }
    case 'water': {
      px(ctx, 0, 0, 'rgba(46, 120, 232, 0.56)', 16, 16);
      return true;
    }
    case 'lava': {
      fillGrain(ctx, [236, 98, 22], 24, 29);
      px(ctx, 3, 4, '#ffd44a', 4, 2);
      px(ctx, 9, 10, '#ffd44a', 5, 2);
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
      fillGrain(ctx, [106, 68, 48], 10, 31);
      px(ctx, 0, 0, '#4c2e1e', 16, 1); px(ctx, 0, 15, '#4c2e1e', 16, 1);
      px(ctx, 0, 0, '#4c2e1e', 1, 16); px(ctx, 15, 0, '#4c2e1e', 1, 16);
      return false;
    }
    case 'redstone_dust_line': {
      px(ctx, 6, 0, '#ffffff', 4, 16);
      px(ctx, 5, 2, 'rgba(255,255,255,0.75)', 1, 3);
      px(ctx, 10, 6, 'rgba(255,255,255,0.75)', 1, 3);
      px(ctx, 5, 11, 'rgba(255,255,255,0.75)', 1, 3);
      return true;
    }
    case 'sculk_sensor': {
      fillGrain(ctx, [14, 62, 76], 10, 32);
      px(ctx, 3, 3, '#1cc8d0', 2, 10);
      px(ctx, 11, 3, '#1cc8d0', 2, 10);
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
    case 'soul_sand':
    case 'soul_soil': {
      fillGrain(ctx, [82, 62, 48], 11, kind === 'soul_sand' ? 71 : 72);
      px(ctx, 3, 3, '#33241a', 3, 3); px(ctx, 10, 4, '#33241a', 3, 3);
      px(ctx, 6, 9, '#2b1e15', 4, 4);
      return false;
    }
    case 'beehive_front':
    case 'bee_nest_front': {
      const isNest = kind.includes('nest');
      fillGrain(ctx, isNest ? [204, 158, 72] : [172, 134, 82], 9, 73, 6);
      for (const y of [0, 4, 8, 12]) px(ctx, 0, y, isNest ? '#8c6522' : '#7a592e', 16, 1);
      px(ctx, 2, 5, '#2b1c0e', 12, 3);
      px(ctx, 3, 6, '#f5b82e', 10, 1);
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
      px(ctx, 2, 0, '#7d5a32', 2, 16);
      px(ctx, 12, 0, '#7d5a32', 2, 16);
      for (const y of [2, 6, 10, 14]) px(ctx, 2, y, '#9c7344', 12, 2);
      return true;
    }
    default: {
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
      if (kind.includes('planks')) {
        fillGrain(ctx, rgb, 10, hashStr(kind), 14);
        const seam = `rgb(${clampByte(rgb[0] * 0.68)},${clampByte(rgb[1] * 0.68)},${clampByte(rgb[2] * 0.68)})`;
        for (const y of [0, 4, 8, 12]) px(ctx, 0, y, seam, 16, 1);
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
        fillGrain(ctx, rgb, 18, hashStr(kind));
        for (let y = 0; y < 16; y += 3) {
          for (let x = (y % 2); x < 16; x += 3) {
            if (hash2d(x, y, hashStr(kind)) > 0.65) ctx.clearRect(x, y, 1, 1);
          }
        }
        return true;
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
// Official Minecraft 1.21.4 Catalog & Real Mojang Texture Loader (Server + ZIP)
// ============================================================================

const mcAssetState = {
  catalog: [],
  catalogById: new Map(),
  catalogByTex: new Map(),
  serverAvailable: false,
  serverVersion: null,
  packName: null,
  packBlobUrls: new Map(), // "block/smooth_stone" or "item/diamond" -> blob URL
  imageCache: new Map(),   // url -> HTMLImageElement | 'loading' | 'failed'
  listeners: new Set(),
  sourceListeners: new Set(),
  _notifyTimer: null,
};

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

// Map internal RSEngineMC texture keys to exact Mojang 1.21.4 jar textures + canvas transforms
const OFFICIAL_TEX_SPEC = {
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
  crafter_top: { path: 'block/crafter_top' },
  crafter_top_triggered: { path: 'block/crafter_top_triggered' },
  furnace: { path: 'block/furnace_front' },
  furnace_on: { path: 'block/furnace_front_on' },
  furnace_side: { path: 'block/furnace_side' },
  furnace_top: { path: 'block/furnace_top' },
  hopper: { path: 'block/hopper_outside' },
  hopper_top: { path: 'block/hopper_top' },
  hopper_inside: { path: 'block/hopper_inside' },
  slime: { path: 'block/slime_block', transparent: true },
  honey: { path: 'block/honey_block_side', transparent: true },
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
  copper_chest: { path: 'block/copper_block' },
  shelf: { path: 'block/oak_planks' },
  magma_block: { path: 'block/magma' },
  calibrated_sculk_sensor_amethyst: { path: 'block/calibrated_sculk_sensor_amethyst', transparent: true },
  sculk_sensor_tendril_active: { path: 'block/sculk_sensor_tendril_active', transparent: true },
  sculk_sensor_tendril_inactive: { path: 'block/sculk_sensor_tendril_inactive', transparent: true },
  stonecutter_saw: { path: 'block/stonecutter_saw', transparent: true },
  sculk_shrieker_inner_top: { path: 'block/sculk_shrieker_inner_top', transparent: true },
};

const FOLIAGE_TINT_TEX = new Set([
  'oak_leaves', 'jungle_leaves', 'acacia_leaves', 'dark_oak_leaves', 'mangrove_leaves', 'vine', 'lily_pad',
]);
const GRASS_TINT_TEX = new Set([
  'grass_block_top', 'short_grass', 'tall_grass_top', 'tall_grass_bottom', 'fern', 'large_fern_top', 'large_fern_bottom', 'sugar_cane',
]);

// Exact Minecraft 1.21.4 Chiseled Bookshelf 6-slot pixel rectangles on the 16x16 front face
const CHISELED_BOOKSHELF_SLOTS = [
  [0, 0, 6, 8],   // slot 0: top_left
  [6, 0, 5, 8],   // slot 1: top_mid
  [11, 0, 5, 8],  // slot 2: top_right
  [0, 8, 6, 8],   // slot 3: bottom_left
  [6, 8, 5, 8],   // slot 4: bottom_mid
  [11, 8, 5, 8],  // slot 5: bottom_right
];

function resolveOfficialSpec(kind) {
  if (!kind || kind === 'torch_wood' || kind === 'torch_head_on' || kind === 'torch_head_off') {
    return null; // Keep crisp dedicated textures for miniature torch pegs & heads
  }
  if (kind.startsWith('chiseled_bookshelf_slots_')) {
    const bits = kind.slice('chiseled_bookshelf_slots_'.length);
    return {
      path: 'block/chiseled_bookshelf_empty',
      overlay: 'block/chiseled_bookshelf_occupied',
      chiseledSlots: bits,
    };
  }
  if (kind.startsWith('shulker_') && (kind.endsWith('_top') || kind.endsWith('_side') || kind.endsWith('_bottom'))) {
    const m = /^shulker_([a-z_]+)_(top|side|bottom)$/.exec(kind);
    if (m) {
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
  if (kind.startsWith('item_')) {
    const raw = kind.slice(5).replace(/^minecraft:/, '');
    const mapped = raw.includes('filter') ? 'stick' : raw;
    return { path: `item/${mapped}`, transparent: true };
  }
  if (OFFICIAL_TEX_SPEC[kind]) return OFFICIAL_TEX_SPEC[kind];
  if (/^[a-z0-9_]+$/.test(kind)) {
    const spec = { path: `block/${kind}` };
    if (GRASS_TINT_TEX.has(kind)) spec.tint = [0x79, 0xc0, 0x5a];
    else if (FOLIAGE_TINT_TEX.has(kind)) spec.tint = [0x59, 0xae, 0x30];
    else if (kind === 'spruce_leaves') spec.tint = [0x61, 0x99, 0x61];
    else if (kind === 'birch_leaves') spec.tint = [0x80, 0xa7, 0x55];
    if (
      kind.includes('glass') || kind.includes('leaves') || kind.includes('bars') || kind.includes('lantern') ||
      kind.includes('chain') || kind.includes('torch') || kind.includes('rail') || kind.includes('door') ||
      kind.includes('trapdoor') || kind.includes('grate') || kind.includes('cobweb') || kind.includes('spawner') ||
      kind.includes('scaffolding') || kind.includes('coral_fan') || kind.includes('dripleaf') ||
      kind.includes('tendril') || kind.includes('amethyst') || kind.includes('vine') || kind.includes('lichen') ||
      kind.includes('frogspawn') || kind.includes('resin_clump') || kind.includes('brewing_stand') ||
      kind.includes('campfire_fire') || kind.includes('ladder') || kind === 'ice' || kind === 'nether_portal' ||
      kind === 'wither_rose' || kind.includes('pointed_dripstone') || kind.includes('sweet_berry_bush')
    ) {
      spec.transparent = true;
    }
    return spec;
  }
  return null;
}

function getOfficialUrl(relPath) {
  if (mcAssetState.packBlobUrls.has(relPath)) return mcAssetState.packBlobUrls.get(relPath);
  if (mcAssetState.serverAvailable) return `/api/mc/assets/tex/${relPath}.png`;
  return null;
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

function getOverlayScratchCtx() {
  if (!_overlayScratchCanvas) {
    _overlayScratchCanvas = document.createElement('canvas');
    _overlayScratchCanvas.width = 16;
    _overlayScratchCanvas.height = 16;
    _overlayScratchCtx = _overlayScratchCanvas.getContext('2d', { willReadFrequently: true });
  }
  _overlayScratchCtx.clearRect(0, 0, 16, 16);
  _overlayScratchCtx.imageSmoothingEnabled = false;
  return _overlayScratchCtx;
}

function drawOfficialImageToCanvas(ctx, img, spec, overlayImg = null) {
  const sw = img.naturalWidth || img.width || 16;
  const sh = img.naturalHeight || img.height || 16;

  ctx.save();
  ctx.clearRect(0, 0, 16, 16);
  ctx.imageSmoothingEnabled = false;
  if (spec.rot) {
    ctx.translate(8, 8);
    ctx.rotate((spec.rot * Math.PI) / 180);
    ctx.translate(-8, -8);
  }
  if (spec.layers && Array.isArray(spec.layers)) {
    const scaleX = sw / 64;
    const scaleY = sh / 64;
    for (const lyr of spec.layers) {
      const [cx, cy, cw, ch] = lyr.crop;
      const [dx, dy, dw, dh] = lyr.dst || [0, 0, 16, 16];
      ctx.drawImage(img, cx * scaleX, cy * scaleY, cw * scaleX, ch * scaleY, dx, dy, dw, dh);
    }
  } else if (spec.crop) {
    const [cx, cy, cw, ch] = spec.crop;
    // Scale proportionally for HD resource packs (64x64 entity sheets or 16x16 block sheets)
    const isEntity = spec.path && spec.path.startsWith('entity/');
    const base = isEntity ? 64 : 16;
    const sx = (cx * sw) / base;
    const sy = (cy * (isEntity ? sh : Math.min(sh, sw))) / base;
    const sww = (cw * sw) / base;
    const shh = (ch * (isEntity ? sh : Math.min(sh, sw))) / base;
    ctx.drawImage(img, sx, sy, sww, shh, 0, 0, 16, 16);
  } else {
    // Crop frame 0 of vertical animated texture strips (e.g. water_still, lava_still, magma, sea_lantern)
    const frameH = sh > sw ? sw : sh;
    ctx.drawImage(img, 0, 0, sw, frameH, 0, 0, 16, 16);
  }
  ctx.restore();

  if (spec.clipRightHalf) {
    ctx.clearRect(0, 0, 8, 16);
  }

  if (spec.tint || spec.alpha !== undefined) {
    const id = ctx.getImageData(0, 0, 16, 16);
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
    // Per-slot 6-bit composite for Chiseled Bookshelf (empty base + occupied books per slot)
    const ow = overlayImg.naturalWidth || overlayImg.width || 16;
    const oh = Math.min(overlayImg.naturalHeight || overlayImg.height || 16, ow);
    ctx.imageSmoothingEnabled = false;
    for (let i = 0; i < 6; i++) {
      if (spec.chiseledSlots[i] === '1') {
        const [rx, ry, rw, rh] = CHISELED_BOOKSHELF_SLOTS[i];
        ctx.drawImage(
          overlayImg,
          (rx * ow) / 16,
          (ry * oh) / 16,
          (rw * ow) / 16,
          (rh * oh) / 16,
          rx,
          ry,
          rw,
          rh
        );
      }
    }
  } else if (overlayImg) {
    const tctx = getOverlayScratchCtx();
    const ow = overlayImg.naturalWidth || overlayImg.width || 16;
    const oh = overlayImg.naturalHeight || overlayImg.height || 16;
    tctx.drawImage(overlayImg, 0, 0, ow, oh > ow ? ow : oh, 0, 0, 16, 16);
    if (spec.overlayTint) {
      const id = tctx.getImageData(0, 0, 16, 16);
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
}

function fetchImageCached(url, onReady) {
  if (typeof Image === 'undefined') return null;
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
  img.crossOrigin = 'anonymous';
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

function applyOfficialTextureIfAvailable(kind, ctx, tex = null, onAsyncApplied = null) {
  const spec = resolveOfficialSpec(kind);
  if (!spec) return false;
  const url = getOfficialUrl(spec.path);
  if (!url) return false;
  const overlayUrl = spec.overlay ? getOfficialUrl(spec.overlay) : null;

  const paintBoth = (mainImg, ovImg, isAsync) => {
    drawOfficialImageToCanvas(ctx, mainImg, spec, ovImg || null);
    if (tex) tex.needsUpdate = true;
    if (isAsync && onAsyncApplied) onAsyncApplied(kind);
  };

  const mainImg = fetchImageCached(url, (loadedMain) => {
    if (overlayUrl) {
      const ov = fetchImageCached(overlayUrl, (loadedOv) => paintBoth(loadedMain, loadedOv, true));
      paintBoth(loadedMain, ov, true);
    } else {
      paintBoth(loadedMain, null, true);
    }
  });
  if (mainImg) {
    const ovImg = overlayUrl ? fetchImageCached(overlayUrl, (loadedOv) => paintBoth(mainImg, loadedOv, true)) : null;
    paintBoth(mainImg, ovImg, false);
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

/**
 * Initialize Minecraft 1.21.4 block catalog (1,087 blocks) + auto-detect official jar texture server.
 */
export async function initMinecraftAssets(onUpdate = null) {
  if (onUpdate) mcAssetState.listeners.add(onUpdate);
  if (typeof fetch === 'undefined') return getAssetStatus();

  const host = (typeof window !== 'undefined' && window.location?.hostname) || '';
  const isLocal = host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]';

  // Kick off static catalog fetch in parallel with local asset-server discovery so boot never serializes them
  const catalogPromise = fetch('./mc_catalog.json')
    .then((r) => (r.ok ? r.json() : null))
    .catch(() => null);

  const infoPromise = isLocal
    ? fetch('/api/mc/assets/info', { cache: 'no-store' })
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null)
    : Promise.resolve(null);

  const [cat, info] = await Promise.all([catalogPromise, infoPromise]);
  if (info && info.available) {
    mcAssetState.serverAvailable = true;
    mcAssetState.serverVersion = info.version || '1.21.4';
    mcAssetState.packName = info.jar_name || 'Minecraft 1.21.4';
  }

  if (cat) {
    indexCatalog(cat);
  } else if (mcAssetState.serverAvailable) {
    try {
      const res = await fetch('/api/mc/assets/catalog');
      if (res.ok) indexCatalog(await res.json());
    } catch {}
  }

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
    official: mcAssetState.serverAvailable || mcAssetState.packBlobUrls.size > 0,
    source: mcAssetState.packBlobUrls.size > 0
      ? (mcAssetState.packName || 'Resource Pack')
      : (mcAssetState.serverAvailable ? `Minecraft ${mcAssetState.serverVersion || '1.21.4'}` : 'Procedural'),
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

    const m = /^assets\/minecraft\/textures\/(block|item|entity\/(?:chest|shulker|bed|bell))\/([a-z0-9_]+)\.png$/i.exec(name);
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
      const appliedSync = applyOfficialTextureIfAvailable(kind, ctx, entry.tex, handleAsyncTexReady);
      if (!appliedSync) {
        drawTextureToCanvas(kind, ctx);
        entry.tex.needsUpdate = true;
      }
    }
    if (onTextureUpdated) {
      try { onTextureUpdated(null); } catch {}
    }
  }

  // Only refresh all cached textures on global source changes (server detection / pack swap),
  // NEVER on individual official PNG arrivals (each PNG updates only its own CanvasTexture directly!)
  mcAssetState.sourceListeners.add(refreshAll);

  function getTexture(kind) {
    if (cache.has(kind)) return cache.get(kind);
    const canvas = document.createElement('canvas');
    canvas.width = 16;
    canvas.height = 16;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    ctx.imageSmoothingEnabled = false;
    const tex = new THREE.CanvasTexture(canvas);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.NearestFilter;
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.generateMipmaps = false;

    const spec = resolveOfficialSpec(kind);
    const appliedSync = applyOfficialTextureIfAvailable(kind, ctx, tex, handleAsyncTexReady);
    let transparent = !!spec?.transparent;
    if (!appliedSync) {
      const procTrans = drawTextureToCanvas(kind, ctx);
      transparent = procTrans || transparent;
    }
    tex.needsUpdate = true;
    const entry = { tex, transparent, canvas, ctx };
    cache.set(kind, entry);
    return entry;
  }

  return { getTexture, refreshAll };
}

// --- Crisp 48x48 Minecraft-style Hotbar, Creative Browser & Inventory Icon Renderers ---
const iconCache = new Map();
const itemIconCache = new Map();
const miniTexCache = new Map();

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

function makeMiniTex(kind) {
  if (miniTexCache.has(kind)) return miniTexCache.get(kind);
  const c = document.createElement('canvas');
  c.width = 16;
  c.height = 16;
  const ctx = c.getContext('2d', { willReadFrequently: true });
  ctx.imageSmoothingEnabled = false;
  const appliedSync = applyOfficialTextureIfAvailable(kind, ctx, null, () => {
    iconCache.clear();
    itemIconCache.clear();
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

  if (key.includes('shulker') || key.includes('cobble') || key.includes('stone')) {
    const { canvas: tmp, ctx: tctx } = getItemIsoScratch();
    const texKey = key.includes('shulker') ? 'shulker_box' : (key.includes('cobble') ? 'cobblestone' : 'smooth_stone');
    const topKey = key.includes('shulker') ? 'shulker_top' : texKey;
    drawIsoCube(tctx, makeMiniTex(topKey), makeMiniTex(texKey), makeMiniTex(texKey));
    ctx.drawImage(tmp, 0, 0, 32, 32);
  } else {
    const sprite = makeMiniTex(`item_${key}`);
    ctx.drawImage(sprite, 0, 0, 32, 32);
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

  const catEntry = mcAssetState.catalogById.get(kind);

  if (kind === 'dust' || kind === 'redstone_wire') {
    ctx.drawImage(makeMiniTex('item_redstone'), 0, 0, 48, 48);
  } else if (kind === 'torch' || kind === 'redstone_torch') {
    const t = makeMiniTex('redstone_torch');
    if (mcAssetState.serverAvailable || mcAssetState.packBlobUrls.has('block/redstone_torch')) {
      ctx.drawImage(t, 0, 0, 48, 48);
    } else {
      const p = (x, y, w, h, col) => { ctx.fillStyle = col; ctx.fillRect(x * 3, y * 3, w * 3, h * 3); };
      p(7, 6, 2, 8, '#7a5229'); p(8, 6, 1, 8, '#5c3c1c');
      p(6, 3, 4, 4, '#c81610'); p(7, 4, 2, 2, '#ff7a6b');
    }
  } else if (kind === 'lever') {
    const p = (x, y, w, h, col) => { ctx.fillStyle = col; ctx.fillRect(x * 3, y * 3, w * 3, h * 3); };
    p(5, 11, 6, 3, '#78787c'); p(6, 11, 4, 1, '#9c9ca0');
    p(7, 4, 2, 8, '#8a5f32'); p(7, 4, 2, 2, '#b07b42');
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
  } else if (kind === 'piston') {
    drawIsoCube(ctx, makeMiniTex('piston_face'), makeMiniTex('piston_side'), makeMiniTex('piston_side'));
  } else if (kind === 'sticky_piston') {
    drawIsoCube(ctx, makeMiniTex('sticky_piston_face'), makeMiniTex('piston_side'), makeMiniTex('piston_side'));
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
    // Crisp miniature oak lectern silhouette with slanted desk & book
    const p = (x, y, w, h, col) => { ctx.fillStyle = col; ctx.fillRect(x * 3, y * 3, w * 3, h * 3); };
    p(2, 12, 12, 2, '#9a7442'); p(2, 14, 12, 1, '#684b26');
    p(5, 6, 6, 6, '#876335'); p(5, 6, 2, 6, '#6e4f28');
    p(2, 3, 12, 3, '#b89056'); p(3, 2, 10, 2, '#cca468');
    p(4, 2, 8, 2, '#96281c'); p(5, 2, 6, 1, '#f0e6d2');
  } else if (kind === 'hopper') {
    const p = (x, y, w, h, col) => { ctx.fillStyle = col; ctx.fillRect(x * 3, y * 3, w * 3, h * 3); };
    p(2, 3, 12, 4, '#5a5c64'); p(3, 3, 10, 2, '#34363c');
    p(4, 7, 8, 3, '#4c4e56'); p(6, 10, 4, 3, '#404248'); p(2, 3, 12, 1, '#787b84');
  } else if (kind === 'top_slab' || catEntry?.shape === 'slab') {
    const [top, side] = resolveCatalogFaceKeys(kind === 'top_slab' ? 'smooth_stone' : kind);
    drawIsoSlab(ctx, makeMiniTex(top), makeMiniTex(side));
  } else if (catEntry && ['cross', 'torch', 'lantern', 'chain', 'rod', 'rail', 'pane', 'door', 'candle', 'pot'].includes(catEntry.shape)) {
    const [texKey] = resolveCatalogFaceKeys(kind);
    ctx.drawImage(makeMiniTex(texKey), 4, 4, 40, 40);
  } else if (catEntry) {
    const [topK, leftK, rightK] = resolveCatalogFaceKeys(kind);
    drawIsoCube(ctx, makeMiniTex(topK), makeMiniTex(leftK), makeMiniTex(rightK));
  } else {
    const tex = makeMiniTex(kind);
    drawIsoCube(ctx, tex, tex, tex);
  }

  const url = canvas.toDataURL('image/png');
  iconCache.set(kind, url);
  return url;
}
