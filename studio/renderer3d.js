/**
 * Minecraft-accurate WebGL2 3D Redstone Viewport for RSEngineMC Studio.
 *
 * Graphics & Minecraft Interaction features:
 *  - Per-vertex baked Voxel Ambient Occlusion (exact Minecraft 4-corner smooth AO + diagonal flip)
 *  - Exact Minecraft directional face shading (+Y 1.0, +/-Z 0.88, +/-X 0.78, -Y 0.56)
 *  - Real PCFSoftShadowMap directional shadows & 3 lighting environments (dark / daylight / studio)
 *  - Infinite anti-aliased GLSL shader coordinate grid fading cleanly to horizon
 *  - Pixel-art alpha-cutout Redstone Dust with automatic flat & vertical wall-climbing connections
 *  - Authentic multi-part Repeater, Comparator, Torch, Lever, Extended/Retracted Piston, Observer, Hopper & Lectern models
 *  - Authentic pixel-art spinning 3D dropped item entities (diamonds, swords, sticks, pearls, blocks)
 *  - Minecraft Creative hover wireframe, Build placement ghost + facing arrow, floor-grid placement, and Middle-Click Pick Block
 *  - Crisp non-pulsing 3D Causal Backtrace arcs, X-Ray cutaway sliders, and Camera Spline .webm capture
 */

import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { createBlockTextures, createChunkTextureAtlas, createEntityTextureAtlas, createCompositeTexture, REDSTONE_POWER_RGB, getCatalogEntry } from './textures.js';

// Zero-allocation packed 53-bit integer key for 3D voxel coordinates in [-2048, 2047]
function posKey(x, y, z) {
  return (y + 2048) * 16777216 + (z + 2048) * 4096 + (x + 2048);
}

function chunkKeyOf(x, y, z) {
  return `${x >> 4},${Math.floor(y / 32)},${z >> 4}`;
}

const SOLID_WOOL_COLORS = [
  'smooth_stone', 'white_wool', 'orange_wool', 'magenta_wool', 'light_blue_wool',
  'yellow_wool', 'lime_wool', 'pink_wool', 'gray_wool', 'light_gray_wool',
  'cyan_wool', 'purple_wool', 'blue_wool', 'brown_wool', 'green_wool', 'red_wool', 'black_wool',
];

const STATIC_BATCH_EXCLUDE = new Set([
  'moving_piston', 'dust', 'torch', 'repeater', 'comparator', 'lever', 'button',
  'piston', 'sticky_piston', 'piston_head', 'observer',
  'lamp', 'copper_bulb', 'exposed_copper_bulb', 'weathered_copper_bulb', 'oxidized_copper_bulb',
  'waxed_copper_bulb', 'waxed_exposed_copper_bulb', 'waxed_weathered_copper_bulb', 'waxed_oxidized_copper_bulb',
  'container', 'rail', 'daylight_detector',
  'beacon', 'conduit',
]);

// Vanilla Minecraft 1.21.4 Potion & Status Effect RGB colors (W19-V3, W19-V8, W19-V9, W19-V10)
const POTION_COLOR_HEX = {
  water: 0x385dc6,
  mundane: 0x385dc6,
  thick: 0x385dc6,
  awkward: 0x385dc6,
  night_vision: 0x1f1fa1,
  invisibility: 0x7f8392,
  leaping: 0x22ff4c,
  jump_boost: 0x22ff4c,
  fire_resistance: 0xe49a3a,
  swiftness: 0x7cafc6,
  speed: 0x7cafc6,
  slowness: 0x5a6c81,
  turtle_master: 0x7856b8,
  water_breathing: 0x2e5299,
  healing: 0xf82423,
  instant_health: 0xf82423,
  harming: 0x430a09,
  instant_damage: 0x430a09,
  poison: 0x4e9331,
  regeneration: 0xcd5cab,
  strength: 0x932423,
  weakness: 0x484d48,
  luck: 0x339900,
  slow_falling: 0xffefd1,
  wind_charged: 0xbdc9ff,
  weaving: 0x78695a,
  oozing: 0x99ffa3,
  infested: 0x8c9b8c,
  levitation: 0xceffff,
  dolphins_grace: 0x88a3be,
  wither: 0x352a27,
  absorption: 0x2552a5,
  resistance: 0x99453a,
  dragon_breath: 0xd946ef,
  xp: 0xa3e635,
};

const MOB_EFFECT_FIELDS = [
  ['levitation_ticks', 0xceffff],
  ['dolphins_grace_ticks', 0x88a3be],
  ['fire_resistance_ticks', 0xe49a3a],
  ['water_breathing_ticks', 0x2e5299],
  ['swiftness_ticks', 0x7cafc6],
  ['poison_ticks', 0x4e9331],
  ['slowness_ticks', 0x5a6c81],
  ['weakness_ticks', 0x484d48],
  ['wither_ticks', 0x352a27],
  ['regeneration_ticks', 0xcd5cab],
  ['absorption_ticks', 0x2552a5],
  ['strength_ticks', 0x932423],
  ['resistance_ticks', 0x99453a],
  ['infested_ticks', 0x8c9b8c],
  ['oozing_ticks', 0x99ffa3],
  ['weaving_ticks', 0x78695a],
  ['wind_charged_ticks', 0xbdc9ff],
];

function resolvePotionColorHex(raw, fallback = 0x385dc6) {
  if (typeof raw === 'number' && Number.isFinite(raw)) return raw >>> 0;
  const clean = String(raw || '').toLowerCase().replace(/^minecraft:/, '').replace(/^(long_|strong_)/, '');
  if (!clean) return fallback;
  if (POTION_COLOR_HEX[clean] !== undefined) return POTION_COLOR_HEX[clean];
  for (const [k, hex] of Object.entries(POTION_COLOR_HEX)) {
    if (clean.includes(k)) return hex;
  }
  return fallback;
}

// Vanilla Minecraft 16 Stained Glass dye RGB colors (0..1) for authentic Beacon Beam color blending
const STAINED_GLASS_RGB = {
  white: [0.976, 1.0, 0.996],
  orange: [0.976, 0.502, 0.114],
  magenta: [0.780, 0.306, 0.741],
  light_blue: [0.227, 0.702, 0.855],
  yellow: [0.996, 0.847, 0.239],
  lime: [0.502, 0.780, 0.122],
  pink: [0.953, 0.545, 0.667],
  gray: [0.278, 0.310, 0.322],
  light_gray: [0.616, 0.616, 0.592],
  cyan: [0.086, 0.612, 0.612],
  purple: [0.537, 0.196, 0.722],
  blue: [0.235, 0.267, 0.667],
  brown: [0.514, 0.329, 0.196],
  green: [0.369, 0.486, 0.086],
  red: [0.690, 0.180, 0.149],
  black: [0.114, 0.114, 0.129],
};

// Vanilla Minecraft 1.21.4 19 Music Disc label colors (W18-V8)
const MUSIC_DISC_COLORS = {
  '13': 0xfacc15,
  cat: 0x4ade80,
  blocks: 0xfb923c,
  chirp: 0xef4444,
  far: 0xa3e635,
  mall: 0xa855f7,
  mellohi: 0xe879f9,
  stal: 0x334155,
  strad: 0xf8fafc,
  ward: 0x10b981,
  '11': 0x1f2937,
  wait: 0x38bdf8,
  otherside: 0x2dd4bf,
  '5': 0x0d9488,
  pigstep: 0xf59e0b,
  relic: 0xd97706,
  creator: 0x34d399,
  creator_music_box: 0xd97757,
  precipice: 0x60a5fa,
};
const MUSIC_DISC_BY_SIGNAL = [
  0x38bdf8,
  0xfacc15, 0x4ade80, 0xfb923c, 0xef4444, 0xa3e635,
  0xa855f7, 0xe879f9, 0x334155, 0xf8fafc, 0x10b981,
  0x1f2937, 0x38bdf8, 0xf59e0b, 0x2dd4bf, 0x60a5fa,
];
function resolveJukeboxDiscHex(b, props = {}) {
  const raw = b?.record ?? props?.record ?? b?.block_entity?.RecordItem?.id ?? b?.block_entity?.record ?? '';
  if (raw) {
    const clean = String(raw).toLowerCase().replace(/^minecraft:/, '').replace(/^music_disc_/, '');
    if (MUSIC_DISC_COLORS[clean] !== undefined) return MUSIC_DISC_COLORS[clean];
  }
  const sig = Math.max(0, Math.min(15, Number(b?.signal ?? props?.signal ?? 0) | 0));
  return MUSIC_DISC_BY_SIGNAL[sig] ?? 0x38bdf8;
}

// Minecraft 1.21.4 Crafter 12-way orientation -> Euler('XYZ') [rotX, rotY, rotZ] (local front = -Z, top = +Y)
const CRAFTER_ORIENTATION_ROT = {
  north_up:   [0, 0, 0],
  east_up:    [0, -Math.PI / 2, 0],
  south_up:   [0, Math.PI, 0],
  west_up:    [0, Math.PI / 2, 0],
  up_south:   [Math.PI / 2, 0, 0],
  up_north:   [Math.PI / 2, 0, Math.PI],
  up_east:    [Math.PI / 2, 0, -Math.PI / 2],
  up_west:    [Math.PI / 2, 0, Math.PI / 2],
  down_north: [-Math.PI / 2, 0, 0],
  down_south: [-Math.PI / 2, 0, Math.PI],
  down_east:  [-Math.PI / 2, 0, -Math.PI / 2],
  down_west:  [-Math.PI / 2, 0, Math.PI / 2],
};

// All 23 official Minecraft 1.21.4 Decorated Pot pottery sherds (W18-V1)
const OFFICIAL_POTTERY_SHERDS = new Set([
  'angler', 'archer', 'arms_up', 'blade', 'brewer', 'burn', 'danger', 'explorer',
  'flow', 'friend', 'guster', 'heart', 'heartbreak', 'howl', 'miner', 'mourner',
  'plenty', 'prize', 'scrape', 'sheaf', 'shelter', 'skull', 'snort',
]);
function resolvePotterySherdTex(raw) {
  if (!raw) return 'decorated_pot_side';
  const clean = String(raw).toLowerCase()
    .replace(/^minecraft:/, '')
    .replace(/_pottery_sherd$/, '')
    .replace(/_pottery_pattern$/, '')
    .replace(/_sherd$/, '');
  return OFFICIAL_POTTERY_SHERDS.has(clean) ? `pottery_${clean}` : 'decorated_pot_side';
}

const OFFICIAL_SHULKER_COLORS = new Set([
  'white', 'orange', 'magenta', 'light_blue', 'yellow', 'lime', 'pink', 'gray',
  'light_gray', 'cyan', 'purple', 'blue', 'brown', 'green', 'red', 'black',
]);

// Vanilla Minecraft 25-step Note Block pitch rainbow (note 0..24, F#3..F#5)
function notePitchHex(note) {
  const f = Math.max(0, Math.min(24, Number(note) || 0)) / 24;
  const r = Math.max(0, Math.min(1, Math.sin(f * Math.PI * 2) * 0.65 + 0.6));
  const g = Math.max(0, Math.min(1, Math.sin((f + 1 / 3) * Math.PI * 2) * 0.65 + 0.6));
  const b = Math.max(0, Math.min(1, Math.sin((f + 2 / 3) * Math.PI * 2) * 0.65 + 0.6));
  return (Math.round(r * 255) << 16) | (Math.round(g * 255) << 8) | Math.round(b * 255);
}

const SHEEP_WOOL_HEX = {
  white: 0xffffff, orange: 0xf9801d, magenta: 0xc74ebd, light_blue: 0x3ab3da,
  yellow: 0xfed83d, lime: 0x80c71f, pink: 0xf38baa, gray: 0x474f52,
  light_gray: 0x9d9d97, cyan: 0x169c9c, purple: 0x8932b8, blue: 0x3c44aa,
  brown: 0x835432, green: 0x5e7c16, red: 0xb02e26, black: 0x26262c,
};
const SHEEP_WOOL_BY_IDX = [
  0xffffff, 0xf9801d, 0xc74ebd, 0x3ab3da, 0xfed83d, 0x80c71f, 0xf38baa, 0x474f52,
  0x9d9d97, 0x169c9c, 0x8932b8, 0x3c44aa, 0x835432, 0x5e7c16, 0xb02e26, 0x26262c,
];

function getMcId(b) {
  return (b?.props?._mc_id || b?._mc_id || '');
}

function normSelfCullType(t) {
  if (t === 'slime') return 'slime_block';
  if (t === 'honey') return 'honey_block';
  return t;
}

function isCopperBulbType(t) {
  if (!t) return false;
  return t === 'copper_bulb' || t.endsWith('_copper_bulb');
}

function resolveCopperBulbTex(b) {
  const raw = (getMcId(b) || b?.type || 'copper_bulb').replace(/^waxed_/, '');
  const base = raw.endsWith('copper_bulb') ? raw : 'copper_bulb';
  const lit = !!b?.lit || b?.props?.lit === 'true';
  const pow = !!b?.powered || b?.props?.powered === 'true';
  if (lit && pow) return `${base}_lit_powered`;
  if (lit) return `${base}_lit`;
  if (pow) return `${base}_powered`;
  return base;
}

function rotateLocalBoxY(from, to, rotY = 0) {
  const x0 = from[0] / 16 - 0.5, x1 = to[0] / 16 - 0.5;
  const y0 = from[1] / 16, y1 = to[1] / 16;
  const z0 = from[2] / 16 - 0.5, z1 = to[2] / 16 - 0.5;
  if (!rotY) return [x0 + 0.5, y0, z0 + 0.5, x1 + 0.5, y1, z1 + 0.5];
  const c = Math.cos(rotY);
  const s = Math.sin(rotY);
  const xs = [x0, x1];
  const zs = [z0, z1];
  let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (let i = 0; i < 2; i++) {
    for (let j = 0; j < 2; j++) {
      const rx = xs[i] * c + zs[j] * s + 0.5;
      const rz = -xs[i] * s + zs[j] * c + 0.5;
      if (rx < minX) minX = rx;
      if (rx > maxX) maxX = rx;
      if (rz < minZ) minZ = rz;
      if (rz > maxZ) maxZ = rz;
    }
  }
  return [minX, y0, minZ, maxX, y1, maxZ];
}

/** Analytical O(1) ray-vs-local-AABB intersection in voxel-local [0..1]^3 space. */
function intersectRayLocalAABBs(lox, loy, loz, dx, dy, dz, boxes) {
  let bestT = Infinity;
  let bestNormal = null;
  for (let i = 0; i < boxes.length; i++) {
    const b = boxes[i];
    let tmin = -Infinity;
    let tmax = Infinity;
    let hitAxis = -1;
    let hitSign = 0;

    if (Math.abs(dx) < 1e-12) {
      if (lox < b[0] || lox > b[3]) continue;
    } else {
      const inv = 1 / dx;
      let t1 = (b[0] - lox) * inv;
      let t2 = (b[3] - lox) * inv;
      let s = -1;
      if (t1 > t2) { const tmp = t1; t1 = t2; t2 = tmp; s = 1; }
      if (t1 > tmin) { tmin = t1; hitAxis = 0; hitSign = s; }
      if (t2 < tmax) tmax = t2;
      if (tmin > tmax) continue;
    }

    if (Math.abs(dy) < 1e-12) {
      if (loy < b[1] || loy > b[4]) continue;
    } else {
      const inv = 1 / dy;
      let t1 = (b[1] - loy) * inv;
      let t2 = (b[4] - loy) * inv;
      let s = -1;
      if (t1 > t2) { const tmp = t1; t1 = t2; t2 = tmp; s = 1; }
      if (t1 > tmin) { tmin = t1; hitAxis = 1; hitSign = s; }
      if (t2 < tmax) tmax = t2;
      if (tmin > tmax) continue;
    }

    if (Math.abs(dz) < 1e-12) {
      if (loz < b[2] || loz > b[5]) continue;
    } else {
      const inv = 1 / dz;
      let t1 = (b[2] - loz) * inv;
      let t2 = (b[5] - loz) * inv;
      let s = -1;
      if (t1 > t2) { const tmp = t1; t1 = t2; t2 = tmp; s = 1; }
      if (t1 > tmin) { tmin = t1; hitAxis = 2; hitSign = s; }
      if (t2 < tmax) tmax = t2;
      if (tmin > tmax) continue;
    }

    if (tmax < 0) continue;
    const tHit = tmin >= 0 ? tmin : 0;
    if (tHit < bestT) {
      bestT = tHit;
      if (hitAxis === 0) bestNormal = [hitSign, 0, 0];
      else if (hitAxis === 1) bestNormal = [0, hitSign, 0];
      else if (hitAxis === 2) bestNormal = [0, 0, hitSign];
      else bestNormal = [0, 1, 0];
    }
  }
  return bestNormal ? { t: bestT, normal: bestNormal } : null;
}

const NON_SHADOW_TYPES = new Set([
  'dust', 'rail', 'powered_rail', 'detector_rail', 'activator_rail', 'tripwire',
  'oak_pressure_plate', 'stone_pressure_plate',
  'light_weighted_pressure_plate', 'heavy_weighted_pressure_plate',
]);

const NON_SHADOW_GLOW_TYPES = new Set([
  'dust', 'lamp', 'copper_bulb', 'observer', 'comparator', 'note_block',
  'rail', 'powered_rail', 'detector_rail', 'activator_rail', 'tripwire',
  'oak_pressure_plate', 'stone_pressure_plate',
  'light_weighted_pressure_plate', 'heavy_weighted_pressure_plate',
]);

const DIR_VEC = {
  east: [1, 0, 0],
  west: [-1, 0, 0],
  south: [0, 0, 1],
  north: [0, 0, -1],
  up: [0, 1, 0],
  down: [0, -1, 0],
};

// Yaw around Y so local +X points toward `dir`
const DIR_YAW = {
  east: 0,
  north: Math.PI / 2,
  west: Math.PI,
  south: -Math.PI / 2,
};

const REDSTONE_TYPES = new Set([
  'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'observer',
  'piston', 'sticky_piston', 'piston_head', 'lamp', 'copper_bulb', 'redstone_block',
  'target', 'rail', 'trapdoor', 'note_block', 'sculk_sensor', 'calibrated_sculk_sensor',
  'daylight_detector', 'oak_pressure_plate', 'stone_pressure_plate',
  'light_weighted_pressure_plate', 'heavy_weighted_pressure_plate', 'tripwire',
]);

const CONTAINER_KINDS = new Set([
  'barrel', 'chest', 'trapped_chest', 'ender_chest', 'copper_chest', 'shelf', 'furnace', 'blast_furnace',
  'smoker', 'lectern', 'composter', 'cauldron', 'water_cauldron', 'lava_cauldron',
  'powder_snow_cauldron', 'potion_cauldron', 'crafter', 'shulker_box',
]);

const CONTAINER_TYPES = new Set(['container', 'hopper', 'dropper', 'dispenser', ...CONTAINER_KINDS]);

const FULL_OCCLUDER_EXCLUDE = new Set([
  'air', 'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'hopper',
  'glass', 'slime', 'honey', 'water', 'lava', 'bubble_column', 'top_slab', 'piston_head', 'rail', 'trapdoor',
  'oak_pressure_plate', 'stone_pressure_plate', 'light_weighted_pressure_plate',
  'heavy_weighted_pressure_plate', 'tripwire', 'lectern', 'chest', 'trapped_chest',
  'ender_chest', 'copper_chest', 'shelf', 'composter', 'cauldron', 'water_cauldron', 'lava_cauldron',
  'powder_snow_cauldron', 'potion_cauldron', 'sculk_sensor', 'calibrated_sculk_sensor', 'daylight_detector',
  'iron_door', 'oak_door', 'oak_fence_gate', 'anvil', 'chipped_anvil', 'damaged_anvil',
  'enchanting_table', 'stonecutter', 'end_portal_frame', 'sculk_shrieker', 'farmland',
  'dirt_path', 'cactus', 'brewing_stand', 'grindstone', 'bell', 'campfire', 'soul_campfire',
  'decorated_pot', 'scaffolding', 'ladder', 'vine', 'tripwire_hook', 'pointed_dripstone',
  'lightning_rod', 'end_rod', 'flower_pot', 'cake', 'amethyst_cluster', 'moving_piston',
  'beacon', 'nether_portal', 'end_portal', 'azalea', 'flowering_azalea', 'big_dripleaf',
  'item_frame', 'glow_item_frame', 'chorus_plant', 'chorus_flower', 'fire', 'soul_fire',
  'turtle_egg', 'sniffer_egg', 'sea_pickle', 'cocoa', 'dragon_egg', 'heavy_core', 'conduit',
  'pink_petals', 'spore_blossom', 'cave_vines', 'cave_vines_plant',
  'glow_lichen', 'sculk_vein', 'resin_clump', 'lily_pad', 'frogspawn',
  'bamboo', 'bamboo_sapling', 'torchflower_crop', 'pitcher_crop',
]);

function isFullCubeTranslucent(type) {
  if (!type) return false;
  const id = type === 'slime' ? 'slime_block' : (type === 'honey' ? 'honey_block' : type);
  if (
    id === 'glass' || id === 'tinted_glass' ||
    id === 'ice' || id === 'frosted_ice' ||
    id === 'slime_block' || id === 'honey_block' ||
    id === 'spawner' || id === 'trial_spawner' ||
    id === 'vault' || id === 'mangrove_roots'
  ) return true;
  if (id.endsWith('_stained_glass') || id.endsWith('_leaves') || id.endsWith('_grate')) return true;
  const cat = getCatalogEntry(id);
  return !!cat && cat.shape === 'cube' && !!cat.tr && id !== 'nether_portal' && id !== 'beacon' && id !== 'end_portal' && id !== 'scaffolding';
}

const FACING_NORTH_YAW = {
  north: 0,
  west: Math.PI / 2,
  south: Math.PI,
  east: -Math.PI / 2,
};

const DUST_CONNECTORS = new Set([
  'dust', 'torch', 'comparator', 'lever', 'button',
  'redstone_block', 'target', 'sculk_sensor', 'calibrated_sculk_sensor',
  'daylight_detector', 'oak_pressure_plate', 'stone_pressure_plate',
  'light_weighted_pressure_plate', 'heavy_weighted_pressure_plate',
  'tripwire_hook', 'trapped_chest', 'lightning_rod', 'lectern', 'detector_rail',
]);

function powerToThreeColor(power) {
  const rgb = REDSTONE_POWER_RGB[Math.max(0, Math.min(15, power | 0))];
  return new THREE.Color(rgb[0] / 255, rgb[1] / 255, rgb[2] / 255);
}

// 6 faces of a unit cube centered at origin (-0.5..+0.5) with face normal, tangent u, bitangent v, and Minecraft shade
const CUBE_FACES = [
  { name: 'east', matIdx: 0, n: [1, 0, 0], u: [0, 0, -1], v: [0, 1, 0], shade: 0.86 },
  { name: 'west', matIdx: 1, n: [-1, 0, 0], u: [0, 0, 1], v: [0, 1, 0], shade: 0.86 },
  { name: 'up', matIdx: 2, n: [0, 1, 0], u: [1, 0, 0], v: [0, 0, -1], shade: 1.0 },
  { name: 'down', matIdx: 3, n: [0, -1, 0], u: [1, 0, 0], v: [0, 0, 1], shade: 0.78 },
  { name: 'south', matIdx: 4, n: [0, 0, 1], u: [1, 0, 0], v: [0, 1, 0], shade: 0.92 },
  { name: 'north', matIdx: 5, n: [0, 0, -1], u: [-1, 0, 0], v: [0, 1, 0], shade: 0.92 },
];

const FACE_BY_NAME = Object.fromEntries(CUBE_FACES.map((f) => [f.name, f]));

const AO_CURVE = [1.0, 0.86, 0.74, 0.62];

// Hoisted scratch math objects for buildAoCubeGeometry & buildMcElementGeometry (zero per-block allocations)
const _aoQuat = new THREE.Quaternion();
const _aoEuler = new THREE.Euler(0, 0, 0, 'XYZ');
const _aoVec = new THREE.Vector3();
const _mcTmpP = new THREE.Vector3();
const _mcTmpN = new THREE.Vector3();
const _mcAxis = new THREE.Vector3();
const _mcOrigin = new THREE.Vector3();
const _mcRotMat = new THREE.Matrix4();
const _mcElemGeoCache = new Map();
const _mcMergedGeoCache = new Map();

const FLY_KEYS = new Set(['KeyW', 'KeyS', 'KeyA', 'KeyD', 'KeyE', 'KeyQ', 'ShiftLeft']);
const NON_INSTANCED_ANIM_MOBS = new Set(['allay', 'bee', 'breeze', 'blaze', 'ghast', 'warden', 'shulker', 'phantom', 'vex']);
const VILLAGER_PROFESSIONS = new Set([
  'farmer', 'librarian', 'cleric', 'armorer', 'weaponsmith', 'toolsmith', 'butcher',
  'cartographer', 'fletcher', 'fisherman', 'leatherworker', 'mason', 'shepherd', 'nitwit',
]);
const VILLAGER_BIOMES = new Set(['plains', 'desert', 'jungle', 'savanna', 'snow', 'swamp', 'taiga']);
const COPPER_OX_NAMES = ['unaffected', 'exposed', 'weathered', 'oxidized'];

function nextPow2(n) {
  let p = 1;
  while (p < n) p <<= 1;
  return p;
}

function resolveCopperOxStage(ent) {
  const raw = ent?.oxidation ?? ent?.copper_oxidation ?? ent?.weather_state ?? ent?.props?.oxidation ?? 0;
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return COPPER_OX_NAMES[Math.max(0, Math.min(3, Math.round(raw)))] || 'unaffected';
  }
  const s = String(raw || '').toLowerCase().replace(/^minecraft:/, '');
  if (s === '1' || s === 'exposed') return 'exposed';
  if (s === '2' || s === 'weathered') return 'weathered';
  if (s === '3' || s === 'oxidized') return 'oxidized';
  return 'unaffected';
}

const VILLAGER_LEVEL_NAMES = ['stone', 'iron', 'gold', 'emerald', 'diamond'];
const VILLAGER_LEVEL_HEX = { stone: 0x9ca3af, iron: 0xe2e8f0, gold: 0xfacc15, emerald: 0x10b981, diamond: 0x38bdf8 };
const WOLF_VARIANTS = ['pale', 'woods', 'ashen', 'black', 'chestnut', 'rusty', 'snowy', 'spotted', 'striped'];
const AXOLOTL_VARIANTS = ['lucy', 'wild', 'gold', 'cyan', 'blue'];

function resolveVillagerMeta(ent) {
  const rawProf = String(ent?.profession ?? ent?.villager_profession ?? ent?.props?.profession ?? '').toLowerCase().replace(/^minecraft:/, '');
  const rawBiome = String(ent?.villager_type ?? ent?.biome ?? ent?.props?.villager_type ?? 'plains').toLowerCase().replace(/^minecraft:/, '');
  const rawLvl = Number(ent?.villager_level ?? ent?.level ?? ent?.props?.villager_level ?? 1);
  const level = Number.isFinite(rawLvl) ? Math.max(1, Math.min(5, Math.round(rawLvl))) : 1;
  const prof = VILLAGER_PROFESSIONS.has(rawProf) ? rawProf : '';
  return {
    prof,
    biome: VILLAGER_BIOMES.has(rawBiome) ? rawBiome : 'plains',
    level,
    levelName: prof ? (VILLAGER_LEVEL_NAMES[level - 1] || 'stone') : '',
  };
}

function resolveWolfVariant(ent) {
  const raw = ent?.variant ?? ent?.wolf_variant ?? ent?.color ?? ent?.props?.variant ?? 'pale';
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return WOLF_VARIANTS[Math.max(0, Math.min(WOLF_VARIANTS.length - 1, Math.round(raw)))] || 'pale';
  }
  const s = String(raw || 'pale').toLowerCase().replace(/^minecraft:/, '').replace(/^wolf_/, '');
  if (WOLF_VARIANTS.includes(s)) return s;
  return 'pale';
}

function resolveAxolotlVariant(ent) {
  const raw = ent?.variant ?? ent?.axolotl_variant ?? ent?.color ?? ent?.props?.variant ?? 'lucy';
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return AXOLOTL_VARIANTS[Math.max(0, Math.min(AXOLOTL_VARIANTS.length - 1, Math.round(raw)))] || 'lucy';
  }
  const s = String(raw || 'lucy').toLowerCase().replace(/^minecraft:/, '').replace(/^axolotl_/, '');
  if (s === 'pink') return 'lucy';
  if (s === 'brown') return 'wild';
  if (AXOLOTL_VARIANTS.includes(s)) return s;
  return 'lucy';
}

const CAT_VARIANTS = [
  'tabby', 'black', 'red', 'siamese', 'british_shorthair',
  'calico', 'persian', 'ragdoll', 'white', 'jellie', 'all_black',
];

function resolveCatVariant(ent) {
  const raw = ent?.variant ?? ent?.cat_variant ?? ent?.color ?? ent?.props?.variant ?? 'tabby';
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return CAT_VARIANTS[Math.max(0, Math.min(CAT_VARIANTS.length - 1, Math.round(raw)))] || 'tabby';
  }
  const s = String(raw || 'tabby').toLowerCase().replace(/^minecraft:/, '').replace(/^cat_/, '');
  if (CAT_VARIANTS.includes(s)) return s;
  if (s === 'tuxedo') return 'black';
  if (s === 'ginger' || s === 'orange') return 'red';
  return 'tabby';
}

function resolveIronGolemCrack(ent) {
  const raw = ent?.crackiness ?? ent?.props?.crackiness;
  if (raw !== undefined && raw !== null && raw !== '') {
    const s = String(raw).toLowerCase();
    if (s === 'high' || s === '3') return 'high';
    if (s === 'medium' || s === '2') return 'medium';
    if (s === 'low' || s === '1') return 'low';
    if (s === 'none' || s === '0') return '';
  }
  const mhp = Number(ent?.max_health ?? 100);
  const hp = Number(ent?.health ?? mhp);
  if (mhp > 0 && Number.isFinite(hp)) {
    const frac = hp / mhp;
    if (frac < 0.25) return 'high';
    if (frac < 0.50) return 'medium';
    if (frac < 0.75) return 'low';
  }
  return '';
}

function getMinecartCargoTier(ent, variant) {
  if (variant === 'furnace') {
    return (Number(ent?.fuel || 0) > 0 || !!ent?.lit) ? 'lit' : 'empty';
  }
  if (variant !== 'hopper' && variant !== 'chest') return 'empty';
  const inv = ent?.inventory;
  const slots = Array.isArray(inv?.slots) ? inv.slots : [];
  let totalItems = Number(inv?.total_items ?? ent?.items ?? 0);
  if (!totalItems && slots.length) {
    for (let i = 0; i < slots.length; i++) totalItems += Number(slots[i]?.count || 0);
  }
  if (totalItems <= 0) return 'empty';
  const maxSlots = Number(inv?.size || (variant === 'hopper' ? 5 : 27));
  let fillFrac = 0;
  if (slots.length) {
    for (let i = 0; i < slots.length; i++) {
      const ms = Number(slots[i]?.max_stack || 64);
      fillFrac += Math.min(1, Number(slots[i]?.count || 0) / Math.max(1, ms));
    }
    fillFrac /= Math.max(1, maxSlots);
  } else {
    fillFrac = totalItems / Math.max(1, maxSlots * 64);
  }
  return fillFrac >= 0.72 || slots.length >= maxSlots ? 'full' : 'partial';
}

function parsePlainTextLine(raw) {
  if (raw === undefined || raw === null) return '';
  const s = String(raw);
  const t = s.trim();
  if (t.startsWith('{') && t.endsWith('}')) {
    try {
      const o = JSON.parse(t);
      if (o && typeof o === 'object' && typeof o.text === 'string') return o.text;
    } catch {}
  }
  return s;
}

function serializeBlockEntitySig(be) {
  if (!be || typeof be !== 'object') return '';
  let out = String(be.id || '');
  if (be.front_text) {
    const msgs = Array.isArray(be.front_text.messages) ? be.front_text.messages.join('\n') : '';
    out += `|f:${be.front_text.color || 'black'}:${be.front_text.has_glowing_text ? 1 : 0}:${msgs}`;
  }
  if (be.back_text) {
    const msgs = Array.isArray(be.back_text.messages) ? be.back_text.messages.join('\n') : '';
    out += `|b:${be.back_text.color || 'black'}:${be.back_text.has_glowing_text ? 1 : 0}:${msgs}`;
  }
  if (Array.isArray(be.patterns) && be.patterns.length) {
    out += '|p:' + be.patterns.map((p) => `${p.pattern}:${p.color}`).join(',');
  }
  if (Array.isArray(be.Items) && be.Items.length) {
    out += '|it:' + be.Items.map((it) => (typeof it === 'string' ? it : `${it?.Slot ?? ''}:${it?.id ?? it?.item ?? ''}`)).join(',');
  }
  if (be.sherds) {
    out += '|sh:' + (Array.isArray(be.sherds) ? be.sherds.join(',') : JSON.stringify(be.sherds));
  }
  if (be.RecordItem?.id || be.record) {
    out += '|rec:' + String(be.RecordItem?.id || be.record);
  }
  if (be.beam !== undefined || be.Age !== undefined) {
    out += `|gw:${be.beam ? 1 : 0}:${be.Age ?? ''}`;
  }
  return out;
}

function serializeProps(props) {
  if (!props) return '';
  const keys = Object.keys(props);
  if (!keys.length) return '';
  if (keys.length === 1) return `${keys[0]}=${props[keys[0]]}`;
  keys.sort();
  let out = '';
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    out += (i ? ',' : '') + k + '=' + props[k];
  }
  return out;
}

function quantizeOpacity(op) {
  return Math.round(Math.max(0, Math.min(1, op)) * 20) * 50;
}

function blockSig(b, op) {
  const ckSlots = Array.isArray(b.cooking_slots) ? b.cooking_slots.map((s) => (typeof s === 'string' ? s : (s?.item || s?.id || ''))).join(',') : '';
  const stxt = b.sign_text ? (Array.isArray(b.sign_text) ? b.sign_text.join('\n') : String(b.sign_text)) : '';
  const shStr = b.sherds ? (Array.isArray(b.sherds) ? b.sherds.join(',') : JSON.stringify(b.sherds)) : '';
  return `${b.type}|${b._mc_id ?? ''}|${b.kind ?? ''}|${b.power ?? ''}|${b.powered ? 1 : 0}|${b.dot ? 1 : 0}|${b.short ? 1 : 0}|${b.note ?? ''}|${b.has_record ? 1 : 0}|${b.record ?? ''}|${b.has_book ? 1 : 0}|${b.bloom ? 1 : 0}|${b.can_summon ? 1 : 0}|${b.shrieking ? 1 : 0}|${b.ominous ? 1 : 0}|${b.trial_spawner_state ?? ''}|${b.vault_state ?? ''}|${b.creaking_heart_state ?? ''}|${b.active ? 1 : 0}|${b.ringing ? 1 : 0}|${b.brew_time ?? ''}|${b.fuel ?? ''}|${b.lit === undefined ? '' : (b.lit ? 1 : 0)}|${b.delay ?? ''}|${b.locked ? 1 : 0}|${b.mode ?? ''}|${b.output ?? ''}|${b.facing ?? ''}|${b.orientation ?? ''}|${b.attached ?? ''}|${b.extended ? 1 : 0}|${b.sticky ? 1 : 0}|${b.open ? 1 : 0}|${b.signal ?? ''}|${b.color ?? ''}|${b.axis ?? ''}|${b.level ?? ''}|${b.triggered ? 1 : 0}|${b.crafting ? 1 : 0}|${b.occupied_slots ?? ''}|${b.wood ? 1 : 0}|${b.inverted ? 1 : 0}|${b.waterlogged ? 1 : 0}|${b.age ?? ''}|${b.half ?? ''}|${b.leaves ?? ''}|${b.beam ? 1 : 0}|${b.hatch ?? ''}|${b.eggs ?? ''}|${b.eye ? 1 : 0}|${b.dusted ?? ''}|${b.berries ? 1 : 0}|${b.flower_amount ?? ''}|${b.honey_level ?? ''}|${b.progress ?? ''}|${b.extending ? 1 : 0}|${b.moved?.type ?? ''}|${b.moved?.facing ?? ''}|${b.moved?.sticky ? 1 : 0}|${ckSlots}|${stxt}|${shStr}|${quantizeOpacity(op)}|${serializeProps(b.props)}|${serializeBlockEntitySig(b.block_entity)}`;
}

function entityYOffset(et) {
  if (et === 'item') return 0.28;
  if (et === 'primed_tnt' || et === 'falling_block') return 0.49;
  if (et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart' || et === 'furnace_minecart') return 0;
  if (et === 'mob' || et === 'boat' || et === 'chest_boat' || et === 'armor_stand' || et === 'item_frame' || et === 'glow_item_frame' || et === 'end_crystal' || et === 'area_effect_cloud' || et === 'evoker_fangs') return 0;
  if (et === 'trident') return 0.35;
  if (et === 'large_fireball' || et === 'fireball' || et === 'dragon_fireball') return 0.42;
  if (et === 'small_fireball') return 0.26;
  if (et === 'shulker_bullet') return 0.25;
  if (et === 'arrow' || et === 'spectral_arrow' || et === 'egg' || et === 'snowball' || et === 'ender_pearl' || et === 'wind_charge' || et === 'splash_potion' || et === 'lingering_potion' || et === 'experience_bottle' || et === 'firework_rocket' || et === 'fishing_bobber' || et === 'wither_skull') return 0.18;
  if (et === 'xp_orb' || et === 'experience_orb') return 0.22;
  return 0.28;
}

function resolveEntityType(ent) {
  const t = ent?.type || ent?.kind || '';
  return t === 'projectile' ? (ent.projectile || ent.kind || 'projectile') : t;
}

function entitySig(ent) {
  const et = resolveEntityType(ent);
  if (et === 'item') {
    return `item|${ent.item || 'diamond'}|${Number(ent.count || 1) > 1 ? 2 : 1}`;
  }
  if (et === 'primed_tnt') {
    const fuse = typeof ent.fuse === 'number' ? ent.fuse : 79;
    const swell = fuse <= 10 ? fuse : -1;
    return `primed_tnt|${Math.floor(fuse / 5) % 2}|${swell}|${ent.underwater_tnt ? 1 : 0}`;
  }
  if (et === 'falling_block') {
    return `falling_block|${ent.block || 'sand'}`;
  }
  if (et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart' || et === 'furnace_minecart') {
    const variant = ent.variant || (et === 'hopper_minecart' ? 'hopper' : et === 'chest_minecart' ? 'chest' : et === 'tnt_minecart' ? 'tnt' : et === 'furnace_minecart' ? 'furnace' : 'normal');
    const fuseNum = typeof ent.fuse === 'number' ? ent.fuse : -1;
    const flash = fuseNum >= 0 ? (Math.floor(fuseNum / 5) % 2) : -1;
    const swell = variant === 'tnt' && fuseNum >= 0 && fuseNum <= 10 ? fuseNum : -1;
    const cargoTier = getMinecartCargoTier(ent, variant);
    const fuelLit = (Number(ent.fuel || 0) > 0 || !!ent.lit) ? 1 : 0;
    return `cart|${variant}|${cargoTier}|${flash}|${swell}|${fuelLit}`;
  }
  if (et === 'end_crystal') {
    const bt = Array.isArray(ent.beam_target) ? ent.beam_target.map((n) => Math.round(Number(n) || 0)).join(',') : '';
    return `end_crystal|${ent.show_bottom === false || ent.base === false ? 0 : 1}|${bt}`;
  }
  if (et === 'item_frame' || et === 'glow_item_frame') {
    return `${et}|${ent.facing || 'north'}|${ent.has_item === false ? 0 : 1}|${ent.item || 'diamond'}|${((ent.rotation | 0) % 8 + 8) % 8}|${ent.glow ? 1 : 0}`;
  }
  if (et === 'armor_stand') {
    const armorKey = Array.isArray(ent.armor_items) ? ent.armor_items.map((x) => (x?.item || x || '')).join(',') : '';
    const handKey = Array.isArray(ent.hand_items) ? ent.hand_items.map((x) => (x?.item || x || '')).join(',') : '';
    const poseKey = ent.pose ? JSON.stringify(ent.pose) : '';
    return `armor_stand|${Math.round(Number(ent.yaw || 0))}|${ent.small ? 1 : 0}|${ent.no_base_plate ? 1 : 0}|${ent.invisible ? 1 : 0}|${armorKey}|${handKey}|${poseKey}`;
  }
  if (et === 'splash_potion' || et === 'lingering_potion') {
    return `${et}|${String(ent.potion || ent.effect || ent.potion_effect || 'water').toLowerCase()}`;
  }
  if (et === 'wither_skull') {
    return `wither_skull|${ent.dangerous || ent.charged || ent.blue || ent.wither_skull_charged ? 1 : 0}`;
  }
  if (et === 'large_fireball' || et === 'fireball') {
    return `large_fireball|${ent.fireball_reflected || ent.reflected ? 1 : 0}`;
  }
  if (et === 'arrow' || et === 'spectral_arrow' || et === 'trident') {
    const v = ent.vel || ent.velocity || [0, 0, 1];
    const onFire = (et === 'arrow' || et === 'spectral_arrow') && (!!ent.arrow_on_fire || Number(ent.on_fire || 0) > 0 || !!ent.flaming) ? 1 : 0;
    const pot = String(ent.potion_effect || ent.potion || ent.arrow_effect || '').toLowerCase();
    return `${et}|${Math.round((Number(v[0]) || 0) * 10)},${Math.round((Number(v[1]) || 0) * 10)},${Math.round((Number(v[2]) || 0) * 10)}|${onFire}|${pot}`;
  }
  if (et === 'area_effect_cloud') {
    const r = Math.round(Number(ent.radius ?? 3.0) * 20);
    const pot = String(ent.potion_effect || ent.potion || ent.effect || (ent.is_dragon_breath ? 'dragon_breath' : 'water')).toLowerCase();
    return `area_effect_cloud|${r}|${pot}|${ent.is_dragon_breath ? 1 : 0}|${ent.color ?? ''}`;
  }
  if (et === 'evoker_fangs') {
    const wu = Math.round(Number(ent.warmup ?? ent.evoker_fangs_warmup ?? ent.life_ticks ?? 0));
    return `evoker_fangs|${wu}|${Math.round(Number(ent.yaw || 0))}`;
  }
  if (et === 'mob') {
    const mobName = String(ent.mob || 'sheep').toLowerCase();
    const hurt = Number(ent.hurt_cooldown || 0) > 5 ? 1 : 0;
    const fire = Number(ent.on_fire || 0) > 0 ? 1 : 0;
    const glow = (Number(ent.glowing_ticks || 0) > 0 || !!ent.glowing) ? 1 : 0;
    const held = ent.held_item || ent.allay_held_item || ent.item || ent.hand_item || ent.inventory?.slots?.[0]?.item || '';
    const endBlk = mobName === 'enderman' ? String(ent.enderman_held_block || '').toLowerCase().replace(/^minecraft:/, '') : '';
    const helm = String(ent.helmet || ent.armor_items?.[3]?.item || ent.armor_items?.[3] || '').toLowerCase().replace(/^minecraft:/, '');
    const chest = String(ent.chestplate || ent.armor_items?.[2]?.item || ent.armor_items?.[2] || '').toLowerCase().replace(/^minecraft:/, '');
    const legs = String(ent.leggings || ent.armor_items?.[1]?.item || ent.armor_items?.[1] || '').toLowerCase().replace(/^minecraft:/, '');
    const boots = String(ent.boots || ent.armor_items?.[0]?.item || ent.armor_items?.[0] || '').toLowerCase().replace(/^minecraft:/, '');
    const armExtras = `${Number(ent.frost_walker_level || 0) > 0 ? 1 : 0}:${Number(ent.leather_armor_pieces || 0)}:${Number(ent.gold_armor_pieces || 0)}`;
    const offhand = String(ent.offhand_item || ent.off_hand || ent.offhand || '').toLowerCase().replace(/^minecraft:/, '');
    const mBrown = (ent.mooshroom_brown === true || String(ent.variant || ent.props?.variant || '').toLowerCase() === 'brown') ? 1 : 0;
    const vMeta = (mobName === 'villager' || mobName === 'zombie_villager') ? resolveVillagerMeta(ent) : null;
    const ox = mobName === 'copper_golem' ? resolveCopperOxStage(ent) : '';
    const crack = mobName === 'iron_golem' ? resolveIronGolemCrack(ent) : '';
    const hp = Number(ent.health ?? ent.max_health ?? 20);
    const mhp = Number(ent.max_health ?? 20);
    const witherArmor = mobName === 'wither' && (Number(ent.wither_invuln_ticks || 0) > 0 || (mhp > 0 && hp <= mhp * 0.5)) ? 1 : 0;
    const curing = mobName === 'zombie_villager' && Number(ent.cure_ticks || 0) > 0 ? 1 : 0;
    const gBeamRaw = (mobName === 'guardian' || mobName === 'elder_guardian') && Number(ent.guardian_beam_ticks || 0) > 0;
    const gBeamBt = Array.isArray(ent.beam_target || ent.guardian_beam_target) ? (ent.beam_target || ent.guardian_beam_target).join(',') : '';
    const gBeam = gBeamRaw ? `1:${gBeamBt}` : '';
    const chg = mobName === 'vex' && !!ent.charging ? 1 : 0;
    const sz = ent.size !== undefined && ent.size !== null ? Math.round(Number(ent.size)) : '';
    const vel = ent.vel || ent.velocity;
    const vy = Array.isArray(vel) ? (Number(vel[1]) || 0) : 0;
    const slimeJump = (mobName === 'slime' || mobName === 'magma_cube') && vy > 0.05 ? Math.round(Math.min(6, vy * 10)) : 0;
    const moving = (ent._moving || (Array.isArray(vel) && ((Number(vel[0]) || 0) ** 2 + (Number(vel[2]) || 0) ** 2) > 1e-5)) ? 1 : 0;
    const catVar = mobName === 'cat' ? resolveCatVariant(ent) : '';
    const armaRolled = mobName === 'armadillo' && !!(ent.armadillo_rolled || ent.rolled || ent.state === 'scared' || ent.state === 'rolled') ? 1 : 0;
    const shPeek = mobName === 'shulker' ? (ent.shulker_peek ?? ent.peek ?? '') : '';
    const strCold = mobName === 'strider' && !!(ent.strider_shivering || ent.cold || ent.shivering) ? 1 : 0;
    const strSad = mobName === 'strider' && !!(ent.saddled || ent.saddle) ? 1 : 0;
    const beeMeta = mobName === 'bee' ? `${ent.has_nectar || ent.nectar ? 1 : 0}:${ent.has_stung || ent.stung ? 1 : 0}` : '';
    const barter = mobName === 'piglin' && (Number(ent.barter_timer || 0) > 0 || !!ent.bartering || !!ent.admiring) ? 1 : 0;
    const wpn = (mobName === 'piglin' || mobName === 'drowned') ? `${ent.weapon || ent.main_hand || ''}:${offhand}:${ent.has_trident ? 1 : 0}:${ent.has_nautilus_shell ? 1 : 0}` : offhand;
    const castPose = mobName === 'evoker' && !!(ent.casting || ent.spellcasting || ent.spell || Number(ent.spell_ticks || 0) > 0) ? 1 : 0;
    const witchDrink = mobName === 'witch' && (Number(ent.witch_drink_ticks || ent.drink_ticks || 0) > 0 || !!ent.drinking) ? 1 : 0;
    const w19Pose = (mobName === 'sniffer' && Number(ent.sniffer_dig_ticks || 0) > 0 ? 'dig' : '') +
      (mobName === 'blaze' && Number(ent.blaze_charge_ticks || 0) > 0 ? 'bchg' : '') +
      (mobName === 'zombified_piglin' && (Number(ent.zombified_piglin_anger || 0) > 0 || !!ent.angry) ? 'zang' : '') +
      (mobName === 'creeper' && Number(ent.creeper_swell || 0) > 0 ? `sw${Math.round(Number(ent.creeper_swell))}` : '') +
      (mobName === 'ravager' ? `${Number(ent.ravager_stun_ticks || 0) > 0 ? 'st' : ''}${Number(ent.ravager_roar_ticks || 0) > 0 ? 'rr' : ''}` : '') +
      (mobName === 'goat' ? `${ent.goat_left_horn !== false ? 1 : 0}${ent.goat_right_horn !== false ? 1 : 0}${ent.goat_ram_target || ent.ramming ? 'R' : ''}` : '') +
      (mobName === 'pufferfish' ? `pf${Math.max(0, Math.min(2, Number(ent.puffer_state ?? ent.puff_state ?? 0) | 0))}` : '');
    return `mob|${mobName}|${hurt}|${fire}|${glow}|${ent.baby ? 1 : 0}|${ent.sheared ? 1 : 0}|${ent.shooting ? 1 : 0}|${ent.angry ? 1 : 0}|${catVar || (ent.variant ?? ent.wolf_variant ?? ent.axolotl_variant ?? '')}|${armaRolled}|${ent.color ?? ''}|${shPeek}|${strCold}:${strSad}|${beeMeta}|${barter}|${wpn}|${castPose}|${witchDrink}|${ent.tamed ? 1 : 0}:${ent.collar_color ?? ''}|${sz}|${slimeJump}|${ent.max_health ?? ''}|${ent.charged || ent.powered ? 1 : 0}|${witherArmor}|${curing}|${gBeam}|${crack}|${helm}:${chest}:${legs}:${boots}:${armExtras}|${chg}|${mBrown}|${vMeta ? `${vMeta.prof}:${vMeta.biome}:${vMeta.level}` : ''}|${ox}|${held}|${endBlk}|${w19Pose}|${moving}`;
  }
  return et;
}

function worldNormalShade(wn) {
  if (wn[1] > 0) return 1.0;
  if (wn[1] < 0) return 0.78;
  return wn[2] !== 0 ? 0.92 : 0.86;
}

/**
 * Build a unit BoxGeometry with per-vertex Minecraft voxel Ambient Occlusion + world-space directional face shading.
 * Automatically flips quad triangulation diagonal so AO interpolates symmetrically, and skips faces fully occluded
 * by an opaque solid neighbor when `isCullOccluderAt` is provided.
 */
const SINGLE_MAT_SLOT = [0, 0, 0, 0, 0, 0];

function buildAoCubeGeometry(bx, by, bz, isSolidAt, localRotY = 0, localRotZ = 0, localRotX = 0, isCullOccluderAt = null, slotRemap = null) {
  const hasRot = localRotX !== 0 || localRotY !== 0 || localRotZ !== 0;
  if (hasRot) {
    // Match Three.js Mesh default Euler 'XYZ' order
    _aoEuler.set(localRotX, localRotY, localRotZ, 'XYZ');
    _aoQuat.setFromEuler(_aoEuler);
  }

  const su = [-1, 1, 1, -1];
  const sv = [-1, -1, 1, 1];
  const cornerUV = [[0, 0], [1, 0], [1, 1], [0, 1]];
  const wnArr = [0, 0, 0];
  const wuArr = [0, 0, 0];
  const wvArr = [0, 0, 0];

  // Bucket emitted quads by deduplicated material slot so shared-material faces form ONE draw group!
  const slotBuckets = [];

  for (let fi = 0; fi < 6; fi++) {
    const f = CUBE_FACES[fi];
    let wn, wu, wv;
    if (hasRot) {
      _aoVec.set(f.n[0], f.n[1], f.n[2]).applyQuaternion(_aoQuat);
      wnArr[0] = Math.round(_aoVec.x); wnArr[1] = Math.round(_aoVec.y); wnArr[2] = Math.round(_aoVec.z);
      wn = wnArr;
    } else {
      wn = f.n;
    }

    // Occluded interior face culling (only active when both self & neighbor are opaque full cubes inside X-ray bounds)
    if (isCullOccluderAt && isCullOccluderAt(bx + wn[0], by + wn[1], bz + wn[2])) {
      continue;
    }

    if (hasRot) {
      _aoVec.set(f.u[0], f.u[1], f.u[2]).applyQuaternion(_aoQuat);
      wuArr[0] = Math.round(_aoVec.x); wuArr[1] = Math.round(_aoVec.y); wuArr[2] = Math.round(_aoVec.z);
      _aoVec.set(f.v[0], f.v[1], f.v[2]).applyQuaternion(_aoQuat);
      wvArr[0] = Math.round(_aoVec.x); wvArr[1] = Math.round(_aoVec.y); wvArr[2] = Math.round(_aoVec.z);
      wu = wuArr;
      wv = wvArr;
    } else {
      wu = f.u;
      wv = f.v;
    }

    const faceShade = worldNormalShade(wn);
    const cornerPos = [];
    const cornerAO = [];

    for (let c = 0; c < 4; c++) {
      const pu = su[c];
      const pv = sv[c];
      cornerPos.push([
        0.5 * (f.n[0] + pu * f.u[0] + pv * f.v[0]),
        0.5 * (f.n[1] + pu * f.u[1] + pv * f.v[1]),
        0.5 * (f.n[2] + pu * f.u[2] + pv * f.v[2]),
      ]);
      const s1 = isSolidAt(bx + wn[0] + pu * wu[0], by + wn[1] + pu * wu[1], bz + wn[2] + pu * wu[2]) ? 1 : 0;
      const s2 = isSolidAt(bx + wn[0] + pv * wv[0], by + wn[1] + pv * wv[1], bz + wn[2] + pv * wv[2]) ? 1 : 0;
      const cr = (s1 && s2)
        ? 1
        : (isSolidAt(
            bx + wn[0] + pu * wu[0] + pv * wv[0],
            by + wn[1] + pu * wu[1] + pv * wv[1],
            bz + wn[2] + pu * wu[2] + pv * wv[2]
          ) ? 1 : 0);
      const occ = (s1 && s2) ? 3 : (s1 + s2 + cr);
      cornerAO.push(AO_CURVE[occ] * faceShade);
    }

    const tris = (cornerAO[0] + cornerAO[2] > cornerAO[1] + cornerAO[3])
      ? [0, 1, 2, 0, 2, 3]
      : [1, 2, 3, 1, 3, 0];

    const matIdx = slotRemap ? slotRemap[f.matIdx] : f.matIdx;
    let bkt = slotBuckets[matIdx];
    if (!bkt) {
      bkt = { matIdx, pos: [], norm: [], uv: [], col: [] };
      slotBuckets[matIdx] = bkt;
    }

    for (let ti = 0; ti < 6; ti++) {
      const idx = tris[ti];
      const cp = cornerPos[idx];
      bkt.pos.push(cp[0], cp[1], cp[2]);
      bkt.norm.push(f.n[0], f.n[1], f.n[2]);
      const cuv = cornerUV[idx];
      bkt.uv.push(cuv[0], cuv[1]);
      const shade = cornerAO[idx];
      bkt.col.push(shade, shade, shade);
    }
  }

  const positions = [];
  const normals = [];
  const uvs = [];
  const colors = [];
  const groups = [];
  let vertCursor = 0;

  for (let si = 0; si < slotBuckets.length; si++) {
    const bkt = slotBuckets[si];
    if (!bkt || !bkt.pos.length) continue;
    const vCount = bkt.pos.length / 3;
    for (let i = 0; i < bkt.pos.length; i++) {
      positions.push(bkt.pos[i]);
      normals.push(bkt.norm[i]);
      colors.push(bkt.col[i]);
    }
    for (let i = 0; i < bkt.uv.length; i++) uvs.push(bkt.uv[i]);
    groups.push({ start: vertCursor, count: vCount, materialIndex: bkt.matIdx });
    vertCursor += vCount;
  }

  // All 6 faces occluded by opaque neighbors -> skip buried GPU mesh allocation completely!
  if (vertCursor === 0) return null;

  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
  if (groups.length > 1 || (groups.length === 1 && groups[0].materialIndex !== 0)) {
    for (const g of groups) geo.addGroup(g.start, g.count, g.materialIndex);
  }
  geo.userData.disposeGeo = true;
  return geo;
}

function defaultMcFaceUV(faceName, from, to) {
  const [x1, y1, z1] = from;
  const [x2, y2, z2] = to;
  switch (faceName) {
    case 'north': return [16 - x2, 16 - y2, 16 - x1, 16 - y1];
    case 'south': return [x1, 16 - y2, x2, 16 - y1];
    case 'east':  return [16 - z2, 16 - y2, 16 - z1, 16 - y1];
    case 'west':  return [z1, 16 - y2, z2, 16 - y1];
    case 'up':    return [x1, z1, x2, z2];
    case 'down':  return [x1, 16 - z2, x2, 16 - z1];
    default:      return [0, 0, 16, 16];
  }
}

/**
 * Build (or fetch cached) pixel-exact Minecraft 1.21.4 block-model element geometry from Mojang [0..16] pixel
 * coordinates, per-face [u1, v1, u2, v2] pixel UVs, clockwise UV rotation (0|90|180|270), and optional element rotation.
 */
function buildMcElementGeometry(from, to, faceDefs, elemRot = null) {
  const matKeys = [];
  const matKeyIndex = new Map();
  const faceSpecs = [];
  let geoKey = `${from[0]},${from[1]},${from[2]}|${to[0]},${to[1]},${to[2]}|`;
  if (elemRot && elemRot.angle) {
    const o = elemRot.origin || [8, 8, 8];
    geoKey += `${elemRot.angle},${elemRot.axis},${o[0]},${o[1]},${o[2]}|`;
  } else {
    geoKey += '|';
  }

  for (const [faceName, def] of Object.entries(faceDefs)) {
    if (!def || !def.tex) continue;
    const f = FACE_BY_NAME[faceName];
    if (!f) continue;

    const matKey = def.matKey || def.tex;
    let mIdx = matKeyIndex.get(matKey);
    if (mIdx === undefined) {
      mIdx = matKeys.length;
      matKeyIndex.set(matKey, mIdx);
      matKeys.push({ key: matKey, tex: def.tex, opts: def.opts || {} });
    }
    const uv = def.uv || defaultMcFaceUV(faceName, from, to);
    const steps = ((((def.rot || 0) / 90) | 0) % 4 + 4) % 4;
    faceSpecs.push({ f, mIdx, uv, steps });
    geoKey += `${faceName}:${mIdx}:${uv[0]},${uv[1]},${uv[2]},${uv[3]}:${steps};`;
  }

  const cachedGeo = _mcElemGeoCache.get(geoKey);
  if (cachedGeo) {
    return { geo: cachedGeo, matKeys };
  }

  const [x1, y1, z1] = from;
  const [x2, y2, z2] = to;
  const cx = (x1 + x2) / 32 - 0.5;
  const cy = (y1 + y2) / 32 - 0.5;
  const cz = (z1 + z2) / 32 - 0.5;
  const hx = (x2 - x1) / 32;
  const hy = (y2 - y1) / 32;
  const hz = (z2 - z1) / 32;

  let hasElemRot = false;
  if (elemRot && elemRot.angle) {
    hasElemRot = true;
    const rad = (elemRot.angle * Math.PI) / 180;
    if (elemRot.axis === 'x') _mcAxis.set(1, 0, 0);
    else if (elemRot.axis === 'z') _mcAxis.set(0, 0, 1);
    else _mcAxis.set(0, 1, 0);
    _mcRotMat.makeRotationAxis(_mcAxis, rad);
    const o = elemRot.origin || [8, 8, 8];
    _mcOrigin.set(o[0] / 16 - 0.5, o[1] / 16 - 0.5, o[2] / 16 - 0.5);
  }

  const positions = [];
  const normals = [];
  const uvs = [];
  const colors = [];
  const groups = [];

  // Sort faces by material index so faces sharing the same material merge into ONE draw-call group!
  faceSpecs.sort((a, b) => a.mIdx - b.mIdx);

  let vertCursor = 0;
  const su = [-1, 1, 1, -1];
  const sv = [-1, -1, 1, 1];

  for (let i = 0; i < faceSpecs.length; i++) {
    const { f, mIdx, uv, steps } = faceSpecs[i];
    const [u1, v1, u2, v2] = uv;
    const baseUV = [
      [u1 / 16, 1 - v2 / 16], // c=0: bottom-left
      [u2 / 16, 1 - v2 / 16], // c=1: bottom-right
      [u2 / 16, 1 - v1 / 16], // c=2: top-right
      [u1 / 16, 1 - v1 / 16], // c=3: top-left
    ];

    _mcTmpN.set(f.n[0], f.n[1], f.n[2]);
    if (hasElemRot) _mcTmpN.transformDirection(_mcRotMat);
    const shade = f.shade;

    const cornerPos = [];
    for (let c = 0; c < 4; c++) {
      const pu = su[c];
      const pv = sv[c];
      _mcTmpP.set(
        cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
        cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
        cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz
      );
      if (hasElemRot) {
        _mcTmpP.sub(_mcOrigin).applyMatrix4(_mcRotMat).add(_mcOrigin);
      }
      cornerPos.push([_mcTmpP.x, _mcTmpP.y, _mcTmpP.z]);
    }

    for (const idx of [0, 1, 2, 0, 2, 3]) {
      const cp = cornerPos[idx];
      positions.push(cp[0], cp[1], cp[2]);
      normals.push(_mcTmpN.x, _mcTmpN.y, _mcTmpN.z);
      const buv = baseUV[(idx + steps) & 3];
      uvs.push(buv[0], buv[1]);
      colors.push(shade, shade, shade);
    }
    const prevG = groups.length ? groups[groups.length - 1] : null;
    if (prevG && prevG.materialIndex === mIdx) {
      prevG.count += 6;
    } else {
      groups.push({ start: vertCursor, count: 6, materialIndex: mIdx });
    }
    vertCursor += 6;
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
  for (const g of groups) geo.addGroup(g.start, g.count, g.materialIndex);
  geo.userData.sharedGeo = true;
  _mcElemGeoCache.set(geoKey, geo);
  return { geo, matKeys };
}

/**
 * Merge multiple Mojang [0..16] block-model elements into ONE cached BufferGeometry bucketed by unique material,
 * collapsing 5-9 separate meshes (e.g. hopper, composter, cauldron, brewing_stand, lectern) to 1-3 draw calls!
 */
function buildMergedMcElementsGeometry(elements) {
  const matKeys = [];
  const matKeyIndex = new Map();
  const buckets = [];
  let geoKey = 'M|';

  for (let ei = 0; ei < elements.length; ei++) {
    const el = elements[ei];
    const from = el.from;
    const to = el.to;
    const elemRot = el.elemRot || null;
    geoKey += `[${from[0]},${from[1]},${from[2]}:${to[0]},${to[1]},${to[2]}`;
    if (elemRot && elemRot.angle) {
      const o = elemRot.origin || [8, 8, 8];
      geoKey += `@${elemRot.angle},${elemRot.axis},${o[0]},${o[1]},${o[2]}`;
    }
    geoKey += '|';
    for (const [faceName, def] of Object.entries(el.faces || {})) {
      if (!def || !def.tex) continue;
      const f = FACE_BY_NAME[faceName];
      if (!f) continue;
      const optSig = def.opts
        ? `${def.opts.cutout ? 1 : 0},${def.opts.side ?? ''},${def.opts.emissive ?? 0},${def.opts.emissiveIntensity ?? 0}`
        : '';
      const matKey = def.matKey || `${def.tex}|${optSig}`;
      let mIdx = matKeyIndex.get(matKey);
      if (mIdx === undefined) {
        mIdx = matKeys.length;
        matKeyIndex.set(matKey, mIdx);
        matKeys.push({ key: matKey, tex: def.tex, opts: def.opts || {} });
        buckets.push([]);
      }
      const uv = def.uv || defaultMcFaceUV(faceName, from, to);
      const steps = ((((def.rot || 0) / 90) | 0) % 4 + 4) % 4;
      buckets[mIdx].push({ from, to, elemRot, f, uv, steps });
      geoKey += `${faceName}:${mIdx}:${uv[0]},${uv[1]},${uv[2]},${uv[3]}:${steps};`;
    }
    geoKey += ']';
  }

  const cached = _mcMergedGeoCache.get(geoKey);
  if (cached) return { geo: cached, matKeys };

  const positions = [];
  const normals = [];
  const uvs = [];
  const colors = [];
  const groups = [];
  let vertCursor = 0;
  const su = [-1, 1, 1, -1];
  const sv = [-1, -1, 1, 1];

  for (let mIdx = 0; mIdx < buckets.length; mIdx++) {
    const list = buckets[mIdx];
    if (!list.length) continue;
    const start = vertCursor;
    for (let i = 0; i < list.length; i++) {
      const { from, to, elemRot, f, uv, steps } = list[i];
      const cx = (from[0] + to[0]) / 32 - 0.5;
      const cy = (from[1] + to[1]) / 32 - 0.5;
      const cz = (from[2] + to[2]) / 32 - 0.5;
      const hx = (to[0] - from[0]) / 32;
      const hy = (to[1] - from[1]) / 32;
      const hz = (to[2] - from[2]) / 32;
      let hasElemRot = false;
      if (elemRot && elemRot.angle) {
        hasElemRot = true;
        const rad = (elemRot.angle * Math.PI) / 180;
        if (elemRot.axis === 'x') _mcAxis.set(1, 0, 0);
        else if (elemRot.axis === 'z') _mcAxis.set(0, 0, 1);
        else _mcAxis.set(0, 1, 0);
        _mcRotMat.makeRotationAxis(_mcAxis, rad);
        const o = elemRot.origin || [8, 8, 8];
        _mcOrigin.set(o[0] / 16 - 0.5, o[1] / 16 - 0.5, o[2] / 16 - 0.5);
      }
      const [u1, v1, u2, v2] = uv;
      const baseUV = [
        [u1 / 16, 1 - v2 / 16],
        [u2 / 16, 1 - v2 / 16],
        [u2 / 16, 1 - v1 / 16],
        [u1 / 16, 1 - v1 / 16],
      ];
      _mcTmpN.set(f.n[0], f.n[1], f.n[2]);
      if (hasElemRot) _mcTmpN.transformDirection(_mcRotMat);
      const shade = f.shade;
      const cornerPos = [];
      for (let c = 0; c < 4; c++) {
        const pu = su[c];
        const pv = sv[c];
        _mcTmpP.set(
          cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
          cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
          cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
        );
        if (hasElemRot) _mcTmpP.sub(_mcOrigin).applyMatrix4(_mcRotMat).add(_mcOrigin);
        cornerPos.push([_mcTmpP.x, _mcTmpP.y, _mcTmpP.z]);
      }
      for (const idx of [0, 1, 2, 0, 2, 3]) {
        const cp = cornerPos[idx];
        positions.push(cp[0], cp[1], cp[2]);
        normals.push(_mcTmpN.x, _mcTmpN.y, _mcTmpN.z);
        const buv = baseUV[(idx + steps) & 3];
        uvs.push(buv[0], buv[1]);
        colors.push(shade, shade, shade);
      }
      vertCursor += 6;
    }
    groups.push({ start, count: vertCursor - start, materialIndex: mIdx });
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
  for (const g of groups) geo.addGroup(g.start, g.count, g.materialIndex);
  geo.userData.sharedGeo = true;
  _mcMergedGeoCache.set(geoKey, geo);
  return { geo, matKeys };
}

/**
 * Infinite anti-aliased procedural GLSL grid (1-block minor + 16-block chunk major, smooth radial fog).
 */
function createInfiniteGridMesh() {
  const geo = new THREE.PlaneGeometry(400, 400);
  geo.rotateX(-Math.PI / 2);
  const mat = new THREE.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    uniforms: {
      uMinorColor: { value: new THREE.Color(0x232732) },
      uMajorColor: { value: new THREE.Color(0x363d4e) },
      uFadeDist: { value: 64.0 },
      uOpacity: { value: 0.9 },
    },
    vertexShader: `
      varying vec3 vWorldPos;
      void main() {
        vec4 wp = modelMatrix * vec4(position, 1.0);
        vWorldPos = wp.xyz;
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
    fragmentShader: `
      uniform vec3 uMinorColor;
      uniform vec3 uMajorColor;
      uniform float uFadeDist;
      uniform float uOpacity;
      varying vec3 vWorldPos;

      float gridLine(vec2 coord, float scale) {
        vec2 g = abs(fract(coord / scale - 0.5) - 0.5) / fwidth(coord / scale);
        float line = min(g.x, g.y);
        return 1.0 - min(line, 1.0);
      }

      void main() {
        float minor = gridLine(vWorldPos.xz, 1.0);
        float major = gridLine(vWorldPos.xz, 16.0);
        float dist = length(vWorldPos.xz - cameraPosition.xz);
        float fade = smoothstep(uFadeDist, uFadeDist * 0.14, dist);
        vec3 col = mix(uMinorColor, uMajorColor, major);
        float alpha = max(minor * 0.48, major * 0.85) * fade * uOpacity;
        if (alpha < 0.005) discard;
        gl_FragColor = vec4(col, alpha);
      }
    `,
  });
  const mesh = new THREE.Mesh(geo, mat);
  mesh.position.y = -0.004;
  mesh.renderOrder = -1;
  return mesh;
}

export class RedstoneRenderer3D {
  constructor(canvas, callbacks = {}) {
    this.canvas = canvas;
    this.callbacks = callbacks;

    this.scene = new THREE.Scene();
    this.envMode = 'dark';

    const w = canvas.clientWidth || 800;
    const h = canvas.clientHeight || 600;
    this.camera = new THREE.PerspectiveCamera(44, w / h, 0.1, 450);
    this.camera.position.set(10, 9, 12);

    const isCoarsePointer = typeof window !== 'undefined' && !!window.matchMedia?.('(pointer: coarse)')?.matches;
    this._isCoarsePointer = isCoarsePointer;
    this._shadowIntervalMs = isCoarsePointer ? 100 : 40;
    this._isOrbitDragging = false;
    this._baseMaxDpr = Math.min(window.devicePixelRatio || 1, isCoarsePointer ? 1.5 : 2);
    this._currentDpr = this._baseMaxDpr;
    this._lowFpsStreak = 0;
    this._highFpsStreak = 0;
    this.renderer = new THREE.WebGLRenderer({
      canvas,
      antialias: !isCoarsePointer || (window.devicePixelRatio || 1) <= 1.5,
      alpha: true,
      preserveDrawingBuffer: false,
      powerPreference: 'high-performance',
    });
    this.renderer.setPixelRatio(this._currentDpr);
    this.renderer.setSize(w, h, false);
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    this.renderer.toneMapping = THREE.NeutralToneMapping;
    this.renderer.toneMappingExposure = 1.0;
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    this.renderer.shadowMap.autoUpdate = false;
    this.renderer.shadowMap.needsUpdate = true;

    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.enableDamping = true;
    this.controls.dampingFactor = 0.09;
    this.controls.target.set(3, 1.5, 2);
    this.controls.addEventListener('change', () => {
      if (!this._inUpdate) this.requestRender();
    });
    this.controls.addEventListener('start', () => {
      this._isOrbitDragging = true;
    });
    this.controls.addEventListener('end', () => {
      this._isOrbitDragging = false;
      if (this._shadowUpdatePending) {
        this._markShadowDirty(true);
        this.requestRender();
      }
    });

    this.hemiLight = new THREE.HemisphereLight(0xdce8ff, 0x2a2f3d, 0.78);
    this.scene.add(this.hemiLight);

    this.sunLight = new THREE.DirectionalLight(0xfff7e8, 1.18);
    this.sunLight.position.set(22, 36, 18);
    this.sunLight.castShadow = true;
    const shadowRes = isCoarsePointer ? 1024 : 2048;
    this.sunLight.shadow.mapSize.set(shadowRes, shadowRes);
    this.sunLight.shadow.camera.near = 2;
    this.sunLight.shadow.camera.far = 120;
    this.sunLight.shadow.camera.left = -28;
    this.sunLight.shadow.camera.right = 28;
    this.sunLight.shadow.camera.top = 28;
    this.sunLight.shadow.camera.bottom = -28;
    this.sunLight.shadow.bias = -0.0003;
    this.sunLight.shadow.normalBias = 0.02;
    this.scene.add(this.sunLight);
    this.scene.add(this.sunLight.target);

    this.fillLight = new THREE.DirectionalLight(0x88a8d8, 0.28);
    this.fillLight.position.set(-18, 14, -20);
    this.scene.add(this.fillLight);

    const shadowPlaneGeo = new THREE.PlaneGeometry(240, 240);
    shadowPlaneGeo.rotateX(-Math.PI / 2);
    this.shadowFloor = new THREE.Mesh(
      shadowPlaneGeo,
      new THREE.ShadowMaterial({ opacity: 0.28 })
    );
    this.shadowFloor.receiveShadow = true;
    this.shadowFloor.position.y = -0.002;
    this.scene.add(this.shadowFloor);

    this.grid = createInfiniteGridMesh();
    this.scene.add(this.grid);

    // Invisible floor plane for raycasting empty grid cells in Build mode (supports blank canvas building!)
    this.floorY = 0;
    this.floorPlane = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);

    this.textures = createBlockTextures(THREE, (kind) => {
      if (this.chunkAtlas) {
        if (kind) this.chunkAtlas.syncTile(kind);
        else this.chunkAtlas.syncAll();
      }
      if (this.entityAtlas) {
        if (kind) this.entityAtlas.syncTile(kind);
        else this.entityAtlas.syncAll();
      }
      if (this._dustSheet) this._dustSheet.sync(kind);
      if (this._minecartHullSheet) this._minecartHullSheet.sync(kind);
      if (this._chestCartSheet) this._chestCartSheet.sync(kind);
      if ((!kind || kind === 'grass_block_top') && this._mcGrassTex) {
        this._mcGrassTex.needsUpdate = true;
      }
      if ((!kind || kind === 'item_fire_charge') && this._fireballSpriteMats) {
        if (this._fireballSpriteMats.normal) this._redrawFireballSpriteMat(this._fireballSpriteMats.normal);
        if (this._fireballSpriteMats.reflected) this._redrawFireballSpriteMat(this._fireballSpriteMats.reflected);
      }
      this.requestRender();
    });
    this.chunkAtlas = createChunkTextureAtlas(THREE, this.textures);
    this.entityAtlas = createEntityTextureAtlas(THREE, this.textures);
    this._entityAtlasMatCache = new Map();
    this._dustSheet = null;
    this._minecartHullSheet = null;
    this._chestCartSheet = null;
    this._chestCartMat = null;

    // Lazily initialized on first `setEnvironment('minecraft')` so dark-mode boot pays zero grass/cloud cost
    this._mcGrassEntry = null;
    this._mcGrassTex = null;
    this.mcGrassFloor = null;
    this.mcClouds = null;
    this._mcFloorPos = [0, -0.005, 0];
    this._mcCloudPos = [0, 0, 0];

    this.worldGroup = new THREE.Group();
    this.entityGroup = new THREE.Group();
    this.causalGroup = new THREE.Group();
    this.labelGroup = new THREE.Group();
    this.lightOverlayGroup = new THREE.Group();
    this.subtickOverlayGroup = new THREE.Group();
    this.bomHighlightGroup = new THREE.Group();
    this.diffHighlightGroup = new THREE.Group();
    this.schematicDiffGroup = new THREE.Group();
    this.regionSelectionGroup = new THREE.Group();
    this.heatmapGroup = new THREE.Group();
    this.fxGroup = new THREE.Group();
    this.chunkBorderGroup = new THREE.Group();
    this.measureGroup = new THREE.Group();
    this.redstoneNetGroup = new THREE.Group();
    this.scene.add(
      this.worldGroup,
      this.entityGroup,
      this.causalGroup,
      this.labelGroup,
      this.lightOverlayGroup,
      this.subtickOverlayGroup,
      this.bomHighlightGroup,
      this.diffHighlightGroup,
      this.schematicDiffGroup,
      this.regionSelectionGroup,
      this.heatmapGroup,
      this.fxGroup,
      this.chunkBorderGroup,
      this.measureGroup,
      this.redstoneNetGroup,
    );

    // Selected block outline
    const selGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.012, 1.012, 1.012));
    this.selectionBox = new THREE.LineSegments(
      selGeo,
      new THREE.LineBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.95 })
    );
    this.selectionBox.visible = false;
    this.scene.add(this.selectionBox);

    // Minecraft Creative hover outline (existing block)
    const hoverGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.008, 1.008, 1.008));
    this.hoverBox = new THREE.LineSegments(
      hoverGeo,
      new THREE.LineBasicMaterial({ color: 0xe4e7ec, transparent: true, opacity: 0.45 })
    );
    this.hoverBox.visible = false;
    this.scene.add(this.hoverBox);

    // Minecraft Build ghost wireframe + directional facing arrow
    this.ghostGroup = new THREE.Group();
    const ghostWire = new THREE.LineSegments(
      new THREE.EdgesGeometry(new THREE.BoxGeometry(1.006, 1.006, 1.006)),
      new THREE.LineBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.9 })
    );
    const ghostFill = new THREE.Mesh(
      new THREE.BoxGeometry(0.98, 0.98, 0.98),
      new THREE.MeshBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.14, depthWrite: false })
    );
    // Crisp arrow on top of ghost box pointing along +X (rotated to placement facing)
    this.ghostArrow = new THREE.Group();
    const shaft = new THREE.Mesh(
      new THREE.BoxGeometry(0.46, 0.03, 0.10),
      new THREE.MeshBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.92 })
    );
    shaft.position.set(-0.06, 0.52, 0);
    const tip = new THREE.Mesh(
      new THREE.ConeGeometry(0.14, 0.24, 4),
      new THREE.MeshBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.95 })
    );
    tip.rotation.z = -Math.PI / 2;
    tip.position.set(0.24, 0.52, 0);
    this.ghostArrow.add(shaft, tip);
    this.ghostGroup.add(ghostWire, ghostFill, this.ghostArrow);
    this.ghostGroup.visible = false;
    this.scene.add(this.ghostGroup);

    this.hoverConfig = { tool: 'interact', facing: 'east', showArrow: false };

    // Reusable shared unit geometries (never disposed per-frame)
    this.geoCube = new THREE.BoxGeometry(1, 1, 1);
    this.geoSlab = new THREE.BoxGeometry(1, 0.5, 1);
    this.geoDiodeBase = new THREE.BoxGeometry(1, 0.125, 1);
    this.geoDustPlane = new THREE.PlaneGeometry(1, 1);
    this.geoDustPlane.rotateX(-Math.PI / 2);
    this.geoRailSlope = new THREE.PlaneGeometry(1, Math.SQRT2);
    this.geoRailSlope.rotateX(-Math.PI / 4);
    this.geoDustClimbPlane = new THREE.PlaneGeometry(1, 1);
    this.geoFirePlane = new THREE.PlaneGeometry(1, 1);
    this.geoTorchPeg = new THREE.BoxGeometry(0.125, 0.5, 0.125);
    this.geoTorchTip = new THREE.BoxGeometry(0.125, 0.125, 0.125);
    this.geoDiodePeg = new THREE.BoxGeometry(0.125, 0.1875, 0.125);
    this.geoDiodeTip = new THREE.BoxGeometry(0.125, 0.125, 0.125);
    this.geoRepeaterLockBar = new THREE.BoxGeometry(0.125, 0.125, 0.75);
    this.geoPottedPlantPlane = new THREE.PlaneGeometry(0.62, 0.68);
    this.geoItemFramePlane = new THREE.PlaneGeometry(0.42, 0.42);
    this.geoDiffEdges = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.04, 1.04, 1.04));
    this.geoHopperLockEdges = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.02, 0.39, 1.02));
    this.geoCausalRingEdges = new THREE.EdgesGeometry(new THREE.BoxGeometry(1.03, 1.03, 1.03));
    this.geoCausalCone = new THREE.ConeGeometry(0.11, 0.26, 10);
    this.geoLightCell = new THREE.PlaneGeometry(0.86, 0.86);
    this.geoLightCell.rotateX(-Math.PI / 2);
    // Open-ended 4-sided square prism for authentic Beacon beams (zero top/bottom cap z-fighting!)
    this.geoBeamPrism = new THREE.CylinderGeometry(0.5, 0.5, 1, 4, 1, true);
    this.geoBeamPrism.rotateY(Math.PI / 4);
    for (const g of [
      this.geoCube, this.geoSlab, this.geoDiodeBase, this.geoDustPlane, this.geoRailSlope, this.geoDustClimbPlane, this.geoFirePlane,
      this.geoTorchPeg, this.geoTorchTip, this.geoDiodePeg, this.geoDiodeTip, this.geoRepeaterLockBar, this.geoPottedPlantPlane,
      this.geoItemFramePlane, this.geoDiffEdges, this.geoHopperLockEdges, this.geoCausalRingEdges, this.geoCausalCone, this.geoLightCell,
      this.geoBeamPrism,
    ]) {
      g.userData.sharedGeo = true;
    }

    // Shared material & sprite caches (tagged `userData.shared = true` so disposal never destroys them)
    this._matCache = new Map();
    this._atlasMatCache = new Map();
    this._dustMatCache = new Map();
    this._dustGeoCache = new Map();
    this._minecartGeoCache = new Map();
    this._groupedBoxGeoCache = new Map();
    this._atlasMcGeoCache = new Map();
    this._mobStaticGeoCache = new Map();
    this._redstoneGeoCache = new Map();
    this._signTextMatCache = new Map();
    this._bannerPatternMatCache = new Map();
    this._breezeWindGeos = null;
    this._breezeWindTex = null;
    this._breezeWindMat = null;
    this._breezeEyesMat = null;
    this._minecartHullMat = null;
    this._endermanEyeMat = null;
    this._colorMatCache = new Map();
    this._fullbrightMatCache = new Map();
    this._signalSpriteMatCache = new Map();
    this._itemSpriteMatCache = new Map();
    this._orderBadgeMatCache = new Map();
    this._noteParticles = [];
    this._noteSpriteTex = null;
    this._beaconBeamTex = null;
    this._beaconBeamOuterTex = null;

    this._diffLineMat = new THREE.LineBasicMaterial({ color: 0xeab308 });
    this._diffLineMat.userData.shared = true;
    this._bomLineMat = new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.95 });
    this._bomLineMat.userData.shared = true;
    this._chunkBorderMat = new THREE.LineBasicMaterial({ color: 0xfacc15, transparent: true, opacity: 0.55 });
    this._chunkBorderMat.userData.shared = true;
    this._slimeChunkBorderMat = new THREE.LineBasicMaterial({ color: 0x4ade80, transparent: true, opacity: 0.85 });
    this._slimeChunkBorderMat.userData.shared = true;
    this._measureBoxMat = new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.92, depthTest: false });
    this._measureBoxMat.userData.shared = true;
    this._torchGlowMat = null;
    this._b36WireMat = new THREE.LineBasicMaterial({ color: 0xf97316, transparent: true, opacity: 0.52 });
    this._b36WireMat.userData.shared = true;
    this._qcDashMat = new THREE.LineDashedMaterial({
      color: 0x22d3ee,
      dashSize: 0.16,
      gapSize: 0.10,
      transparent: true,
      opacity: 0.92,
      depthTest: false,
    });
    this._qcDashMat.userData.shared = true;
    this._budWireMat = new THREE.LineBasicMaterial({ color: 0x22d3ee, transparent: true, opacity: 0.88 });
    this._budWireMat.userData.shared = true;
    this._hopperLockMat = new THREE.LineBasicMaterial({ color: 0xd9463e });
    this._hopperLockMat.userData.shared = true;
    this._causalMatPrimary = new THREE.MeshBasicMaterial({ color: 0xf59e0b, transparent: true, opacity: 0.92 });
    this._causalMatPrimary.userData.shared = true;
    this._causalMatSecondary = new THREE.MeshBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.92 });
    this._causalMatSecondary.userData.shared = true;
    this._causalLinePrimary = new THREE.LineBasicMaterial({ color: 0xf59e0b, transparent: true, opacity: 0.85 });
    this._causalLinePrimary.userData.shared = true;
    this._causalLineSecondary = new THREE.LineBasicMaterial({ color: 0x7cc4fa, transparent: true, opacity: 0.85 });
    this._causalLineSecondary.userData.shared = true;

    const makeLightCellMat = (hex, opacity) => {
      const m = new THREE.MeshBasicMaterial({
        color: hex,
        transparent: true,
        opacity,
        depthWrite: false,
        side: THREE.DoubleSide,
        polygonOffset: true,
        polygonOffsetFactor: -2,
      });
      m.userData.shared = true;
      return m;
    };
    this._lightOverlayMats = {
      spawnable: makeLightCellMat(0xef4444, 0.58),
      creeper_only: makeLightCellMat(0xf97316, 0.58),
      leak: makeLightCellMat(0xeab308, 0.52),
      safe: makeLightCellMat(0x22c55e, 0.36),
    };

    // Incremental diff-based scene maps + 16x16x16 static cube chunk batching + instanced redstone pools
    this._blockMeshes = new Map();
    this._chunks = new Map();
    this._dirtyChunks = new Set();
    this._instancedRedstone = new Map();
    this._rsPoolEntries = new Map();
    this._dirtyRsPools = new Set();
    this._superBatchedRsPools = new Set();
    this._redstoneStaticAtlasMesh = null;
    this._redstoneEmissiveRedMesh = null;
    this._redstoneEmissiveWarmMesh = null;
    this._redstoneCutoutAtlasMesh = null;
    this._entityMeshes = new Map();
    this._instancedMinecarts = new Map();
    this._instancedMobs = new Map();
    this._instancedEntityPrevState = new Map();
    this._staticMobAtlasMesh = null;
    this._staticMobCutoutAtlasMesh = null;
    this._staticMobBasicMesh = null;
    // W18-GL1: Global Dynamic Animated-Mob Atlas Batch (THREE.DynamicDrawUsage)
    this._dynMobAtlasMesh = null;
    this._dynMobCutoutAtlasMesh = null;
    this._dynMobBasicMesh = null;
    this._dynMobBuckets = [];
    this._dynMobFaceEntitySpans = [];
    // W18-GL3: Global InstancedMesh pools for floating musical notes & active sculk tendrils
    this._globalNoteQuadPool = null;
    this._activeNoteBlocks = new Map();
    this._notePoolDirty = false;
    this._globalSculkTendrilPool = null;
    this._activeSculkSensors = new Map();
    this._sculkPoolDirty = false;
    this._globalSpawnerMobPool = null;
    this._spawnerMobPools = new Map();
    this._activeSpawners = new Map();
    this._spawnerPoolDirty = false;
    // W19-GL1: Global Bubble Column InstancedMesh pool (upward Soul Sand / downward Magma vortex)
    this._globalBubbleColumnPool = null;
    this._activeBubbleColumns = new Map();
    this._bubblePoolDirty = false;
    // W19-GL3 + W19-V3: Global Breeze wind funnel pool + Mob status-effect swirl & oxygen bubble pools
    this._globalBreezeRingPool = null;
    this._breezeRingEntries = [];
    this._globalMobEffectPool = null;
    this._mobEffectEntries = [];
    this._globalMobAirBubblePool = null;
    this._mobAirBubbleEntries = [];
    this._simPaused = true;
    this.lastMultiTouchEndMs = 0;
    this._lockedHopperRingsMesh = null;
    this._lockedHopperCoords = new Map();
    this._lockedHopperDirty = false;
    // W18-GL4 + W18-V10 caches
    this._fireballSpriteMats = { normal: null, reflected: null };
    this._bannerAtlasKeyCache = new Map();
    // W17-GL1: Global End Crystal & Beam InstancedMesh pools + cached beam materials
    this._endCrystalShellInstanced = null;
    this._endCrystalCoreInstanced = null;
    this._crystalBeamOuterInstanced = null;
    this._crystalBeamInnerInstanced = null;
    this._endCrystalEntries = [];
    this._crystalBeamEntries = [];
    this._beamMatCache = new Map();
    this._guardianBeamMat = null;
    this._crystalBeamOuterMat = null;
    this._crystalBeamInnerMat = null;
    this._sculkTendrilGeo = null;
    this._animatedChunkTiles = new Set();
    this._lastAnimTileMs = 0;
    this._animTileFrame = 0;
    this._hasBurningMobs = false;
    this._crossedFireGeo = null;
    this._lastDiffPayload = null;
    this._lastHeatmapPayload = null;
    this._heatmapBadgeMatCache = new Map();
    // Reusable zero-GC scratch containers for _updateEntities
    this._cartBuckets = new Map();
    this._mobBuckets = new Map();
    this._individualEntities = [];
    this._instancedIds = new Set();
    this._activeCartBuckets = new Set();
    this._activeMobBuckets = new Set();
    this._b36Nodes = new Set();
    this._animatedBlockNodes = new Set();
    this._invByPos = new Map();
    this._chunkBordersVisible = false;
    this._slimeChunkChecker = null;
    this._lastPatchChangedShadow = false;
    this._lastPointerPos = null;
    this._tickAlpha = 1.0;
    this._isPlaying = false;
    this._lastShadowUpdateMs = 0;
    this._shadowUpdatePending = false;
    this._posLookup = new Map();
    this._visibleBlocks = new Map();
    this._selfDirty = new Set();
    this._neighborDirty = new Set();
    this._toRebuild = new Set();
    this._activeEntityIds = new Set();
    this._worldBounds = {
      minX: Infinity,
      minY: Infinity,
      minZ: Infinity,
      maxX: -Infinity,
      maxY: -Infinity,
      maxZ: -Infinity,
      dirty: false,
    };
    this._ddaHits = [];
    this._lastSceneKey = '';
    this._lastBlocksDirty = false;
    this._getFallbackAllBlocks = null;
    this._hasSpinningEntities = false;
    this._usedNeighbor = false;
    this._boundIsSolidAt = (x, y, z) => this._isSolidAt(x, y, z);
    this._boundIsFullOpaqueAt = (x, y, z) => this._isFullOpaqueAt(x, y, z);

    this.lastBlocks = [];
    this.lastEntities = [];
    this.lastCausalEdges = [];
    this.diffHighlightSet = new Set();
    this.selectedPos = null;
    this._lastQuatKey = '';

    this.xray = {
      minX: -Infinity,
      maxX: Infinity,
      minY: -64,
      maxY: 256,
      minZ: -Infinity,
      maxZ: Infinity,
      solidOpacity: 1.0,
      containerOpacity: 1.0,
      redstoneOpacity: 1.0,
      showSignalLabels: false,
      ghostY: null,
      ghostOpacity: 0.25,
    };

    // Translucent 3-Axis CAD Cross-Section Slice Plane preview quad (shown while dragging slice slider)
    const slicePlaneGeo = new THREE.PlaneGeometry(1, 1);
    const slicePlaneMat = new THREE.MeshBasicMaterial({
      color: 0x38bdf8,
      transparent: true,
      opacity: 0.16,
      side: THREE.DoubleSide,
      depthWrite: false,
    });
    this.slicePlaneMesh = new THREE.Mesh(slicePlaneGeo, slicePlaneMat);
    this.slicePlaneMesh.renderOrder = 6;
    this.slicePlaneMesh.visible = false;
    const sliceBorderGeo = new THREE.EdgesGeometry(slicePlaneGeo);
    const sliceBorderMat = new THREE.LineBasicMaterial({ color: 0x7dd3fc, transparent: true, opacity: 0.72 });
    this.slicePlaneBorder = new THREE.LineSegments(sliceBorderGeo, sliceBorderMat);
    this.slicePlaneMesh.add(this.slicePlaneBorder);
    this.scene.add(this.slicePlaneMesh);
    this._lastEmptyTouchTap = null;

    this.keyframes = [];
    this.splineAnim = null;
    this.keysDown = new Set();
    this.raycaster = new THREE.Raycaster();
    this.pointerDownPos = null;
    this._activePointers = new Set();
    this._multiTouch = false;
    this._longPressTimer = 0;
    this._longPressTriggered = false;
    this._longPressOrigin = null;

    // Pre-allocated scratch math & rAF hover throttling state
    this._mouseVec2 = new THREE.Vector2();
    this._tmpVec3 = new THREE.Vector3();
    this._tmpVec3b = new THREE.Vector3();
    this._tmpVec3c = new THREE.Vector3();
    this._tmpMat4 = new THREE.Matrix4();
    this._tmpMat4b = new THREE.Matrix4();
    this._tmpMat4c = new THREE.Matrix4();
    this._tmpQuat = new THREE.Quaternion();
    this._tmpQuat2 = new THREE.Quaternion();
    this._tmpEuler = new THREE.Euler(0, 0, 0, 'YXZ');
    this._tmpEuler2 = new THREE.Euler(0, 0, 0, 'XYZ');
    this._tmpScale = new THREE.Vector3();
    this._canvasRect = null;
    this._pendingHoverEvent = null;
    this._hoverRafId = 0;

    // On-demand render loop state
    this._rafId = 0;
    this._needsRender = false;
    this._inUpdate = false;
    this._lastNow = performance.now();
    this._frames = 0;
    this._fpsTime = performance.now();
    this.fps = 60;

    this._initLoop();
    this.setEnvironment('dark');
    this._bindEvents();
    this.requestRender();
  }

  _ensureMinecraftEnv() {
    if (this.mcGrassFloor) return;
    // Real Minecraft 1.21.4 Superflat Grass World + Chunky 3D Voxel Clouds (lazily built on first `minecraft` env mode)
    const mcGrassGeo = new THREE.PlaneGeometry(1400, 1400);
    mcGrassGeo.rotateX(-Math.PI / 2);
    this._mcGrassEntry = this.textures.getTexture('grass_block_top');
    const mcGrassTex = new THREE.CanvasTexture(this._mcGrassEntry.canvas);
    mcGrassTex.wrapS = THREE.RepeatWrapping;
    mcGrassTex.wrapT = THREE.RepeatWrapping;
    mcGrassTex.repeat.set(1400, 1400);
    mcGrassTex.magFilter = THREE.NearestFilter;
    mcGrassTex.minFilter = THREE.NearestMipmapLinearFilter;
    mcGrassTex.colorSpace = THREE.SRGBColorSpace;
    mcGrassTex.needsUpdate = true;
    this._mcGrassTex = mcGrassTex;
    this.mcGrassFloor = new THREE.Mesh(
      mcGrassGeo,
      new THREE.MeshLambertMaterial({ map: mcGrassTex })
    );
    this.mcGrassFloor.receiveShadow = true;
    this.mcGrassFloor.position.set(...this._mcFloorPos);
    this.mcGrassFloor.visible = false;
    this.scene.add(this.mcGrassFloor);

    // Official Mojang Minecraft Fancy 3D Voxel Cloud Deck merged into 1 InstancedMesh (1 draw call!)
    const cloudMat = new THREE.MeshLambertMaterial({ color: 0xffffff, emissive: 0xe8f2ff, emissiveIntensity: 0.45 });
    const cloudLayout = [
      [-68, 22, -62, 28, 2.2, 12], [-22, 23, -72, 36, 2.2, 14], [28, 22, -64, 30, 2.2, 12],
      [78, 23, -58, 28, 2.2, 14], [-96, 24, -105, 36, 2.2, 16], [-38, 25, -112, 46, 2.2, 16],
      [22, 25, -108, 40, 2.2, 14], [84, 24, -100, 34, 2.2, 14], [-10, 21, -48, 20, 2.2, 10],
      [48, 22, -46, 22, 2.2, 10], [-52, 26, -148, 48, 2.2, 18], [32, 26, -145, 44, 2.2, 16],
    ];
    this.mcClouds = new THREE.InstancedMesh(this.geoCube, cloudMat, cloudLayout.length);
    const cPos = new THREE.Vector3();
    const cQuat = new THREE.Quaternion();
    const cScale = new THREE.Vector3();
    for (let i = 0; i < cloudLayout.length; i++) {
      const [cx, cy, cz, cw, ch, cd] = cloudLayout[i];
      cPos.set(cx, cy, cz);
      cScale.set(cw, ch, cd);
      this._tmpMat4.compose(cPos, cQuat, cScale);
      this.mcClouds.setMatrixAt(i, this._tmpMat4);
    }
    this.mcClouds.instanceMatrix.needsUpdate = true;
    this.mcClouds.frustumCulled = false;
    this.mcClouds.position.set(...this._mcCloudPos);
    this.mcClouds.visible = false;
    this.scene.add(this.mcClouds);
  }

  requestRender() {
    this._needsRender = true;
    if (typeof document !== 'undefined' && document.hidden) return;
    if (!this._rafId && this._loop) {
      this._lastNow = performance.now();
      this._rafId = requestAnimationFrame(this._loop);
    }
  }

  setHoverConfig({ tool, facing, showArrow } = {}) {
    if (tool !== undefined) this.hoverConfig.tool = tool;
    if (facing !== undefined) this.hoverConfig.facing = facing;
    if (showArrow !== undefined) this.hoverConfig.showArrow = showArrow;
    this._applyGhostArrowOrientation();
    if (this.hoverConfig.tool !== 'place') this.ghostGroup.visible = false;
    this.requestRender();
  }

  _applyGhostArrowOrientation() {
    const f = this.hoverConfig.facing || 'east';
    this.ghostArrow.visible = !!this.hoverConfig.showArrow;
    this.ghostArrow.rotation.set(0, 0, 0);
    if (f === 'up') this.ghostArrow.rotation.z = Math.PI / 2;
    else if (f === 'down') this.ghostArrow.rotation.z = -Math.PI / 2;
    else this.ghostArrow.rotation.y = DIR_YAW[f] ?? 0;
  }

  /** Return the horizontal cardinal direction the camera is currently looking toward (real Minecraft placement rule). */
  getHorizontalLookFacing() {
    this.camera.getWorldDirection(this._tmpVec3);
    if (Math.abs(this._tmpVec3.x) >= Math.abs(this._tmpVec3.z)) return this._tmpVec3.x >= 0 ? 'east' : 'west';
    return this._tmpVec3.z >= 0 ? 'south' : 'north';
  }

  setEnvironment(mode = 'dark') {
    this.envMode = mode;
    const isMc = mode === 'minecraft';
    const isMatte = mode === 'matte';
    if (isMc) this._ensureMinecraftEnv();
    if (this.mcGrassFloor) this.mcGrassFloor.visible = isMc;
    if (this.mcClouds) this.mcClouds.visible = isMc;
    this.grid.visible = !isMc && !isMatte;
    if (this.shadowFloor) this.shadowFloor.visible = !isMatte && !isMc;
    if (isMatte) {
      // Pixel-perfect transparent 3D foreground alpha-matte pass from the exact same camera!
      this.scene.background = null;
      this.scene.fog = null;
      this.renderer.setClearColor(0x000000, 0);
      this.hemiLight.color.setHex(0xe8f3ff);
      this.hemiLight.groundColor.setHex(0x9aa896);
      this.hemiLight.intensity = 1.15;
      this.sunLight.color.setHex(0xfff6dc);
      this.sunLight.intensity = 1.12;
      this.fillLight.color.setHex(0xa8ccff);
      this.fillLight.intensity = 0.28;
      this.renderer.shadowMap.needsUpdate = true;
      this.requestRender();
      return;
    }
    this.renderer.setClearColor(0x000000, 1);
    if (isMc) {
      if (this._mcGrassTex) this._mcGrassTex.needsUpdate = true;
      // Authentic Minecraft Java 1.21.4 Superflat Plains daylight sky, crisp pixelated grass, chunky voxel clouds!
      this.scene.background = new THREE.Color(0x78a7ff);
      this.scene.fog = new THREE.Fog(0xaed0ff, 110, 340);
      this.hemiLight.color.setHex(0xe8f3ff);
      this.hemiLight.groundColor.setHex(0x9aa896);
      this.hemiLight.intensity = 1.15;
      this.sunLight.color.setHex(0xfff6dc);
      this.sunLight.intensity = 1.12;
      this.fillLight.color.setHex(0xa8ccff);
      this.fillLight.intensity = 0.28;
      this.shadowFloor.material.opacity = 0.24;
      this.hoverBox.material.color.setHex(0x1f2430);
    } else if (mode === 'daylight') {
      this.scene.background = new THREE.Color(0xc8e0f6);
      this.scene.fog = new THREE.Fog(0xc8e0f6, 48, 145);
      this.hemiLight.color.setHex(0xffffff);
      this.hemiLight.groundColor.setHex(0xa2b4c8);
      this.hemiLight.intensity = 1.14;
      this.sunLight.color.setHex(0xfff5de);
      this.sunLight.intensity = 1.10;
      this.fillLight.intensity = 0.22;
      this.shadowFloor.material.opacity = 0.22;
      this.grid.material.uniforms.uMinorColor.value.setHex(0x9ab4cc);
      this.grid.material.uniforms.uMajorColor.value.setHex(0x7292b0);
      this.grid.material.uniforms.uOpacity.value = 0.68;
      this.hoverBox.material.color.setHex(0x1f2430);
    } else if (mode === 'studio') {
      this.scene.background = new THREE.Color(0x1c1f26);
      this.scene.fog = new THREE.Fog(0x1c1f26, 48, 145);
      this.hemiLight.color.setHex(0xf0f4ff);
      this.hemiLight.groundColor.setHex(0x828b9c);
      this.hemiLight.intensity = 1.12;
      this.sunLight.color.setHex(0xfffaf0);
      this.sunLight.intensity = 1.08;
      this.fillLight.intensity = 0.38;
      this.shadowFloor.material.opacity = 0.26;
      this.grid.material.uniforms.uMinorColor.value.setHex(0x2f3440);
      this.grid.material.uniforms.uMajorColor.value.setHex(0x474f60);
      this.grid.material.uniforms.uOpacity.value = 0.82;
      this.hoverBox.material.color.setHex(0xe4e7ec);
    } else {
      this.scene.background = new THREE.Color(0x0c0d10);
      this.scene.fog = new THREE.Fog(0x0c0d10, 44, 130);
      this.hemiLight.color.setHex(0xeef4ff);
      this.hemiLight.groundColor.setHex(0x8590a5);
      this.hemiLight.intensity = 1.18;
      this.sunLight.color.setHex(0xfff8ee);
      this.sunLight.intensity = 1.15;
      this.fillLight.intensity = 0.50;
      this.shadowFloor.material.opacity = 0.30;
      this.grid.material.uniforms.uMinorColor.value.setHex(0x2a2f3b);
      this.grid.material.uniforms.uMajorColor.value.setHex(0x41485a);
      this.grid.material.uniforms.uOpacity.value = 0.95;
      this.hoverBox.material.color.setHex(0xe4e7ec);
    }
    this.renderer.shadowMap.needsUpdate = true;
    this.requestRender();
  }

  snapView(axis) {
    const tgt = this.controls.target.clone();
    const dist = Math.max(7, this.camera.position.distanceTo(tgt));
    const offsets = {
      east: [dist, 0.01, 0],
      west: [-dist, 0.01, 0],
      south: [0, 0.01, dist],
      north: [0, 0.01, -dist],
      top: [0.01, dist, 0.01],
      bottom: [0.01, -dist, 0.01],
      iso: [dist * 0.62, dist * 0.56, dist * 0.72],
    };
    const off = offsets[axis] || offsets.iso;
    this.camera.position.set(tgt.x + off[0], tgt.y + off[1], tgt.z + off[2]);
    this.controls.update();
    this.requestRender();
  }

  _bindEvents() {
    window.addEventListener('resize', () => this.resize());
    // The browser may drop the WebGL context (GPU restart, driver reset, laptop GPU switch). Three rebuilds its GL state,
    // but this render loop is on demand, so without a new request the viewport would stay black until the next click.
    this.canvas.addEventListener('webglcontextrestored', () => {
      this.renderer.shadowMap.needsUpdate = true;
      this.requestRender();
    });
    if (typeof ResizeObserver !== 'undefined') {
      const target = this.canvas.parentElement || this.canvas;
      this._resizeObserver = new ResizeObserver(() => {
        this._canvasRect = this.canvas.getBoundingClientRect();
      });
      this._resizeObserver.observe(target);
    }
    window.addEventListener('keydown', (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;
      if (document.querySelector(':popover-open, dialog[open]')) return;
      this.keysDown.add(e.code);
      if (FLY_KEYS.has(e.code)) this.requestRender();
    });
    window.addEventListener('keyup', (e) => this.keysDown.delete(e.code));
    const cancelLongPress = () => {
      if (this._longPressTimer) {
        clearTimeout(this._longPressTimer);
        this._longPressTimer = 0;
      }
      this._longPressOrigin = null;
    };
    const resetTouchPointers = () => {
      cancelLongPress();
      this._longPressTriggered = false;
      this._activePointers.clear();
      this._multiTouch = false;
      this.pointerDownPos = null;
    };
    window.addEventListener('blur', () => {
      this.keysDown.clear();
      resetTouchPointers();
    });
    window.addEventListener('pointerup', (e) => {
      if (e.target !== this.canvas) {
        this._activePointers.delete(e.pointerId);
        if (this._multiTouch) this.lastMultiTouchEndMs = performance.now();
        if (this._activePointers.size === 0) {
          this._multiTouch = false;
          this.pointerDownPos = null;
        }
      }
    });
    window.addEventListener('pointercancel', (e) => {
      this._activePointers.delete(e.pointerId);
      if (this._multiTouch) this.lastMultiTouchEndMs = performance.now();
      if (this._activePointers.size === 0) this._multiTouch = false;
      this.pointerDownPos = null;
    });
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) {
        this.keysDown.clear();
        resetTouchPointers();
        if (this._rafId) { cancelAnimationFrame(this._rafId); this._rafId = 0; }
      } else {
        this.requestRender();
      }
    });

    this.canvas.addEventListener('pointerdown', (e) => {
      if (e.isPrimary && (e.buttons === 0 || this._activePointers.size > 0)) {
        // A fresh primary pointerdown cannot legitimately coexist with abandoned older pointers
        this._activePointers.clear();
        this._multiTouch = false;
      }
      this._activePointers.add(e.pointerId);
      if (this._activePointers.size > 1) {
        cancelLongPress();
        this._multiTouch = true;
        this.lastMultiTouchEndMs = performance.now();
        this.pointerDownPos = null;
        return;
      }
      this._multiTouch = false;
      this._longPressTriggered = false;
      if (e.pointerType === 'touch' && (performance.now() - this.lastMultiTouchEndMs) < 280) {
        this.pointerDownPos = null;
        return;
      }
      this.pointerDownPos = { x: e.clientX, y: e.clientY, button: e.button, pointerType: e.pointerType };
      if (e.pointerType === 'touch') {
        cancelLongPress();
        const origin = { clientX: e.clientX, clientY: e.clientY };
        this._longPressOrigin = origin;
        this._longPressTimer = setTimeout(() => {
          this._longPressTimer = 0;
          if (this._multiTouch || !this._longPressOrigin || (performance.now() - this.lastMultiTouchEndMs) < 280) return;
          this._longPressTriggered = true;
          this.pointerDownPos = null;
          try { navigator.vibrate?.(15); } catch {}
          this._handleLongPress(this._longPressOrigin);
          this._longPressOrigin = null;
        }, 450);
      }
      if (e.button === 1) e.preventDefault();
    });
    this.canvas.addEventListener('pointermove', (e) => {
      if (e.isPrimary && e.buttons === 0 && this._activePointers.size > 0) {
        this._activePointers.clear();
        this._multiTouch = false;
      }
      if (e.pointerType === 'touch') {
        if (this._longPressOrigin && Math.hypot(e.clientX - this._longPressOrigin.clientX, e.clientY - this._longPressOrigin.clientY) > 10) {
          cancelLongPress();
        }
        return;
      }
      if (e.buttons !== 0) {
        this._pendingHoverEvent = null;
        if (this.hoverBox.visible || this.ghostGroup.visible) {
          this.hoverBox.visible = false;
          this.ghostGroup.visible = false;
          this.requestRender();
        }
        return;
      }
      this._lastPointerPos = { clientX: e.clientX, clientY: e.clientY };
      this._pendingHoverEvent = { clientX: e.clientX, clientY: e.clientY };
      if (!this._hoverRafId) {
        this._hoverRafId = requestAnimationFrame(() => {
          this._hoverRafId = 0;
          const ev = this._pendingHoverEvent;
          this._pendingHoverEvent = null;
          if (ev) this._updateHover(ev);
        });
      }
    });
    this.canvas.addEventListener('pointerleave', () => {
      this._pendingHoverEvent = null;
      this._lastPointerPos = null;
      if (this.hoverBox.visible || this.ghostGroup.visible) {
        this.hoverBox.visible = false;
        this.ghostGroup.visible = false;
        this.requestRender();
      }
    });
    this.canvas.addEventListener('pointercancel', (e) => {
      cancelLongPress();
      this._longPressTriggered = false;
      this._activePointers.delete(e.pointerId);
      if (this._multiTouch) this.lastMultiTouchEndMs = performance.now();
      if (this._activePointers.size === 0) this._multiTouch = false;
      this.pointerDownPos = null;
    });
    this.canvas.addEventListener('pointerup', (e) => {
      cancelLongPress();
      this._activePointers.delete(e.pointerId);
      const wasMulti = this._multiTouch;
      if (wasMulti) this.lastMultiTouchEndMs = performance.now();
      if (this._activePointers.size === 0) this._multiTouch = false;
      if (this._longPressTriggered) {
        this._longPressTriggered = false;
        this.pointerDownPos = null;
        return;
      }
      if (wasMulti || !this.pointerDownPos) {
        this.pointerDownPos = null;
        return;
      }
      const dx = e.clientX - this.pointerDownPos.x;
      const dy = e.clientY - this.pointerDownPos.y;
      const btn = this.pointerDownPos.button;
      const isTouch = this.pointerDownPos.pointerType === 'touch' || e.pointerType === 'touch';
      const slop = isTouch ? 12 : 6;
      this.pointerDownPos = null;
      if (isTouch && (performance.now() - this.lastMultiTouchEndMs) < 280) return;
      if (Math.hypot(dx, dy) > slop) return;
      if (btn === 0) {
        if (e.altKey) {
          this._handlePickBlock(e);
        } else {
          const hitHandled = this._handleClick(e);
          if (isTouch && !hitHandled) {
            const nowMs = performance.now();
            const prevTap = this._lastEmptyTouchTap;
            if (prevTap && (nowMs - prevTap.t) < 280 && Math.hypot(e.clientX - prevTap.x, e.clientY - prevTap.y) < 18) {
              this._lastEmptyTouchTap = null;
              this.frameCircuit(this.lastBlocks);
            } else {
              this._lastEmptyTouchTap = { x: e.clientX, y: e.clientY, t: nowMs };
            }
          } else if (isTouch) {
            this._lastEmptyTouchTap = null;
          }
        }
      } else if (btn === 1) {
        this._handlePickBlock(e);
      }
    });
  }

  resize() {
    const parent = this.canvas.parentElement;
    if (!parent) return;
    const w = Math.max(100, parent.clientWidth);
    const h = Math.max(100, parent.clientHeight);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(w, h, false);
    this._canvasRect = this.canvas.getBoundingClientRect();
    this.requestRender();
  }

  getRenderStats() {
    const r = this.renderer?.info?.render;
    const m = this.renderer?.info?.memory;
    return {
      calls: r ? (r.calls | 0) : 0,
      triangles: r ? (r.triangles | 0) : 0,
      geometries: m ? (m.geometries | 0) : 0,
      textures: m ? (m.textures | 0) : 0,
      fps: this.fps || 0,
      dpr: this._currentDpr || 1,
    };
  }

  _raycastPointer(event, refreshRect = false) {
    if (refreshRect || !this._canvasRect || !this._canvasRect.width || !this._canvasRect.height) {
      this._canvasRect = this.canvas.getBoundingClientRect();
    }
    const rect = this._canvasRect;
    if (!rect || !rect.width || !rect.height) return null;
    this._mouseVec2.set(
      ((event.clientX - rect.left) / rect.width) * 2 - 1,
      -((event.clientY - rect.top) / rect.height) * 2 + 1
    );
    this.raycaster.setFromCamera(this._mouseVec2, this.camera);

    // Amanatides-Woo 3D Voxel DDA picking over world AABB clipped to active 3-axis X-ray X/Y/Z bounds
    if (this._blockMeshes.size > 0) {
      const wb = this._ensureWorldBounds();
      const bMinX = Math.max(wb.minX, this.xray.minX);
      const bMaxX = Math.min(wb.maxX, this.xray.maxX);
      const bMinY = Math.max(wb.minY, this.xray.minY);
      const bMaxY = Math.min(wb.maxY, this.xray.maxY);
      const bMinZ = Math.max(wb.minZ, this.xray.minZ);
      const bMaxZ = Math.min(wb.maxZ, this.xray.maxZ);

      if (bMinX <= bMaxX && bMinY <= bMaxY && bMinZ <= bMaxZ) {
        const ray = this.raycaster.ray;
        const ox = ray.origin.x, oy = ray.origin.y, oz = ray.origin.z;
        const dx = ray.direction.x, dy = ray.direction.y, dz = ray.direction.z;

        const boxMinX = bMinX, boxMaxX = bMaxX + 1;
        const boxMinY = bMinY, boxMaxY = bMaxY + 1;
        const boxMinZ = bMinZ, boxMaxZ = bMaxZ + 1;

        let tmin = 0;
        let tmax = Infinity;
        let entryAxis = -1;

        if (Math.abs(dx) < 1e-12) {
          if (ox < boxMinX || ox > boxMaxX) tmin = Infinity;
        } else {
          const inv = 1 / dx;
          let t1 = (boxMinX - ox) * inv;
          let t2 = (boxMaxX - ox) * inv;
          if (t1 > t2) { const tmp = t1; t1 = t2; t2 = tmp; }
          if (t1 > tmin) { tmin = t1; entryAxis = 0; }
          if (t2 < tmax) tmax = t2;
        }
        if (tmin < tmax) {
          if (Math.abs(dy) < 1e-12) {
            if (oy < boxMinY || oy > boxMaxY) tmin = Infinity;
          } else {
            const inv = 1 / dy;
            let t1 = (boxMinY - oy) * inv;
            let t2 = (boxMaxY - oy) * inv;
            if (t1 > t2) { const tmp = t1; t1 = t2; t2 = tmp; }
            if (t1 > tmin) { tmin = t1; entryAxis = 1; }
            if (t2 < tmax) tmax = t2;
          }
        }
        if (tmin < tmax) {
          if (Math.abs(dz) < 1e-12) {
            if (oz < boxMinZ || oz > boxMaxZ) tmin = Infinity;
          } else {
            const inv = 1 / dz;
            let t1 = (boxMinZ - oz) * inv;
            let t2 = (boxMaxZ - oz) * inv;
            if (t1 > t2) { const tmp = t1; t1 = t2; t2 = tmp; }
            if (t1 > tmin) { tmin = t1; entryAxis = 2; }
            if (t2 < tmax) tmax = t2;
          }
        }

        if (tmin < tmax) {
          const tStart = entryAxis >= 0 ? Math.min(tmin + 1e-5, (tmin + tmax) * 0.5) : 0;
          let ix = Math.max(bMinX, Math.min(bMaxX, Math.floor(ox + dx * tStart)));
          let iy = Math.max(bMinY, Math.min(bMaxY, Math.floor(oy + dy * tStart)));
          let iz = Math.max(bMinZ, Math.min(bMaxZ, Math.floor(oz + dz * tStart)));

          const stepX = dx > 0 ? 1 : (dx < 0 ? -1 : 0);
          const stepY = dy > 0 ? 1 : (dy < 0 ? -1 : 0);
          const stepZ = dz > 0 ? 1 : (dz < 0 ? -1 : 0);

          const tDeltaX = stepX !== 0 ? Math.abs(1 / dx) : Infinity;
          const tDeltaY = stepY !== 0 ? Math.abs(1 / dy) : Infinity;
          const tDeltaZ = stepZ !== 0 ? Math.abs(1 / dz) : Infinity;

          let tMaxX = stepX > 0 ? ((ix + 1) - ox) / dx : (stepX < 0 ? (ix - ox) / dx : Infinity);
          let tMaxY = stepY > 0 ? ((iy + 1) - oy) / dy : (stepY < 0 ? (iy - oy) / dy : Infinity);
          let tMaxZ = stepZ > 0 ? ((iz + 1) - oz) / dz : (stepZ < 0 ? (iz - oz) / dz : Infinity);

          let lastAxis = entryAxis;
          const maxSteps = (bMaxX - bMinX + 1) + (bMaxY - bMinY + 1) + (bMaxZ - bMinZ + 1) + 4;
          for (let step = 0; step < maxSteps; step++) {
            if (ix < bMinX || ix > bMaxX || iy < bMinY || iy > bMaxY || iz < bMinZ || iz > bMaxZ) break;
            const entry = this._blockMeshes.get(posKey(ix, iy, iz));
            if (entry && (entry.node || entry.batched || entry.instanced)) {
              if (entry.isFullCube && lastAxis >= 0) {
                const blk = entry.node ? entry.node.userData?.block : entry.block;
                if (blk) {
                  const nx = lastAxis === 0 ? -stepX : 0;
                  const ny = lastAxis === 1 ? -stepY : 0;
                  const nz = lastAxis === 2 ? -stepZ : 0;
                  return {
                    hitBlock: true,
                    blk,
                    normal: [nx, ny, nz],
                    adjacentPos: [blk.pos[0] + nx, blk.pos[1] + ny, blk.pos[2] + nz],
                  };
                }
              } else if ((entry.batched || entry.instanced) && entry.block) {
                const blk = entry.block;
                if (entry.pickBoxes && entry.pickBoxes.length) {
                  const hitBox = intersectRayLocalAABBs(ox - ix, oy - iy, oz - iz, dx, dy, dz, entry.pickBoxes);
                  if (hitBox) {
                    const [nx, ny, nz] = hitBox.normal;
                    return {
                      hitBlock: true,
                      blk,
                      normal: [nx, ny, nz],
                      adjacentPos: [blk.pos[0] + nx, blk.pos[1] + ny, blk.pos[2] + nz],
                    };
                  }
                  // Ray passed through empty air in this voxel (e.g. above carpet/slab) -> continue DDA!
                } else {
                  const nx = lastAxis === 0 ? -stepX : 0;
                  const ny = lastAxis === 1 ? -stepY : (lastAxis < 0 ? 1 : 0);
                  const nz = lastAxis === 2 ? -stepZ : 0;
                  return {
                    hitBlock: true,
                    blk,
                    normal: [nx, ny, nz],
                    adjacentPos: [blk.pos[0] + nx, blk.pos[1] + ny, blk.pos[2] + nz],
                  };
                }
              } else if (entry.node) {
                entry.node.updateMatrixWorld();
                this._ddaHits.length = 0;
                this.raycaster.intersectObject(entry.node, true, this._ddaHits);
                if (this._ddaHits.length) {
                  let hit = null;
                  for (let hi = 0; hi < this._ddaHits.length; hi++) {
                    const cand = this._ddaHits[hi];
                    if (cand.object && cand.object.isMesh) { hit = cand; break; }
                  }
                  if (!hit) hit = this._ddaHits[0];
                  let obj = hit.object;
                  while (obj && !obj.userData?.block) obj = obj.parent;
                  if (obj && obj.userData?.block) {
                    const blk = obj.userData.block;
                    let nx = 0, ny = 1, nz = 0;
                    if (hit.face?.normal) {
                      this._tmpVec3.copy(hit.face.normal).transformDirection(hit.object.matrixWorld);
                      nx = Math.round(this._tmpVec3.x);
                      ny = Math.round(this._tmpVec3.y);
                      nz = Math.round(this._tmpVec3.z);
                    }
                    return {
                      hitBlock: true,
                      blk,
                      normal: [nx, ny, nz],
                      adjacentPos: [blk.pos[0] + nx, blk.pos[1] + ny, blk.pos[2] + nz],
                    };
                  }
                }
              }
            }
            if (tMaxX < tMaxY) {
              if (tMaxX < tMaxZ) {
                ix += stepX;
                tMaxX += tDeltaX;
                lastAxis = 0;
              } else {
                iz += stepZ;
                tMaxZ += tDeltaZ;
                lastAxis = 2;
              }
            } else if (tMaxY < tMaxZ) {
              iy += stepY;
              tMaxY += tDeltaY;
              lastAxis = 1;
            } else {
              iz += stepZ;
              tMaxZ += tDeltaZ;
              lastAxis = 2;
            }
          }
        }
      }
    }

    // Fallback to ground floor grid cell (for empty canvas or building outward on y=floorY)
    if (this.raycaster.ray.intersectPlane(this.floorPlane, this._tmpVec3)) {
      if (Math.abs(this._tmpVec3.x) <= 64 && Math.abs(this._tmpVec3.z) <= 64) {
        return {
          hitBlock: false,
          blk: null,
          normal: [0, 1, 0],
          adjacentPos: [Math.floor(this._tmpVec3.x), this.floorY, Math.floor(this._tmpVec3.z)],
        };
      }
    }
    return null;
  }

  resolveEntityFromHit(hit) {
    if (!hit || !hit.object) return null;
    if (hit.object.isInstancedMesh && hit.instanceId !== undefined && Array.isArray(hit.object.userData?.entityList)) {
      return hit.object.userData.entityList[hit.instanceId] || null;
    }
    if (hit.faceIndex !== undefined && Array.isArray(hit.object.userData?.faceEntitySpans)) {
      const spans = hit.object.userData.faceEntitySpans;
      const fi = hit.faceIndex;
      for (let i = 0; i < spans.length; i++) {
        if (fi < spans[i].triEnd) {
          return { entity: spans[i].entity, entityIndex: spans[i].entityIndex, eid: spans[i].eid };
        }
      }
    }
    let obj = hit.object;
    while (obj) {
      if (obj.userData?.entity) {
        return {
          entity: obj.userData.entity,
          entityIndex: obj.userData.entityIndex,
          eid: obj.userData.eid,
        };
      }
      obj = obj.parent;
    }
    return null;
  }

  pickEntityAt(event) {
    if (!this.entityGroup || !this.entityGroup.children.length) return null;
    if (!this._canvasRect || !this._canvasRect.width || !this._canvasRect.height) {
      this._canvasRect = this.canvas.getBoundingClientRect();
    }
    const rect = this._canvasRect;
    if (!rect || !rect.width || !rect.height) return null;
    this._mouseVec2.set(
      ((event.clientX - rect.left) / rect.width) * 2 - 1,
      -((event.clientY - rect.top) / rect.height) * 2 + 1
    );
    this.raycaster.setFromCamera(this._mouseVec2, this.camera);
    const hits = this.raycaster.intersectObjects(this.entityGroup.children, true);
    for (let i = 0; i < hits.length; i++) {
      const resolved = this.resolveEntityFromHit(hits[i]);
      if (resolved) return { ...resolved, distance: hits[i].distance, point: hits[i].point };
    }
    return null;
  }

  _updateHover(event) {
    const prevHoverVis = this.hoverBox.visible;
    const prevGhostVis = this.ghostGroup.visible;
    const prevHx = this.hoverBox.position.x, prevHy = this.hoverBox.position.y, prevHz = this.hoverBox.position.z;
    const prevGx = this.ghostGroup.position.x, prevGy = this.ghostGroup.position.y, prevGz = this.ghostGroup.position.z;

    const hit = this._raycastPointer(event, false);
    if (!hit) {
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;
    } else if (this.hoverConfig.tool === 'place') {
      this.hoverBox.visible = false;
      const [ax, ay, az] = hit.adjacentPos;
      this.ghostGroup.position.set(ax + 0.5, ay + 0.5, az + 0.5);
      this._applyGhostArrowOrientation();
      this.ghostGroup.visible = true;
    } else if (hit.hitBlock) {
      this.ghostGroup.visible = false;
      const [bx, by, bz] = hit.blk.pos;
      this.hoverBox.position.set(bx + 0.5, by + 0.5, bz + 0.5);
      this.hoverBox.visible = true;
    } else if (this.hoverConfig.tool === 'select' || this.hoverConfig.tool === 'measure') {
      this.ghostGroup.visible = false;
      const [ax, ay, az] = hit.adjacentPos;
      this.hoverBox.position.set(ax + 0.5, ay + 0.5, az + 0.5);
      this.hoverBox.visible = true;
    } else {
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;
    }

    if (
      this.hoverBox.visible !== prevHoverVis ||
      this.ghostGroup.visible !== prevGhostVis ||
      (this.hoverBox.visible && (this.hoverBox.position.x !== prevHx || this.hoverBox.position.y !== prevHy || this.hoverBox.position.z !== prevHz)) ||
      (this.ghostGroup.visible && (this.ghostGroup.position.x !== prevGx || this.ghostGroup.position.y !== prevGy || this.ghostGroup.position.z !== prevGz))
    ) {
      this.requestRender();
    }
  }

  _handleClick(event) {
    const hit = this._raycastPointer(event, true);
    if (!hit) return false;
    if (hit.hitBlock) {
      this.setSelectedPos(hit.blk.pos);
      if (this.callbacks.onBlockClick) {
        this.callbacks.onBlockClick(hit.blk, hit.adjacentPos, hit.normal);
      }
      return true;
    } else if ((this.hoverConfig.tool === 'place' || this.hoverConfig.tool === 'measure' || this.hoverConfig.tool === 'select') && this.callbacks.onFloorPlace) {
      this.callbacks.onFloorPlace(hit.adjacentPos, hit.normal);
      return true;
    }
    return false;
  }

  _handleLongPress(event) {
    const hit = this._raycastPointer(event, true);
    if (!hit?.hitBlock) return false;
    this.setSelectedPos(hit.blk.pos);
    if (this.callbacks.onLongPress) {
      this.callbacks.onLongPress(hit.blk);
      return true;
    }
    if (this.callbacks.onPickBlock) {
      this.callbacks.onPickBlock(hit.blk);
      return true;
    }
    return false;
  }

  _handlePickBlock(event) {
    const hit = this._raycastPointer(event, true);
    if (hit?.hitBlock && this.callbacks.onPickBlock) {
      this.callbacks.onPickBlock(hit.blk);
      return true;
    }
    return false;
  }

  pickHoveredBlock() {
    if (!this._lastPointerPos) return false;
    return this._handlePickBlock(this._lastPointerPos);
  }

  setSelectedPos(pos) {
    this.selectedPos = pos ? [...pos] : null;
    if (pos) {
      this.selectionBox.position.set(pos[0] + 0.5, pos[1] + 0.5, pos[2] + 0.5);
      this.selectionBox.visible = true;
    } else {
      this.selectionBox.visible = false;
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;
    }
    this.requestRender();
  }

  focusBlock(pos) {
    if (!pos) return;
    this.setSelectedPos(pos);
    this.controls.target.set(pos[0] + 0.5, pos[1] + 0.5, pos[2] + 0.5);
    this.controls.update();
    this.requestRender();
  }

  focusPoint(pos) {
    if (!pos) return;
    this.controls.target.set(pos[0], pos[1], pos[2]);
    this.controls.update();
    this.requestRender();
  }

  frameCircuit(blocks) {
    if (!blocks || !blocks.length) {
      this.floorY = 0;
      this.floorPlane.constant = 0;
      this.grid.position.set(0, -0.004, 0);
      this.shadowFloor.position.set(0, -0.002, 0);
      this._mcFloorPos = [0, -0.005, 0];
      this._mcCloudPos = [0, 0, 0];
      if (this.mcGrassFloor) this.mcGrassFloor.position.set(0, -0.005, 0);
      if (this.mcClouds) this.mcClouds.position.set(0, 0, 0);
      this.controls.target.set(3, 0.5, 3);
      this.camera.position.set(10, 8, 11);
      this.controls.update();
      this.renderer.shadowMap.needsUpdate = true;
      this.requestRender();
      return;
    }
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
    for (const b of blocks) {
      minX = Math.min(minX, b.pos[0]); maxX = Math.max(maxX, b.pos[0]);
      minY = Math.min(minY, b.pos[1]); maxY = Math.max(maxY, b.pos[1]);
      minZ = Math.min(minZ, b.pos[2]); maxZ = Math.max(maxZ, b.pos[2]);
    }
    const cx = (minX + maxX) / 2 + 0.5;
    const cy = (minY + maxY) / 2 + 0.5;
    const cz = (minZ + maxZ) / 2 + 0.5;
    const span = Math.max(maxX - minX + 1, maxY - minY + 1, maxZ - minZ + 1, 5);
    this.controls.target.set(cx, cy, cz);
    this.camera.position.set(cx + span * 0.78, cy + span * 0.64 + 1.6, cz + span * 0.94);
    this.controls.update();

    this.floorY = minY;
    this.floorPlane.constant = -minY;
    this.grid.position.set(Math.floor(cx), minY - 0.004, Math.floor(cz));
    this.shadowFloor.position.set(cx, minY - 0.002, cz);
    this._mcFloorPos = [Math.floor(cx), minY - 0.005, Math.floor(cz)];
    this._mcCloudPos = [cx, minY, cz];
    if (this.mcGrassFloor) this.mcGrassFloor.position.set(...this._mcFloorPos);
    if (this.mcClouds) this.mcClouds.position.set(...this._mcCloudPos);

    const pad = Math.max(18, span * 1.4);
    this.sunLight.position.set(cx + pad * 0.7, cy + pad * 1.2, cz + pad * 0.55);
    this.sunLight.target.position.set(cx, cy, cz);
    this.sunLight.shadow.camera.left = -pad;
    this.sunLight.shadow.camera.right = pad;
    this.sunLight.shadow.camera.top = pad;
    this.sunLight.shadow.camera.bottom = -pad;
    this.sunLight.shadow.camera.far = Math.max(120, pad * 3.5);
    this.sunLight.shadow.camera.updateProjectionMatrix();
    this.sunLight.target.updateMatrixWorld();
    this.renderer.shadowMap.needsUpdate = true;
    this.requestRender();
  }

  /**
   * Flat-CAD 4-corner isometric + orthographic-style camera snap presets (`ne`, `nw`, `sw`, `se`, `top`, `front`).
   */
  setCameraPreset(preset = 'se') {
    const key = String(preset || 'se').toLowerCase();
    let cx = this.controls.target.x;
    let cy = this.controls.target.y;
    let cz = this.controls.target.z;
    let span = 8;
    const blocks = this.lastBlocks || [];
    if (blocks.length > 0) {
      let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
      for (let i = 0; i < blocks.length; i++) {
        const p = blocks[i].pos;
        if (!p) continue;
        if (p[0] < minX) minX = p[0]; if (p[0] > maxX) maxX = p[0];
        if (p[1] < minY) minY = p[1]; if (p[1] > maxY) maxY = p[1];
        if (p[2] < minZ) minZ = p[2]; if (p[2] > maxZ) maxZ = p[2];
      }
      if (Number.isFinite(minX)) {
        cx = (minX + maxX) / 2 + 0.5;
        cy = (minY + maxY) / 2 + 0.5;
        cz = (minZ + maxZ) / 2 + 0.5;
        span = Math.max(maxX - minX + 1, maxY - minY + 1, maxZ - minZ + 1, 5);
      }
    }
    const presets = {
      ne:    [ 0.84, 0.68, -0.84],
      nw:    [-0.84, 0.68, -0.84],
      sw:    [-0.84, 0.68,  0.84],
      se:    [ 0.84, 0.68,  0.84],
      iso:   [ 0.84, 0.68,  0.84],
      top:   [ 0.00, 1.55,  0.02],
      front: [ 0.00, 0.22,  1.38],
    };
    const dir = presets[key] || presets.se;
    this.controls.target.set(cx, cy, cz);
    this.camera.position.set(cx + dir[0] * span, cy + dir[1] * span + (key === 'top' ? 1.5 : 1.0), cz + dir[2] * span);
    this.controls.update();
    this.requestRender();
    return { preset: key in presets ? key : 'se', pos: this.camera.position.toArray(), target: this.controls.target.toArray() };
  }

  getCameraState() {
    return {
      pos: this.camera.position.toArray().map((n) => Number(n.toFixed(3))),
      target: this.controls.target.toArray().map((n) => Number(n.toFixed(3))),
    };
  }

  setCameraState(camState) {
    if (!camState || !Array.isArray(camState.pos) || !Array.isArray(camState.target)) return false;
    this.camera.position.set(Number(camState.pos[0]) || 0, Number(camState.pos[1]) || 0, Number(camState.pos[2]) || 0);
    this.controls.target.set(Number(camState.target[0]) || 0, Number(camState.target[1]) || 0, Number(camState.target[2]) || 0);
    this.controls.update();
    this.requestRender();
    return true;
  }

  setXray(opts) {
    Object.assign(this.xray, opts);
    if (this._lastBlocksDirty) {
      this.lastBlocks = typeof this._getFallbackAllBlocks === 'function'
        ? this._getFallbackAllBlocks()
        : Array.from(this._posLookup.values());
      this._lastBlocksDirty = false;
    }
    this.updateScene(this.lastBlocks, this.lastEntities);
    if (this._lastDiffPayload) {
      this.setSchematicDiffOverlay(this._lastDiffPayload);
    }
    if (this._lastHeatmapPayload) {
      this.setHeatmapOverlay(this._lastHeatmapPayload.entries, this._lastHeatmapPayload.options);
    }
  }

  setSlicePlanePreview({ axis = 'y', value = 0, visible = false, flip = false } = {}) {
    if (!this.slicePlaneMesh) return;
    if (!visible) {
      if (this.slicePlaneMesh.visible) {
        this.slicePlaneMesh.visible = false;
        this.requestRender();
      }
      return;
    }
    const blocks = this.lastBlocks || [];
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity, minZ = Infinity, maxZ = -Infinity;
    for (let i = 0; i < blocks.length; i++) {
      const p = blocks[i]?.pos;
      if (!p) continue;
      if (p[0] < minX) minX = p[0];
      if (p[0] > maxX) maxX = p[0];
      if (p[1] < minY) minY = p[1];
      if (p[1] > maxY) maxY = p[1];
      if (p[2] < minZ) minZ = p[2];
      if (p[2] > maxZ) maxZ = p[2];
    }
    if (!Number.isFinite(minX)) {
      minX = 0; maxX = 8; minY = 0; maxY = 4; minZ = 0; maxZ = 8;
    }
    const pad = 1.0;
    const spanX = Math.max(2, maxX - minX + 1 + pad * 2);
    const spanY = Math.max(2, maxY - minY + 1 + pad * 2);
    const spanZ = Math.max(2, maxZ - minZ + 1 + pad * 2);
    const cx = (minX + maxX + 1) * 0.5;
    const cy = (minY + maxY + 1) * 0.5;
    const cz = (minZ + maxZ + 1) * 0.5;
    const planeCoord = flip ? value : (value + 1);
    const ax = String(axis || 'y').toLowerCase();
    const colorMap = { x: 0xf87171, y: 0x4ade80, z: 0x60a5fa };
    const colHex = colorMap[ax] || 0x38bdf8;
    this.slicePlaneMesh.material.color.setHex(colHex);
    this.slicePlaneBorder.material.color.setHex(colHex);
    if (ax === 'x') {
      this.slicePlaneMesh.rotation.set(0, Math.PI / 2, 0);
      this.slicePlaneMesh.scale.set(spanZ, spanY, 1);
      this.slicePlaneMesh.position.set(planeCoord, cy, cz);
    } else if (ax === 'z') {
      this.slicePlaneMesh.rotation.set(0, 0, 0);
      this.slicePlaneMesh.scale.set(spanX, spanY, 1);
      this.slicePlaneMesh.position.set(cx, cy, planeCoord);
    } else {
      this.slicePlaneMesh.rotation.set(-Math.PI / 2, 0, 0);
      this.slicePlaneMesh.scale.set(spanX, spanZ, 1);
      this.slicePlaneMesh.position.set(cx, planeCoord, cz);
    }
    this.slicePlaneMesh.visible = true;
    this.requestRender();
  }

  _buildMergedBoxWireframe(posList, size, mat, colors = null) {
    const n = posList ? posList.length : 0;
    if (!n) return null;
    const h = size * 0.5;
    const verts = new Float32Array(n * 24 * 3);
    const colArr = colors ? new Float32Array(n * 24 * 3) : null;
    let vi = 0;
    let ci = 0;
    for (let i = 0; i < n; i++) {
      const p = posList[i];
      if (!p) continue;
      const x0 = p[0] + 0.5 - h, x1 = p[0] + 0.5 + h;
      const y0 = p[1] + 0.5 - h, y1 = p[1] + 0.5 + h;
      const z0 = p[2] + 0.5 - h, z1 = p[2] + 0.5 + h;
      // 12 edges = 24 endpoints
      const e = [
        x0, y0, z0, x1, y0, z0,  x1, y0, z0, x1, y0, z1,  x1, y0, z1, x0, y0, z1,  x0, y0, z1, x0, y0, z0,
        x0, y1, z0, x1, y1, z0,  x1, y1, z0, x1, y1, z1,  x1, y1, z1, x0, y1, z1,  x0, y1, z1, x0, y1, z0,
        x0, y0, z0, x0, y1, z0,  x1, y0, z0, x1, y1, z0,  x1, y0, z1, x1, y1, z1,  x0, y0, z1, x0, y1, z1,
      ];
      for (let k = 0; k < 72; k++) verts[vi++] = e[k];
      if (colArr) {
        const c = colors[i];
        const cr = c[0], cg = c[1], cb = c[2];
        for (let k = 0; k < 24; k++) {
          colArr[ci++] = cr;
          colArr[ci++] = cg;
          colArr[ci++] = cb;
        }
      }
    }
    if (vi === 0) return null;
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(vi === verts.length ? verts : verts.subarray(0, vi), 3));
    if (colArr) {
      geo.setAttribute('color', new THREE.BufferAttribute(ci === colArr.length ? colArr : colArr.subarray(0, ci), 3));
    }
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    geo.userData.disposeGeo = true;
    const segs = new THREE.LineSegments(geo, mat);
    segs.renderOrder = 3;
    return segs;
  }

  setDiffHighlights(posList) {
    const list = posList || [];
    this.diffHighlightSet = new Set(list.map((p) => posKey(p[0], p[1], p[2])));
    this._clearGroup(this.diffHighlightGroup);
    if (list.length) {
      const merged = this._buildMergedBoxWireframe(list, 1.04, this._diffLineMat);
      if (merged) this.diffHighlightGroup.add(merged);
    }
    this.requestRender();
  }

  /** Highlight a set of block positions (e.g. BOM click-to-highlight block type on current layer) in 1 draw call. */
  setBomHighlights(posList) {
    this._clearGroup(this.bomHighlightGroup);
    if (!posList || !posList.length) {
      this.requestRender();
      return;
    }
    const merged = this._buildMergedBoxWireframe(posList, 1.04, this._bomLineMat);
    if (merged) this.bomHighlightGroup.add(merged);
    this.requestRender();
  }

  /**
   * True 3D Ghost Blueprint Schematic Diff Overlay:
   *  - 1 InstancedMesh (translucent ghost silhouettes respecting block height profiles: +Added green, -Removed red, ~Modified amber, depthWrite: false)
   *  - 1 merged vertex-colored LineSegments wireframe outline (2 draw calls total regardless of diff size!)
   *  - Automatically clipped against the 3-Axis Slice HUD (`this.xray`) and respects interactive `filter` flags.
   */
  setSchematicDiffOverlay({ added = [], removed = [], modified = [], filter = null } = {}) {
    this._clearGroup(this.schematicDiffGroup);
    const hasAny = (added && added.length) || (removed && removed.length) || (modified && modified.length);
    if (!hasAny) {
      this._lastDiffPayload = null;
      this.requestRender();
      return;
    }
    this._lastDiffPayload = { added, removed, modified, filter };
    const showAdded = filter?.added !== false;
    const showRemoved = filter?.removed !== false;
    const showModified = filter?.modified !== false;
    const aList = showAdded ? added : [];
    const rList = showRemoved ? removed : [];
    const mList = showModified ? modified : [];
    const maxTotal = aList.length + rList.length + mList.length;
    if (!maxTotal) {
      this.requestRender();
      return;
    }

    const xr = this.xray;
    const inSlice = (p) => (
      p[0] >= xr.minX && p[0] <= xr.maxX &&
      p[1] >= xr.minY && p[1] <= xr.maxY &&
      p[2] >= xr.minZ && p[2] <= xr.maxZ
    );

    const ghostShapeOf = (raw) => {
      const blk = raw?.after || raw?.before || raw?.block || null;
      const bt = String(blk?.type || raw?.type || '').toLowerCase();
      if (!bt) return { sx: 1.0, sy: 1.0, sz: 1.0, oy: 0 };
      if (bt === 'dust' || bt.endsWith('_carpet') || bt === 'rail' || bt.endsWith('_rail') || bt.endsWith('_pressure_plate')) {
        return { sx: 0.94, sy: 0.14, sz: 0.94, oy: -0.43 };
      }
      if (bt === 'repeater' || bt === 'comparator' || bt === 'daylight_detector') {
        return { sx: 0.98, sy: 0.28, sz: 0.98, oy: -0.36 };
      }
      if (bt === 'top_slab' || (bt.endsWith('_slab') && blk?.props?.type === 'top')) {
        return { sx: 1.0, sy: 0.5, sz: 1.0, oy: 0.25 };
      }
      if (bt.endsWith('_slab') && blk?.props?.type !== 'double') {
        return { sx: 1.0, sy: 0.5, sz: 1.0, oy: -0.25 };
      }
      if (bt === 'torch' || bt === 'redstone_torch' || bt === 'lever' || bt === 'lightning_rod' || bt === 'end_rod') {
        return { sx: 0.36, sy: 0.72, sz: 0.36, oy: -0.14 };
      }
      if (bt === 'button' || bt.endsWith('_button')) {
        return { sx: 0.44, sy: 0.24, sz: 0.44, oy: -0.38 };
      }
      if (bt === 'sculk_sensor' || bt === 'calibrated_sculk_sensor' || bt === 'sculk_shrieker' || bt === 'enchanting_table') {
        return { sx: 1.0, sy: 0.62, sz: 1.0, oy: -0.19 };
      }
      if (bt === 'chest' || bt === 'trapped_chest' || bt === 'ender_chest' || bt === 'copper_chest') {
        return { sx: 0.88, sy: 0.88, sz: 0.88, oy: -0.06 };
      }
      return { sx: 1.0, sy: 1.0, sz: 1.0, oy: 0 };
    };

    const mat = new THREE.MeshBasicMaterial({
      color: 0xffffff,
      transparent: true,
      opacity: 0.34,
      depthWrite: false,
      side: THREE.DoubleSide,
    });
    const im = new THREE.InstancedMesh(this.geoCube, mat, maxTotal);
    const pos = new THREE.Vector3();
    const quat = new THREE.Quaternion();
    const sc = new THREE.Vector3();
    const col = new THREE.Color();
    const wireVerts = [];
    const wireCols = [];
    const edges = [
      [0, 1], [1, 2], [2, 3], [3, 0],
      [4, 5], [5, 6], [6, 7], [7, 4],
      [0, 4], [1, 5], [2, 6], [3, 7],
    ];
    let idx = 0;

    const pushGroup = (list, hex, inflate, rgb) => {
      col.setHex(hex);
      for (let i = 0; i < list.length; i++) {
        const raw = list[i];
        const p = Array.isArray(raw) ? raw : raw?.pos;
        if (!p || !inSlice(p)) continue;
        const sh = ghostShapeOf(raw);
        const cx = p[0] + 0.5;
        const cy = p[1] + 0.5 + sh.oy;
        const cz = p[2] + 0.5;
        const wx = sh.sx * inflate;
        const wy = sh.sy * inflate;
        const wz = sh.sz * inflate;
        pos.set(cx, cy, cz);
        sc.set(wx, wy, wz);
        this._tmpMat4.compose(pos, quat, sc);
        im.setMatrixAt(idx, this._tmpMat4);
        im.setColorAt(idx, col);
        idx++;

        const hx = wx * 0.508, hy = wy * 0.508, hz = wz * 0.508;
        const corners = [
          [cx - hx, cy - hy, cz - hz], [cx + hx, cy - hy, cz - hz],
          [cx + hx, cy - hy, cz + hz], [cx - hx, cy - hy, cz + hz],
          [cx - hx, cy + hy, cz - hz], [cx + hx, cy + hy, cz - hz],
          [cx + hx, cy + hy, cz + hz], [cx - hx, cy + hy, cz + hz],
        ];
        for (let e = 0; e < edges.length; e++) {
          const a = corners[edges[e][0]], b = corners[edges[e][1]];
          wireVerts.push(a[0], a[1], a[2], b[0], b[1], b[2]);
          wireCols.push(rgb[0], rgb[1], rgb[2], rgb[0], rgb[1], rgb[2]);
        }
      }
    };

    pushGroup(aList, 0x22c55e, 1.018, [0.133, 0.773, 0.369]);
    pushGroup(rList, 0xef4444, 0.985, [0.937, 0.267, 0.267]);
    pushGroup(mList, 0xf59e0b, 1.022, [0.961, 0.620, 0.043]);

    if (idx === 0) {
      this._disposeObject(im);
      this.requestRender();
      return;
    }

    im.count = idx;
    im.instanceMatrix.needsUpdate = true;
    if (im.instanceColor) im.instanceColor.needsUpdate = true;
    im.renderOrder = 3;
    im.frustumCulled = false;
    this.schematicDiffGroup.add(im);

    if (wireVerts.length) {
      const wireGeo = new THREE.BufferGeometry();
      wireGeo.setAttribute('position', new THREE.Float32BufferAttribute(wireVerts, 3));
      wireGeo.setAttribute('color', new THREE.Float32BufferAttribute(wireCols, 3));
      wireGeo.userData.disposeGeo = true;
      const wireMat = new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.94, depthWrite: false });
      const wire = new THREE.LineSegments(wireGeo, wireMat);
      wire.renderOrder = 4;
      wire.frustumCulled = false;
      this.schematicDiffGroup.add(wire);
    }
    this.requestRender();
  }

  /**
   * Wave 17 UX: 3D Redstone Net Tracer overlay rendered in ONE single InstancedMesh draw call!
   * Each entry: `{ pos: [x,y,z], role: 'origin'|'wire'|'dead'|'sink'|'relay', power?: 0..15, height?: number }`
   */
  setRedstoneNetOverlay(cells = []) {
    this._clearGroup(this.redstoneNetGroup);
    if (!Array.isArray(cells) || cells.length === 0) {
      this.requestRender();
      return;
    }
    const mat = new THREE.MeshBasicMaterial({
      color: 0xffffff,
      transparent: true,
      opacity: 0.44,
      depthWrite: false,
      side: THREE.DoubleSide,
    });
    const im = new THREE.InstancedMesh(this.geoCube, mat, cells.length);
    const pos = new THREE.Vector3();
    const quat = new THREE.Quaternion();
    const sc = new THREE.Vector3();
    const col = new THREE.Color();
    const m4 = new THREE.Matrix4();
    let count = 0;
    for (let i = 0; i < cells.length; i++) {
      const c = cells[i];
      if (!c || !Array.isArray(c.pos)) continue;
      const [x, y, z] = c.pos;
      const isWire = c.role === 'wire' || c.role === 'dead';
      const sy = c.height ?? (isWire ? 0.16 : 1.04);
      const oy = isWire ? -0.42 : 0;
      pos.set(x + 0.5, y + 0.5 + oy, z + 0.5);
      sc.set(isWire ? 0.96 : 1.05, sy, isWire ? 0.96 : 1.05);
      m4.compose(pos, quat, sc);
      im.setMatrixAt(count, m4);
      if (c.role === 'origin') col.setHex(0xfacc15);
      else if (c.role === 'dead') col.setHex(0xf43f5e);
      else if (c.role === 'sink') col.setHex(0x38bdf8);
      else if (c.role === 'relay') col.setHex(0x22c55e);
      else {
        const p = Math.max(0, Math.min(15, Number(c.power ?? 15)));
        const rgb = REDSTONE_POWER_RGB[p] || [255, 64, 32];
        col.setRGB(rgb[0] / 255, rgb[1] / 255, rgb[2] / 255);
      }
      im.setColorAt(count, col);
      count++;
    }
    if (count === 0) {
      this._disposeObject(im);
      this.requestRender();
      return;
    }
    im.count = count;
    im.instanceMatrix.needsUpdate = true;
    if (im.instanceColor) im.instanceColor.needsUpdate = true;
    im.renderOrder = 4;
    im.frustumCulled = false;
    this.redstoneNetGroup.add(im);
    this.requestRender();
  }

  /** Render Build Mode 3D Region Selection Bounding Box (Corner A -> Corner B). */
  setSelectionBox(a, b = null) {
    this._clearGroup(this.regionSelectionGroup);
    if (!a) {
      this.requestRender();
      return;
    }
    const wireMat = new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.96, depthTest: false });
    const markerA = new THREE.LineSegments(this.geoCausalRingEdges, wireMat);
    markerA.position.set(a[0] + 0.5, a[1] + 0.5, a[2] + 0.5);
    markerA.renderOrder = 5;
    this.regionSelectionGroup.add(markerA);

    if (b) {
      const minX = Math.min(a[0], b[0]);
      const maxX = Math.max(a[0], b[0]) + 1;
      const minY = Math.min(a[1], b[1]);
      const maxY = Math.max(a[1], b[1]) + 1;
      const minZ = Math.min(a[2], b[2]);
      const maxZ = Math.max(a[2], b[2]) + 1;
      const sx = maxX - minX, sy = maxY - minY, sz = maxZ - minZ;

      const boxGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(sx + 0.03, sy + 0.03, sz + 0.03));
      boxGeo.userData.disposeGeo = true;
      const wire = new THREE.LineSegments(boxGeo, wireMat);
      wire.position.set((minX + maxX) * 0.5, (minY + maxY) * 0.5, (minZ + maxZ) * 0.5);
      wire.renderOrder = 5;
      this.regionSelectionGroup.add(wire);

      const fillGeo = new THREE.BoxGeometry(sx, sy, sz);
      fillGeo.userData.disposeGeo = true;
      const fillMat = this._makeFullbrightMat(0x38bdf8, { opacity: 0.11, transparent: true, depthWrite: false });
      const fill = new THREE.Mesh(fillGeo, fillMat);
      fill.position.set((minX + maxX) * 0.5, (minY + maxY) * 0.5, (minZ + maxZ) * 0.5);
      fill.renderOrder = 4;
      this.regionSelectionGroup.add(fill);

      const markerB = new THREE.LineSegments(this.geoCausalRingEdges, new THREE.LineBasicMaterial({ color: 0x22d3ee, transparent: true, opacity: 0.96, depthTest: false }));
      markerB.position.set(b[0] + 0.5, b[1] + 0.5, b[2] + 0.5);
      markerB.renderOrder = 5;
      this.regionSelectionGroup.add(markerB);
    }
    this.requestRender();
  }

  _getHeatmapBadgeMat(text, bgHex = '#0f172a') {
    const key = `${text}|${bgHex}`;
    const cached = this._heatmapBadgeMatCache.get(key);
    if (cached) return cached;
    const c = document.createElement('canvas');
    c.width = 64;
    c.height = 40;
    const ctx = c.getContext('2d');
    ctx.fillStyle = bgHex;
    ctx.fillRect(4, 4, 56, 32);
    ctx.strokeStyle = 'rgba(255,255,255,0.75)';
    ctx.lineWidth = 2;
    ctx.strokeRect(5, 5, 54, 30);
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 20px ui-monospace, SFMono-Regular, Consolas, monospace';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(String(text).slice(0, 4), 32, 21);
    const tex = new THREE.CanvasTexture(c);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.minFilter = THREE.LinearFilter;
    tex.magFilter = THREE.LinearFilter;
    const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthTest: false, depthWrite: false });
    mat.userData.shared = true;
    this._heatmapBadgeMatCache.set(key, mat);
    return mat;
  }

  /**
   * Signal Power (SS 0..15) or Tick-Activity / Lag Hotspot 3D Heatmap Overlay (1 InstancedMesh draw call + optional numeric badges).
   * @param {Array<{pos: [number,number,number], value: number, label?: string|number, color?: number}>|null} entries
   * @param {{showBadges?: boolean, mode?: string}} [options]
   */
  setHeatmapOverlay(entries, options = null) {
    this._clearGroup(this.heatmapGroup);
    if (!entries || !entries.length) {
      this._lastHeatmapPayload = null;
      this.requestRender();
      return;
    }
    this._lastHeatmapPayload = { entries, options };
    const xr = this.xray;
    const visible = [];
    for (let i = 0; i < entries.length; i++) {
      const e = entries[i];
      const p = e?.pos;
      if (!p) continue;
      if (p[0] < xr.minX || p[0] > xr.maxX || p[1] < xr.minY || p[1] > xr.maxY || p[2] < xr.minZ || p[2] > xr.maxZ) continue;
      visible.push(e);
    }
    if (!visible.length) {
      this.requestRender();
      return;
    }
    const mat = new THREE.MeshBasicMaterial({
      color: 0xffffff,
      transparent: true,
      opacity: 0.46,
      depthWrite: false,
    });
    const im = new THREE.InstancedMesh(this.geoCube, mat, visible.length);
    const pos = new THREE.Vector3();
    const quat = new THREE.Quaternion();
    const sc = new THREE.Vector3(1.032, 1.032, 1.032);
    const col = new THREE.Color();
    const stops = [
      [0x1d / 255, 0x4e / 255, 0xd8 / 255], // cold blue
      [0x06 / 255, 0xb6 / 255, 0xd4 / 255], // cyan
      [0x22 / 255, 0xc5 / 255, 0x5e / 255], // green
      [0xea / 255, 0xb3 / 255, 0x08 / 255], // yellow
      [0xef / 255, 0x44 / 255, 0x44 / 255], // hot red
    ];
    let idx = 0;
    for (let i = 0; i < visible.length; i++) {
      const e = visible[i];
      pos.set(e.pos[0] + 0.5, e.pos[1] + 0.5, e.pos[2] + 0.5);
      this._tmpMat4.compose(pos, quat, sc);
      im.setMatrixAt(idx, this._tmpMat4);
      if (typeof e.color === 'number') {
        col.setHex(e.color);
      } else {
        const t = Math.max(0, Math.min(1, Number(e.value) || 0)) * (stops.length - 1);
        const s0 = Math.min(stops.length - 2, Math.floor(t));
        const f = t - s0;
        const a = stops[s0], b = stops[s0 + 1];
        col.setRGB(a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f);
      }
      im.setColorAt(idx, col);
      idx++;
    }
    im.count = idx;
    im.instanceMatrix.needsUpdate = true;
    if (im.instanceColor) im.instanceColor.needsUpdate = true;
    im.renderOrder = 3;
    im.frustumCulled = false;
    this.heatmapGroup.add(im);

    if (options?.showBadges) {
      const ranked = visible
        .filter((e) => e.label !== undefined && e.label !== null && String(e.label) !== '')
        .sort((a, b) => (Number(b.value) || 0) - (Number(a.value) || 0))
        .slice(0, 64);
      for (let i = 0; i < ranked.length; i++) {
        const e = ranked[i];
        const v = Math.max(0, Math.min(1, Number(e.value) || 0));
        const bg = v >= 0.8 ? '#b91c1c' : (v >= 0.55 ? '#b45309' : (v >= 0.3 ? '#15803d' : '#1e3a8a'));
        const sp = new THREE.Sprite(this._getHeatmapBadgeMat(String(e.label), bg));
        sp.position.set(e.pos[0] + 0.5, e.pos[1] + 1.02, e.pos[2] + 0.5);
        sp.scale.set(0.54, 0.34, 1);
        sp.renderOrder = 6;
        this.heatmapGroup.add(sp);
      }
    }
    this.requestRender();
  }

  /** Toggle 16x16 Minecraft chunk border wireframe (F3+G style) around the circuit's chunks. */
  setChunkBordersVisible(visible, slimeChunkChecker = null) {
    this._chunkBordersVisible = !!visible;
    if (slimeChunkChecker !== undefined) this._slimeChunkChecker = slimeChunkChecker;
    this._rebuildChunkBorders();
    this.requestRender();
  }

  _rebuildChunkBorders() {
    this._clearGroup(this.chunkBorderGroup);
    if (!this._chunkBordersVisible) return;
    const wb = this._ensureWorldBounds();
    const minX = Number.isFinite(wb.minX) ? wb.minX : 0;
    const maxX = Number.isFinite(wb.maxX) ? wb.maxX : 15;
    const minY = Number.isFinite(wb.minY) ? wb.minY : 0;
    const maxY = Number.isFinite(wb.maxY) ? wb.maxY : 8;
    const minZ = Number.isFinite(wb.minZ) ? wb.minZ : 0;
    const maxZ = Number.isFinite(wb.maxZ) ? wb.maxZ : 15;

    const minCx = Math.floor(minX / 16);
    const maxCx = Math.floor(maxX / 16);
    const minCz = Math.floor(minZ / 16);
    const maxCz = Math.floor(maxZ / 16);
    const y0 = minY;
    const y1 = Math.max(maxY + 2, minY + 12);

    const normalPts = [];
    const slimePts = [];
    for (let cx = minCx; cx <= maxCx; cx++) {
      for (let cz = minCz; cz <= maxCz; cz++) {
        const x0 = cx * 16;
        const x1 = x0 + 16;
        const z0 = cz * 16;
        const z1 = z0 + 16;
        const isSlime = typeof this._slimeChunkChecker === 'function' && !!this._slimeChunkChecker(cx, cz);
        const dst = isSlime ? slimePts : normalPts;
        dst.push(x0, y0, z0, x0, y1, z0);
        dst.push(x1, y0, z0, x1, y1, z0);
        dst.push(x0, y0, z1, x0, y1, z1);
        dst.push(x1, y0, z1, x1, y1, z1);
        const yLevels = [y0, y1];
        for (let yl = Math.ceil((y0 + 1) / 8) * 8; yl < y1; yl += 8) yLevels.push(yl);
        for (let i = 0; i < yLevels.length; i++) {
          const y = yLevels[i];
          dst.push(x0, y, z0, x1, y, z0);
          dst.push(x1, y, z0, x1, y, z1);
          dst.push(x1, y, z1, x0, y, z1);
          dst.push(x0, y, z1, x0, y, z0);
        }
      }
    }
    const addLines = (pts, mat) => {
      if (!pts.length) return;
      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.Float32BufferAttribute(pts, 3));
      geo.userData.disposeGeo = true;
      const segs = new THREE.LineSegments(geo, mat);
      segs.renderOrder = 3;
      this.chunkBorderGroup.add(segs);
    };
    addLines(normalPts, this._chunkBorderMat);
    addLines(slimePts, this._slimeChunkBorderMat);
  }

  /** Render 3D Coordinate Ruler / Measure tool overlay (Point A marker, bounding wireframe box & X/Y/Z axis bars). */
  setMeasureOverlay(ptA, ptB = null) {
    this._clearGroup(this.measureGroup);
    if (!ptA) {
      this.requestRender();
      return;
    }
    const markerA = new THREE.LineSegments(this.geoCausalRingEdges, this._measureBoxMat);
    markerA.position.set(ptA[0] + 0.5, ptA[1] + 0.5, ptA[2] + 0.5);
    markerA.renderOrder = 5;
    this.measureGroup.add(markerA);

    if (ptB) {
      const markerB = new THREE.LineSegments(this.geoCausalRingEdges, this._measureBoxMat);
      markerB.position.set(ptB[0] + 0.5, ptB[1] + 0.5, ptB[2] + 0.5);
      markerB.renderOrder = 5;
      this.measureGroup.add(markerB);

      const minX = Math.min(ptA[0], ptB[0]);
      const maxX = Math.max(ptA[0], ptB[0]) + 1;
      const minY = Math.min(ptA[1], ptB[1]);
      const maxY = Math.max(ptA[1], ptB[1]) + 1;
      const minZ = Math.min(ptA[2], ptB[2]);
      const maxZ = Math.max(ptA[2], ptB[2]) + 1;
      const sx = maxX - minX, sy = maxY - minY, sz = maxZ - minZ;

      const boxGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(sx + 0.02, sy + 0.02, sz + 0.02));
      boxGeo.userData.disposeGeo = true;
      const wire = new THREE.LineSegments(boxGeo, this._measureBoxMat);
      wire.position.set((minX + maxX) * 0.5, (minY + maxY) * 0.5, (minZ + maxZ) * 0.5);
      wire.renderOrder = 5;
      this.measureGroup.add(wire);

      const fillGeo = new THREE.BoxGeometry(sx, sy, sz);
      fillGeo.userData.disposeGeo = true;
      const fillMat = this._makeFullbrightMat(0x38bdf8, { opacity: 0.08, transparent: true, depthWrite: false });
      const fill = new THREE.Mesh(fillGeo, fillMat);
      fill.position.set((minX + maxX) * 0.5, (minY + maxY) * 0.5, (minZ + maxZ) * 0.5);
      fill.renderOrder = 4;
      this.measureGroup.add(fill);

      const ax = ptA[0] + 0.5, ay = ptA[1] + 0.5, az = ptA[2] + 0.5;
      const bx = ptB[0] + 0.5, by = ptB[1] + 0.5, bz = ptB[2] + 0.5;
      const addAxisBar = (x0, y0, z0, x1, y1, z1, hex) => {
        const len = Math.hypot(x1 - x0, y1 - y0, z1 - z0);
        if (len < 0.05) return;
        const bar = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(hex, { opacity: 0.92, transparent: true, depthWrite: false }));
        bar.position.set((x0 + x1) * 0.5, (y0 + y1) * 0.5, (z0 + z1) * 0.5);
        bar.scale.set(
          Math.abs(x1 - x0) > 0.05 ? len : 0.06,
          Math.abs(y1 - y0) > 0.05 ? len : 0.06,
          Math.abs(z1 - z0) > 0.05 ? len : 0.06,
        );
        bar.renderOrder = 6;
        this.measureGroup.add(bar);
      };
      addAxisBar(ax, ay, az, bx, ay, az, 0xef4444);
      addAxisBar(bx, ay, az, bx, by, az, 0x22c55e);
      addAxisBar(bx, by, az, bx, by, bz, 0x3b82f6);
    }
    this.requestRender();
  }

  /**
   * Render a crisp flat CAD Light & Spawn 3D heatmap overlay using instanced cached plane meshes
   * (at most 4 draw calls total across thousands of cells).
   * @param {Array<{pos: [number,number,number], kind: 'spawnable'|'creeper_only'|'leak'|'safe', block_light?: number, sky_light?: number}>|null} cells
   */
  setLightOverlay(cells) {
    this._clearGroup(this.lightOverlayGroup);
    if (!cells || !cells.length) {
      this.requestRender();
      return;
    }

    const buckets = {
      spawnable: [],
      creeper_only: [],
      leak: [],
      safe: [],
    };
    for (let i = 0; i < cells.length; i++) {
      const c = cells[i];
      if (!c || !c.pos) continue;
      const k = c.kind && buckets[c.kind] ? c.kind : 'spawnable';
      buckets[k].push(c.pos);
    }

    for (const [kind, list] of Object.entries(buckets)) {
      if (!list.length) continue;
      const im = new THREE.InstancedMesh(this.geoLightCell, this._lightOverlayMats[kind], list.length);
      for (let i = 0; i < list.length; i++) {
        const p = list[i];
        this._tmpMat4.makeTranslation(p[0] + 0.5, p[1] + 0.025, p[2] + 0.5);
        im.setMatrixAt(i, this._tmpMat4);
      }
      im.instanceMatrix.needsUpdate = true;
      im.renderOrder = 2;
      im.frustumCulled = false;
      this.lightOverlayGroup.add(im);
    }
    this.requestRender();
  }

  _makeOrderBadgeSprite(label, phase, isCurrent = false) {
    const text = String(label);
    const phaseKey = phase === 'qc' ? 'qc' : (Number(phase) | 0);
    const cacheKey = `${text}|${phaseKey}|${isCurrent ? 1 : 0}`;
    let mat = this._orderBadgeMatCache.get(cacheKey);
    if (!mat) {
      const phaseColors = {
        0: '#64748b',
        1: '#d97706',
        2: '#9333ea',
        3: '#16a34a',
        4: '#0284c7',
        5: '#e11d48',
        qc: '#0891b2',
      };
      const fill = phaseColors[phaseKey] || '#64748b';
      const c = document.createElement('canvas');
      c.width = 64;
      c.height = 64;
      const ctx = c.getContext('2d');
      ctx.clearRect(0, 0, 64, 64);

      const isPill = text.length > 2;
      const drawBadgePath = (pad = 0) => {
        ctx.beginPath();
        if (isPill) {
          ctx.roundRect(4 - pad, 14 - pad, 56 + pad * 2, 36 + pad * 2, 18 + pad);
        } else {
          ctx.arc(32, 32, 20 + pad, 0, Math.PI * 2);
        }
      };

      if (isCurrent) {
        drawBadgePath(4);
        ctx.strokeStyle = '#ffffff';
        ctx.lineWidth = 4;
        ctx.stroke();
      }

      drawBadgePath(0);
      ctx.fillStyle = fill;
      ctx.fill();
      ctx.strokeStyle = isCurrent ? '#ffffff' : 'rgba(255, 255, 255, 0.55)';
      ctx.lineWidth = 2;
      ctx.stroke();

      ctx.fillStyle = '#ffffff';
      const fontSize = text.length <= 2 ? 26 : (text.length === 3 ? 20 : 16);
      ctx.font = `700 ${fontSize}px ui-monospace, 'JetBrains Mono', monospace`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(text, 32, 33);

      const tex = new THREE.CanvasTexture(c);
      tex.colorSpace = THREE.SRGBColorSpace;
      mat = new THREE.SpriteMaterial({
        map: tex,
        transparent: true,
        depthTest: false,
        depthWrite: false,
      });
      mat.userData.shared = true;
      this._orderBadgeMatCache.set(cacheKey, mat);
    }
    const sp = new THREE.Sprite(mat);
    sp.scale.set(0.50, 0.50, 1);
    sp.renderOrder = 10;
    return sp;
  }

  /**
   * Render 3D numbered sub-tick execution order badges + dashed cyan Java Quasi-Connectivity / BUD links.
   */
  setSubtickOverlay(events, blocks, { activeStep = null, enableQc = true } = {}) {
    if (!events && !blocks) {
      if (this.subtickOverlayGroup.children.length > 0) {
        this._clearGroup(this.subtickOverlayGroup);
        this.requestRender();
      }
      return;
    }
    this._clearGroup(this.subtickOverlayGroup);

    const badgePositions = new Set();
    const activePosKey = activeStep?.pos ? posKey(activeStep.pos[0], activeStep.pos[1], activeStep.pos[2]) : null;

    // Pass 1: Numbered Sub-Tick Execution Order Badges (up to 64 distinct coordinates)
    const grouped = new Map();
    let seq = 0;
    const evList = Array.isArray(events) ? events : [];
    for (let i = 0; i < evList.length; i++) {
      const ev = evList[i];
      if (!ev || !Array.isArray(ev.pos) || ev.pos.length < 3) continue;
      seq++;
      const [x, y, z] = ev.pos;
      const key = posKey(x, y, z);
      let entry = grouped.get(key);
      if (!entry) {
        if (grouped.size >= 64) continue;
        entry = { pos: ev.pos, seqs: [], phase: ev.phase ?? 0 };
        grouped.set(key, entry);
      }
      entry.seqs.push(seq);
      entry.phase = ev.phase ?? entry.phase;
    }

    let drewActive = false;
    for (const [key, entry] of grouped.entries()) {
      const [x, y, z] = entry.pos;
      const s = entry.seqs;
      const label = s.length === 1 ? String(s[0]) : `${s[0]}·${s[s.length - 1]}`;
      const isCur = activePosKey !== null && key === activePosKey;
      const phase = isCur && activeStep?.phase !== undefined ? activeStep.phase : entry.phase;
      const sp = this._makeOrderBadgeSprite(label, phase, isCur);
      sp.position.set(x + 0.5, y + 1.08, z + 0.5);
      this.subtickOverlayGroup.add(sp);
      badgePositions.add(key);

      if (isCur) {
        drewActive = true;
        const ring = new THREE.LineSegments(this.geoCausalRingEdges, this._causalLinePrimary);
        ring.position.set(x + 0.5, y + 0.5, z + 0.5);
        this.subtickOverlayGroup.add(ring);
      }
    }

    if (activeStep?.pos && !drewActive) {
      const [ax, ay, az] = activeStep.pos;
      const aKey = posKey(ax, ay, az);
      const sp = this._makeOrderBadgeSprite(String(seq + 1), activeStep.phase ?? 1, true);
      sp.position.set(ax + 0.5, ay + 1.08, az + 0.5);
      this.subtickOverlayGroup.add(sp);
      badgePositions.add(aKey);
      const ring = new THREE.LineSegments(this.geoCausalRingEdges, this._causalLinePrimary);
      ring.position.set(ax + 0.5, ay + 0.5, az + 0.5);
      this.subtickOverlayGroup.add(ring);
    }

    // Pass 2: Java Quasi-Connectivity / Live BUD Dashed Cyan Arcs
    if (enableQc && Array.isArray(blocks) && blocks.length) {
      const blockMap = new Map();
      for (let i = 0; i < blocks.length; i++) {
        const b = blocks[i];
        if (b?.pos) blockMap.set(posKey(b.pos[0], b.pos[1], b.pos[2]), b);
      }

      const isActiveSource = (nb) => {
        if (!nb) return false;
        const nt = nb.type;
        if (nt === 'redstone_block') return true;
        if (nt === 'torch') return nb.lit !== false;
        if (nt === 'lever' || nt === 'button' || nt === 'repeater' || nt === 'observer') return !!nb.powered;
        if (nt === 'dust') return (nb.power | 0) > 0;
        if (nt === 'comparator') return (nb.output | 0) > 0;
        if (nt.endsWith('_pressure_plate')) return (nb.power | 0) > 0 || !!nb.powered;
        if (nt === 'daylight_detector' || nt === 'target' || nt === 'sculk_sensor' || nt === 'calibrated_sculk_sensor') {
          return (nb.power | 0) > 0;
        }
        if (nt === 'tripwire_hook') return !!nb.powered || nb.props?.powered === 'true';
        return false;
      };

      const isConductorPowered = (nb, cx, cy, cz) => {
        if (!nb || FULL_OCCLUDER_EXCLUDE.has(nb.type)) return false;
        if (nb.type === 'piston' || nb.type === 'sticky_piston' || nb.type === 'dropper' || nb.type === 'dispenser') return false;
        if (nb.powered) return true;
        const topNb = blockMap.get(posKey(cx, cy + 1, cz));
        if (topNb && ((topNb.type === 'dust' && (topNb.power | 0) > 0) || (topNb.type.endsWith('_pressure_plate') && ((topNb.power | 0) > 0 || topNb.powered)) || ((topNb.type === 'lever' || topNb.type === 'button') && topNb.powered && (topNb.attached || 'down') === 'down'))) {
          return true;
        }
        const botNb = blockMap.get(posKey(cx, cy - 1, cz));
        if (botNb && botNb.type === 'torch' && botNb.lit !== false) return true;
        for (const [dx, dz, opp] of [[1, 0, 'west'], [-1, 0, 'east'], [0, 1, 'north'], [0, -1, 'south']]) {
          const sn = blockMap.get(posKey(cx + dx, cy, cz + dz));
          if (!sn) continue;
          if ((sn.type === 'lever' || sn.type === 'button') && sn.powered && sn.attached === opp) return true;
          if (sn.type === 'repeater' && sn.powered && sn.facing === opp) return true;
          if (sn.type === 'comparator' && (sn.output | 0) > 0 && sn.facing === opp) return true;
          if (sn.type === 'observer' && sn.powered && sn.facing === (opp === 'east' ? 'west' : opp === 'west' ? 'east' : opp === 'north' ? 'south' : 'north')) return true;
        }
        return false;
      };

      const qcNeighborDirs = [
        [0, 1, 0],
        [1, 0, 0],
        [-1, 0, 0],
        [0, 0, 1],
        [0, 0, -1],
      ];

      for (let i = 0; i < blocks.length; i++) {
        const b = blocks[i];
        const bt = b?.type;
        if (bt !== 'piston' && bt !== 'sticky_piston' && bt !== 'dropper' && bt !== 'dispenser') continue;
        const [x, y, z] = b.pos;
        const sources = [];
        const seenSrc = new Set();

        const above = blockMap.get(posKey(x, y + 1, z));
        if (above && (isActiveSource(above) || isConductorPowered(above, x, y + 1, z))) {
          const sk = posKey(x, y + 1, z);
          seenSrc.add(sk);
          sources.push([x, y + 1, z]);
        }

        for (let di = 0; di < qcNeighborDirs.length; di++) {
          const [dx, dy, dz] = qcNeighborDirs[di];
          const sx = x + dx;
          const sy = y + 1 + dy;
          const sz = z + dz;
          const sk = posKey(sx, sy, sz);
          if (seenSrc.has(sk)) continue;
          const src = blockMap.get(sk);
          if (src && isActiveSource(src)) {
            seenSrc.add(sk);
            sources.push([sx, sy, sz]);
          }
        }

        if (!sources.length) continue;

        const targetPt = new THREE.Vector3(x + 0.5, y + 0.5, z + 0.5);
        for (let si = 0; si < sources.length; si++) {
          const [sx, sy, sz] = sources[si];
          const srcPt = new THREE.Vector3(sx + 0.5, sy + 0.5, sz + 0.5);
          const mid = srcPt.clone().add(targetPt).multiplyScalar(0.5);
          if (Math.abs(srcPt.x - targetPt.x) < 0.01 && Math.abs(srcPt.z - targetPt.z) < 0.01) {
            mid.x += 0.34;
            mid.z += 0.22;
          } else {
            mid.y += 0.32;
          }
          const curve = new THREE.QuadraticBezierCurve3(srcPt, mid, targetPt);
          const pts = curve.getPoints(14);
          const geo = new THREE.BufferGeometry().setFromPoints(pts);
          geo.userData.disposeGeo = true;
          const line = new THREE.Line(geo, this._qcDashMat);
          line.computeLineDistances();
          line.renderOrder = 9;
          this.subtickOverlayGroup.add(line);
        }

        const isBud = (bt === 'piston' || bt === 'sticky_piston') ? !b.extended : !b.triggered;
        if (isBud) {
          const budWire = new THREE.LineSegments(this.geoCausalRingEdges, this._budWireMat);
          budWire.position.set(x + 0.5, y + 0.5, z + 0.5);
          this.subtickOverlayGroup.add(budWire);

          const hasBadge = badgePositions.has(posKey(x, y, z));
          const budSp = this._makeOrderBadgeSprite('BUD', 'qc', false);
          budSp.position.set(x + 0.5, y + 1.08 + (hasBadge ? 0.36 : 0), z + 0.5);
          this.subtickOverlayGroup.add(budSp);
        }
      }
    }

    this.requestRender();
  }

  _disposeObject(root) {
    if (!root) return;
    root.traverse((o) => {
      if (o.material) {
        const mats = Array.isArray(o.material) ? o.material : [o.material];
        for (const m of mats) {
          if (!m || m.userData?.shared) continue;
          if (m.userData?.disposeTex && m.map) m.map.dispose();
          m.dispose();
        }
      }
      if (o.geometry && !o.geometry.userData?.sharedGeo && (o.userData?.disposeGeo || o.geometry.userData?.disposeGeo)) {
        o.geometry.dispose();
      }
      if (o.isInstancedMesh && typeof o.dispose === 'function') {
        o.dispose();
      }
    });
  }

  _clearGroup(group) {
    while (group.children.length) {
      const ch = group.children[0];
      group.remove(ch);
      this._disposeObject(ch);
    }
  }

  _categoryOpacity(type) {
    if (REDSTONE_TYPES.has(type) || isCopperBulbType(type)) return this.xray.redstoneOpacity;
    if (CONTAINER_TYPES.has(type)) return this.xray.containerOpacity;
    return this.xray.solidOpacity;
  }

  _makeStdMat(texKey, opacity = 1.0, { emissive = 0x000000, emissiveIntensity = 0, emissiveMap = null, vertexColors = false, side = THREE.FrontSide, cutout = false, depthWrite = null, transparent = null, color = null, opacity: optOpacity = null } = {}) {
    const effOpacity = optOpacity !== null && optOpacity !== undefined ? (opacity * optOpacity) : opacity;
    const opKey = quantizeOpacity(effOpacity);
    const qOpacity = opKey / 1000;
    const emHex = typeof emissive === 'number' ? emissive : (emissive?.getHex ? emissive.getHex() : 0);
    const emIntKey = Math.round(emissiveIntensity * 1000);
    const dwKey = depthWrite === null ? 'a' : (depthWrite ? '1' : '0');
    const trKey = transparent === null ? 'a' : (transparent ? '1' : '0');
    const colKey = color !== null && color !== undefined ? (typeof color === 'number' ? color : (color?.getHex ? color.getHex() : 0xffffff)) : 'n';
    const emMapKey = emissiveMap ? String(emissiveMap) : '';
    const cacheKey = `${texKey}|${opKey}|${emHex}|${emIntKey}|${emMapKey}|${vertexColors ? 1 : 0}|${side}|${cutout ? 1 : 0}|${dwKey}|${trKey}|${colKey}`;
    const cached = this._matCache.get(cacheKey);
    if (cached) return cached;

    const entry = this.textures.getTexture(texKey);
    const emEntry = emissiveMap ? this.textures.getTexture(emissiveMap) : null;
    const isTranslucent =
      texKey === 'water' || texKey === 'water_still' || texKey === 'slime' || texKey === 'slime_block' ||
      texKey === 'honey' || texKey === 'honey_block_side' || texKey === 'honey_block_top' || texKey === 'honey_block_bottom' ||
      texKey === 'ice' || texKey === 'frosted_ice' || texKey === 'nether_portal' ||
      texKey.includes('stained_glass') || texKey === 'tinted_glass';
    const isCutout = cutout || (!isTranslucent && entry.transparent);
    const trans = transparent !== null ? transparent : (isTranslucent || qOpacity < 0.99);
    const mat = new THREE.MeshStandardMaterial({
      map: entry.tex,
      ...(emEntry ? { emissiveMap: emEntry.tex } : {}),
      ...(colKey !== 'n' ? { color: colKey } : {}),
      roughness: 0.84,
      metalness: 0.04,
      transparent: trans,
      alphaTest: isCutout ? 0.35 : 0,
      opacity: qOpacity,
      depthWrite: depthWrite !== null ? depthWrite : (!trans || isCutout || (!isTranslucent && qOpacity > 0.88)),
      emissive,
      emissiveIntensity,
      vertexColors,
      side,
      ...(trans && side === THREE.DoubleSide ? { forceSinglePass: true } : {}),
    });
    mat.userData.shared = true;
    this._matCache.set(cacheKey, mat);
    return mat;
  }

  _makeAtlasMat(pass, opacity = 1.0, { emissive = 0x000000, emissiveIntensity = 0, side = THREE.FrontSide, useVertexEmissive = false } = {}) {
    const opKey = quantizeOpacity(opacity);
    const qOp = opKey / 1000;
    const emHex = typeof emissive === 'number' ? emissive : (emissive?.getHex ? emissive.getHex() : 0);
    const emIntKey = Math.round(emissiveIntensity * 1000);
    const vEmFlag = useVertexEmissive && (pass === 1 || pass === 2) ? 1 : 0;
    const cacheKey = `${pass}|${opKey}|${emHex}|${emIntKey}|${side}|${vEmFlag}`;
    const cached = this._atlasMatCache.get(cacheKey);
    if (cached) return cached;

    const isCutout = pass === 2;
    const isTrans = pass === 3;
    const mat = new THREE.MeshStandardMaterial({
      map: this.chunkAtlas.tex,
      roughness: 0.84,
      metalness: 0.04,
      transparent: isTrans,
      alphaTest: isCutout ? 0.35 : 0,
      opacity: qOp,
      depthWrite: !isTrans,
      emissive: emHex,
      emissiveIntensity,
      vertexColors: true,
      side,
      ...(isTrans && side === THREE.DoubleSide ? { forceSinglePass: true } : {}),
    });
    if (vEmFlag) {
      mat.onBeforeCompile = (shader) => {
        shader.vertexShader = shader.vertexShader
          .replace('#include <common>', '#include <common>\nattribute vec3 aEmissive;\nvarying vec3 vEmissive;')
          .replace('#include <begin_vertex>', '#include <begin_vertex>\nvEmissive = aEmissive;');
        shader.fragmentShader = shader.fragmentShader
          .replace('#include <common>', '#include <common>\nvarying vec3 vEmissive;')
          .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance += vEmissive;');
      };
      mat.customProgramCacheKey = () => 'chunkAtlasVEmissive';
    }
    mat.userData.shared = true;
    this._atlasMatCache.set(cacheKey, mat);
    return mat;
  }

  _makeEntityAtlasMat({ cutout = false, transparent = false, opacity = 1.0, emissive = 0x000000, emissiveIntensity = 0, roughness = 0.84, metalness = 0.04, side = THREE.FrontSide, depthWrite = null, useVertexEmissive = false } = {}) {
    const opKey = quantizeOpacity(opacity);
    const qOp = opKey / 1000;
    const emHex = typeof emissive === 'number' ? emissive : (emissive?.getHex ? emissive.getHex() : 0);
    const emIntKey = Math.round(emissiveIntensity * 1000);
    const rKey = Math.round(roughness * 100);
    const mKey = Math.round(metalness * 100);
    const dw = depthWrite !== null ? depthWrite : !transparent;
    const vEmFlag = useVertexEmissive ? 1 : 0;
    const cacheKey = `${cutout ? 1 : 0}|${transparent ? 1 : 0}|${opKey}|${emHex}|${emIntKey}|${rKey}|${mKey}|${side}|${dw ? 1 : 0}|${vEmFlag}`;
    const cached = this._entityAtlasMatCache.get(cacheKey);
    if (cached) return cached;

    const mat = new THREE.MeshStandardMaterial({
      map: this.entityAtlas.tex,
      roughness,
      metalness,
      transparent: transparent || qOp < 0.99,
      alphaTest: cutout ? 0.35 : 0,
      opacity: qOp,
      depthWrite: dw && qOp >= 0.99,
      ...(transparent && side === THREE.DoubleSide ? { forceSinglePass: true } : {}),
      emissive: emHex,
      emissiveIntensity,
      vertexColors: true,
      side,
    });
    if (vEmFlag) {
      mat.onBeforeCompile = (shader) => {
        shader.vertexShader = shader.vertexShader
          .replace('#include <common>', '#include <common>\nattribute vec3 aEmissive;\nvarying vec3 vEmissive;')
          .replace('#include <begin_vertex>', '#include <begin_vertex>\nvEmissive = aEmissive;');
        shader.fragmentShader = shader.fragmentShader
          .replace('#include <common>', '#include <common>\nvarying vec3 vEmissive;')
          .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance += vEmissive;');
      };
      mat.customProgramCacheKey = () => 'entityAtlasVEmissive';
    }
    mat.userData.shared = true;
    this._entityAtlasMatCache.set(cacheKey, mat);
    return mat;
  }

  _getDustSheetMat(power, opacity) {
    if (!this._dustSheet) {
      this._dustSheet = createCompositeTexture(THREE, this.textures, 48, 16, [
        { kind: 'redstone_dust_dot', x: 0, y: 0, w: 16, h: 16 },
        { kind: 'redstone_dust_arm', x: 16, y: 0, w: 16, h: 16 },
        { kind: 'redstone_dust_line', x: 32, y: 0, w: 16, h: 16 },
      ]);
    }
    const p = Math.max(0, Math.min(15, power | 0));
    const opKey = quantizeOpacity(opacity);
    const qOpacity = opKey / 1000;
    const cacheKey = `sheet|${p}|${opKey}`;
    const cached = this._dustMatCache.get(cacheKey);
    if (cached) return cached;

    const col = powerToThreeColor(p);
    const em = p > 0 ? 0xd80800 : 0x000000;
    const emInt = p > 0 ? 0.06 + (p / 15) * 0.14 : 0;
    const mat = new THREE.MeshStandardMaterial({
      map: this._dustSheet.tex,
      color: col,
      emissive: em,
      emissiveIntensity: emInt,
      roughness: 0.9,
      transparent: true,
      alphaTest: 0.15,
      opacity: qOpacity,
      side: THREE.DoubleSide,
      forceSinglePass: true,
      polygonOffset: true,
      polygonOffsetFactor: -1,
    });
    mat.userData.shared = true;
    this._dustMatCache.set(cacheKey, mat);
    return mat;
  }

  _getDustBatchMat(litOrOpacity, opacityOpt) {
    if (!this._dustSheet) {
      this._dustSheet = createCompositeTexture(THREE, this.textures, 48, 16, [
        { kind: 'redstone_dust_dot', x: 0, y: 0, w: 16, h: 16 },
        { kind: 'redstone_dust_arm', x: 16, y: 0, w: 16, h: 16 },
        { kind: 'redstone_dust_line', x: 32, y: 0, w: 16, h: 16 },
      ]);
    }
    const opacity = opacityOpt !== undefined ? opacityOpt : (typeof litOrOpacity === 'number' ? litOrOpacity : 1.0);
    const opKey = quantizeOpacity(opacity);
    const qOpacity = opKey / 1000;
    const cacheKey = `batch_vem|${opKey}`;
    const cached = this._dustMatCache.get(cacheKey);
    if (cached) return cached;
    const mat = new THREE.MeshStandardMaterial({
      map: this._dustSheet.tex,
      vertexColors: true,
      emissive: 0x000000,
      emissiveIntensity: 0,
      roughness: 0.9,
      transparent: true,
      alphaTest: 0.15,
      opacity: qOpacity,
      side: THREE.DoubleSide,
      forceSinglePass: true,
      polygonOffset: true,
      polygonOffsetFactor: -1,
    });
    mat.onBeforeCompile = (shader) => {
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nattribute vec3 aEmissive;\nvarying vec3 vEmissive;')
        .replace('#include <begin_vertex>', '#include <begin_vertex>\nvEmissive = aEmissive;');
      shader.fragmentShader = shader.fragmentShader
        .replace('#include <common>', '#include <common>\nvarying vec3 vEmissive;')
        .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance += vEmissive;');
    };
    mat.customProgramCacheKey = () => 'dustBatchVEmissive';
    mat.userData.shared = true;
    this._dustMatCache.set(cacheKey, mat);
    return mat;
  }

  _computeDustMask(b, bx, by, bz, posLookup, isSolidAt) {
    const dirs = [
      { dx: 1, dz: 0, opp: 1 },
      { dx: -1, dz: 0, opp: 0 },
      { dx: 0, dz: 1, opp: 3 },
      { dx: 0, dz: -1, opp: 2 },
    ];
    const aboveOpaque = isSolidAt(bx, by + 1, bz);
    const canDustClimb = (nb) => {
      if (!nb) return false;
      if (
        nb.type === 'glass' || nb.type === 'tinted_glass' || nb.type.includes('stained_glass') ||
        nb.type === 'glowstone' || nb.type === 'sea_lantern' || nb.type === 'top_slab'
      ) return true;
      const ncat = getCatalogEntry(nb.type);
      return ncat?.shape === 'slab' && (nb.props?.type === 'top' || nb.props?.type === 'double');
    };
    const connectsToNeighbor = (same, d) => {
      if (!same) return false;
      const st = same.type;
      if (DUST_CONNECTORS.has(st)) return true;
      if (st === 'container' && (same.kind === 'trapped_chest' || same.kind === 'lectern')) return true;
      if (st === 'rail' && same.kind === 'detector') return true;
      if (st === 'repeater') {
        const rf = same.facing || same.props?.facing || 'east';
        return d.dx !== 0 ? (rf === 'east' || rf === 'west') : (rf === 'north' || rf === 'south');
      }
      if (st === 'observer') {
        const of = same.facing || same.props?.facing || 'west';
        const ov = DIR_VEC[of];
        return !!ov && ov[0] === d.dx && ov[2] === d.dz;
      }
      return false;
    };

    const active = [false, false, false, false];
    const climbs = [false, false, false, false];
    let connected = 0;

    for (let i = 0; i < 4; i++) {
      const d = dirs[i];
      const nx = bx + d.dx, nz = bz + d.dz;
      const same = posLookup.get(posKey(nx, by, nz));
      const up = !aboveOpaque ? posLookup.get(posKey(nx, by + 1, nz)) : null;
      const down = !isSolidAt(nx, by, nz) ? posLookup.get(posKey(nx, by - 1, nz)) : null;

      const connSame = connectsToNeighbor(same, d);
      const connUp = !!(up && up.type === 'dust' && (isSolidAt(nx, by, nz) || canDustClimb(same)));
      const connDown = !!(down && down.type === 'dust');

      if (connSame || connUp || connDown) {
        active[i] = true;
        climbs[i] = connUp;
        connected++;
      }
    }

    if (connected === 1) {
      for (let i = 0; i < 4; i++) {
        if (active[i]) {
          active[dirs[i].opp] = true;
          break;
        }
      }
    }

    const explicitNone = !!(
      b.props &&
      b.props.north === 'none' &&
      b.props.south === 'none' &&
      b.props.east === 'none' &&
      b.props.west === 'none'
    );
    const isDotMode = b.dot === true || explicitNone;
    const isStraightEW = active[0] && active[1] && !active[2] && !active[3];
    const isStraightNS = active[2] && active[3] && !active[0] && !active[1];
    const showDot = !isStraightEW && !isStraightNS;
    let armMask = 0;
    let climbMask = 0;
    for (let i = 0; i < 4; i++) {
      if ((connected === 0 && !isDotMode) || active[i]) {
        armMask |= (1 << i);
        if (climbs[i]) climbMask |= (1 << i);
      }
    }
    return { showDot, armMask, climbMask };
  }

  _getDustMergedGeo(showDot, armMask, climbMask) {
    const key = `${showDot ? 1 : 0}|${armMask}|${climbMask}`;
    const cached = this._dustGeoCache.get(key);
    if (cached) return cached;

    const pos = [];
    const norm = [];
    const uv = [];
    const EPS = 0.002;
    const pushFlatQuad = (y, yaw, tileIdx) => {
      const u0 = tileIdx / 3 + EPS;
      const u1 = (tileIdx + 1) / 3 - EPS;
      const v0 = EPS;
      const v1 = 1 - EPS;
      const c = Math.cos(yaw);
      const s = Math.sin(yaw);
      const corners = [
        [-0.5, -0.5, u0, v1],
        [-0.5,  0.5, u0, v0],
        [ 0.5,  0.5, u1, v0],
        [ 0.5, -0.5, u1, v1],
      ];
      const world = corners.map(([lx, lz, cu, cv]) => [lx * c + lz * s, y, -lx * s + lz * c, cu, cv]);
      for (const idx of [0, 1, 2, 0, 2, 3]) {
        const w = world[idx];
        pos.push(w[0], w[1], w[2]);
        norm.push(0, 1, 0);
        uv.push(w[3], w[4]);
      }
    };
    const pushClimbQuad = (dx, dz) => {
      const u0 = 2 / 3 + EPS;
      const u1 = 1 - EPS;
      const v0 = EPS;
      const v1 = 1 - EPS;
      let yaw = 0;
      if (dx === 1) yaw = -Math.PI / 2;
      else if (dx === -1) yaw = Math.PI / 2;
      else if (dz === 1) yaw = Math.PI;
      const c = Math.cos(yaw);
      const s = Math.sin(yaw);
      const ox = dx * 0.486, oz = dz * 0.486;
      const nx = s, nz = c;
      const corners = [
        [-0.5,  0.5, u0, v1],
        [-0.5, -0.5, u0, v0],
        [ 0.5, -0.5, u1, v0],
        [ 0.5,  0.5, u1, v1],
      ];
      const world = corners.map(([lx, ly, cu, cv]) => [ox + lx * c, ly, oz - lx * s, cu, cv]);
      for (const idx of [0, 1, 2, 0, 2, 3]) {
        const w = world[idx];
        pos.push(w[0], w[1], w[2]);
        norm.push(nx, 0, nz);
        uv.push(w[3], w[4]);
      }
    };

    if (showDot) pushFlatQuad(-0.4860, 0, 0);
    const dirs = [
      { dx: 1, dz: 0, yaw: 0 },
      { dx: -1, dz: 0, yaw: Math.PI },
      { dx: 0, dz: 1, yaw: -Math.PI / 2 },
      { dx: 0, dz: -1, yaw: Math.PI / 2 },
    ];
    for (let i = 0; i < 4; i++) {
      if ((armMask >> i) & 1) {
        pushFlatQuad(-0.4855 + i * 0.0004, dirs[i].yaw, 1);
      }
      if ((climbMask >> i) & 1) {
        pushClimbQuad(dirs[i].dx, dirs[i].dz);
      }
    }

    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    geo.userData.sharedGeo = true;
    this._dustGeoCache.set(key, geo);
    return geo;
  }

  _getNoteSpriteTex() {
    if (this._noteSpriteTex) return this._noteSpriteTex;
    const c = document.createElement('canvas');
    c.width = 16;
    c.height = 16;
    const ctx = c.getContext('2d');
    ctx.clearRect(0, 0, 16, 16);
    // Crisp 8-bit Minecraft musical eighth-note pixel bitmap (white so SpriteMaterial.color tints cleanly)
    const drawPx = (x, y, w, h, col = '#ffffff') => { ctx.fillStyle = col; ctx.fillRect(x, y, w, h); };
    drawPx(6, 2, 7, 2);
    drawPx(6, 4, 2, 8);
    drawPx(11, 3, 2, 7);
    drawPx(3, 10, 5, 4);
    drawPx(4, 9, 4, 1);
    drawPx(8, 8, 5, 4);
    drawPx(9, 7, 4, 1);
    // Subtle pixel highlight
    drawPx(4, 11, 2, 1, '#e2e8f0');
    drawPx(9, 9, 2, 1, '#e2e8f0');
    const tex = new THREE.CanvasTexture(c);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.NearestFilter;
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.generateMipmaps = false;
    this._noteSpriteTex = tex;
    return tex;
  }

  _spawnNoteParticle(wx, wy, wz, note = 0) {
    if (this._noteParticles.length >= 64) {
      const oldest = this._noteParticles.shift();
      if (oldest) {
        this.fxGroup.remove(oldest.sprite);
        oldest.sprite.material.dispose();
      }
    }
    const hex = notePitchHex(note);
    const mat = new THREE.SpriteMaterial({
      map: this._getNoteSpriteTex(),
      color: hex,
      transparent: true,
      opacity: 0.96,
      depthWrite: false,
    });
    const sp = new THREE.Sprite(mat);
    sp.position.set(wx, wy, wz);
    sp.scale.set(0.46, 0.46, 1);
    sp.renderOrder = 6;
    this.fxGroup.add(sp);
    this._noteParticles.push({ sprite: sp, age: 0, life: 1.05, vy: 0.78 });
    this.requestRender();
  }

  _getBeaconBeamTex() {
    if (this._beaconBeamTex) return this._beaconBeamTex;
    // Crisp procedural Minecraft-style vertical glowing beacon beam texture (zero network 404s!)
    const c = document.createElement('canvas');
    c.width = 16;
    c.height = 64;
    const ctx = c.getContext('2d');
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, 16, 64);
    for (let y = 0; y < 64; y++) {
      const wave = Math.sin((y / 64) * Math.PI * 4) * 0.14 + 0.86;
      const v = Math.round(215 + 40 * wave);
      ctx.fillStyle = `rgb(${v},${v},255)`;
      ctx.fillRect(0, y, 16, 1);
      ctx.fillStyle = `rgba(255,255,255,${0.32 + 0.28 * wave})`;
      ctx.fillRect(4, y, 8, 1);
      if (y % 8 < 4) {
        ctx.fillStyle = 'rgba(200,235,255,0.22)';
        ctx.fillRect(1, y, 2, 1);
        ctx.fillRect(13, y, 2, 1);
      }
    }
    const tex = new THREE.CanvasTexture(c);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.NearestFilter;
    tex.wrapS = THREE.RepeatWrapping;
    tex.wrapT = THREE.RepeatWrapping;
    tex.repeat.set(1, 6);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.generateMipmaps = false;
    this._beaconBeamTex = tex;
    return tex;
  }

  _getBeaconBeamOuterTex() {
    if (this._beaconBeamOuterTex) return this._beaconBeamOuterTex;
    const base = this._getBeaconBeamTex();
    const tex = new THREE.CanvasTexture(base.image);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.NearestFilter;
    tex.wrapS = THREE.RepeatWrapping;
    tex.wrapT = THREE.RepeatWrapping;
    tex.repeat.set(1, 4);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.generateMipmaps = false;
    this._beaconBeamOuterTex = tex;
    return tex;
  }

  _getBreezeWindResources() {
    if (!this._breezeWindGeos) {
      const specs = [
        [0.46, 0.36, 0.34, 0.98],
        [0.36, 0.25, 0.34, 0.64],
        [0.24, 0.12, 0.32, 0.30],
      ];
      this._breezeWindGeos = specs.map(([rt, rb, h, y]) => {
        const g = new THREE.CylinderGeometry(rt, rb, h, 4, 1, true);
        g.rotateY(Math.PI / 4);
        g.userData.sharedGeo = true;
        return { geo: g, y };
      });
    }
    if (!this._breezeWindMat) {
      const entry = this.textures.getTexture('mob_breeze_wind');
      const tex = entry.tex;
      tex.wrapS = THREE.RepeatWrapping;
      tex.wrapT = THREE.ClampToEdgeWrapping;
      tex.repeat.set(2, 1);
      tex.needsUpdate = true;
      this._breezeWindTex = tex;
      const mat = new THREE.MeshStandardMaterial({
        map: tex,
        transparent: true,
        opacity: 0.80,
        depthWrite: false,
        side: THREE.DoubleSide,
        emissive: 0xbae6fd,
        emissiveIntensity: 0.34,
        roughness: 0.4,
      });
      mat.userData.shared = true;
      this._breezeWindMat = mat;
    }
    if (!this._breezeEyesMat) {
      const entry = this.textures.getTexture('mob_breeze_eyes');
      const mat = new THREE.MeshBasicMaterial({
        map: entry.tex,
        transparent: true,
        depthWrite: false,
        polygonOffset: true,
        polygonOffsetFactor: -2,
      });
      mat.userData.shared = true;
      this._breezeEyesMat = mat;
    }
    return {
      geos: this._breezeWindGeos,
      windMat: this._breezeWindMat,
      eyesMat: this._breezeEyesMat,
    };
  }

  _getSignTextMat(frontText, dyeColor = 'black', glowing = false) {
    const rawLines = Array.isArray(frontText)
      ? frontText
      : (Array.isArray(frontText?.messages) ? frontText.messages : []);
    const lines = [0, 1, 2, 3].map((i) => parsePlainTextLine(rawLines[i] ?? '').slice(0, 22));
    if (!lines.some((s) => s.trim().length > 0)) return null;
    const colorName = String(dyeColor || frontText?.color || 'black').toLowerCase().replace(/^minecraft:/, '');
    const isGlow = !!(glowing || frontText?.has_glowing_text || frontText?.is_glowing_text);
    const cacheKey = `${colorName}|${isGlow ? 1 : 0}|${lines.join('\n')}`;
    const cached = this._signTextMatCache.get(cacheKey);
    if (cached) {
      this._signTextMatCache.delete(cacheKey);
      this._signTextMatCache.set(cacheKey, cached);
      return cached;
    }

    const SIGN_DYE_HEX = {
      black: '#111114', white: '#f5f5f5', orange: '#f9801d', magenta: '#c74ebd',
      light_blue: '#3ab3da', yellow: '#fed83d', lime: '#80c71f', pink: '#f38baa',
      gray: '#474f52', light_gray: '#9d9d97', cyan: '#169c9c', purple: '#8932b8',
      blue: '#3c44aa', brown: '#835432', green: '#5e7c16', red: '#b02e26',
    };
    const SIGN_GLOW_OUTLINE = {
      black: '#f0ebcc', white: '#666666', orange: '#6b3204', magenta: '#52144d',
      light_blue: '#0f4c63', yellow: '#665200', lime: '#2b4a06', pink: '#6b2540',
      gray: '#1a1e20', light_gray: '#40403e', cyan: '#084242', purple: '#360e4d',
      blue: '#161b4d', brown: '#361f0e', green: '#233006', red: '#4a0f0c',
    };

    const canvas = document.createElement('canvas');
    canvas.width = 256;
    canvas.height = 128;
    const ctx = canvas.getContext('2d');
    ctx.clearRect(0, 0, 256, 128);
    ctx.font = '700 24px ui-monospace, SFMono-Regular, Menlo, monospace';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const fillCol = SIGN_DYE_HEX[colorName] || '#111114';
    const haloCol = SIGN_GLOW_OUTLINE[colorName] || '#f0ebcc';
    for (let i = 0; i < 4; i++) {
      const txt = lines[i];
      if (!txt) continue;
      const y = 20 + i * 29;
      if (isGlow) {
        ctx.lineWidth = 5;
        ctx.lineJoin = 'round';
        ctx.strokeStyle = haloCol;
        ctx.strokeText(txt, 128, y, 240);
      }
      ctx.fillStyle = fillCol;
      ctx.fillText(txt, 128, y, 240);
    }
    const tex = new THREE.CanvasTexture(canvas);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.minFilter = THREE.LinearFilter;
    tex.magFilter = THREE.LinearFilter;
    tex.generateMipmaps = false;

    const mat = isGlow
      ? new THREE.MeshBasicMaterial({
          map: tex, transparent: true, depthWrite: false,
          polygonOffset: true, polygonOffsetFactor: -2,
        })
      : new THREE.MeshStandardMaterial({
          map: tex, transparent: true, depthWrite: false, roughness: 0.9,
          polygonOffset: true, polygonOffsetFactor: -2,
        });
    mat.userData.shared = true;
    this._signTextMatCache.set(cacheKey, mat);
    if (this._signTextMatCache.size > 128) {
      const oldestKey = this._signTextMatCache.keys().next().value;
      const oldMat = this._signTextMatCache.get(oldestKey);
      this._signTextMatCache.delete(oldestKey);
      if (oldMat) {
        if (oldMat.map) oldMat.map.dispose();
        oldMat.dispose();
      }
    }
    return mat;
  }

  _redrawFireballSpriteMat(rec) {
    if (!rec?.canvas || !rec?.tex) return;
    const { canvas, reflected } = rec;
    const ctx = canvas.getContext('2d');
    ctx.clearRect(0, 0, 64, 64);
    // Radial fiery glow halo (blazing gold/white starburst when fireball_reflected=true!)
    const g = ctx.createRadialGradient(32, 32, 6, 32, 32, 31);
    if (reflected) {
      g.addColorStop(0.0, 'rgba(255, 255, 255, 0.98)');
      g.addColorStop(0.42, 'rgba(254, 240, 138, 0.82)');
      g.addColorStop(0.75, 'rgba(251, 191, 36, 0.38)');
      g.addColorStop(1.0, 'rgba(251, 146, 60, 0.0)');
    } else {
      g.addColorStop(0.0, 'rgba(254, 215, 170, 0.82)');
      g.addColorStop(0.50, 'rgba(249, 115, 22, 0.50)');
      g.addColorStop(1.0, 'rgba(234, 88, 12, 0.0)');
    }
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 64, 64);
    if (reflected) {
      // Crisp white-gold specular flare diamond rays
      ctx.fillStyle = 'rgba(255, 255, 255, 0.85)';
      ctx.beginPath();
      ctx.moveTo(32, 3); ctx.lineTo(37, 27); ctx.lineTo(61, 32); ctx.lineTo(37, 37);
      ctx.lineTo(32, 61); ctx.lineTo(27, 37); ctx.lineTo(3, 32); ctx.lineTo(27, 27);
      ctx.closePath();
      ctx.fill();
    }
    const entry = this.textures?.getTexture('item_fire_charge');
    if (entry?.canvas) {
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(entry.canvas, 14, 14, 36, 36);
    }
    if (reflected) {
      ctx.strokeStyle = 'rgba(255, 255, 255, 0.9)';
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(32, 32, 18, 0, Math.PI * 2);
      ctx.stroke();
    }
    rec.tex.needsUpdate = true;
  }

  _getFireballSpriteMat(reflected = false) {
    const slot = reflected ? 'reflected' : 'normal';
    if (this._fireballSpriteMats[slot]) return this._fireballSpriteMats[slot].mat;
    const canvas = document.createElement('canvas');
    canvas.width = 64;
    canvas.height = 64;
    const tex = new THREE.CanvasTexture(canvas);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.LinearFilter;
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.generateMipmaps = false;
    const mat = new THREE.SpriteMaterial({
      map: tex,
      transparent: true,
      depthWrite: false,
    });
    mat.userData.shared = true;
    const rec = { canvas, tex, mat, reflected: !!reflected };
    this._fireballSpriteMats[slot] = rec;
    this._redrawFireballSpriteMat(rec);
    return mat;
  }

  _renderBannerPatternCanvas(baseColor = 'white', patterns = []) {
    const baseKey = String(baseColor || 'white').toLowerCase().replace(/^minecraft:/, '');
    const list = Array.isArray(patterns) ? patterns : [];
    const hexToCss = (name) => {
      const hex = SHEEP_WOOL_HEX[String(name || 'white').toLowerCase().replace(/^minecraft:/, '')] ?? 0xffffff;
      return '#' + hex.toString(16).padStart(6, '0');
    };

    const W = 64, H = 128;
    const canvas = document.createElement('canvas');
    canvas.width = W;
    canvas.height = H;
    const ctx = canvas.getContext('2d');
    ctx.imageSmoothingEnabled = false;
    ctx.fillStyle = hexToCss(baseKey);
    ctx.fillRect(0, 0, W, H);
    ctx.fillStyle = 'rgba(0,0,0,0.06)';
    for (let y = 0; y < H; y += 4) {
      for (let x = (y % 8 === 0 ? 0 : 2); x < W; x += 4) ctx.fillRect(x, y, 2, 2);
    }

    for (let i = 0; i < list.length; i++) {
      const p = list[i];
      if (!p) continue;
      const pat = String(p.pattern || '').toLowerCase().replace(/^minecraft:/, '');
      const col = hexToCss(p.color || 'white');
      ctx.save();
      ctx.fillStyle = col;
      ctx.strokeStyle = col;
      if (pat === 'stripe_bottom') ctx.fillRect(0, H * 0.75, W, H * 0.25);
      else if (pat === 'stripe_top') ctx.fillRect(0, 0, W, H * 0.25);
      else if (pat === 'stripe_left') ctx.fillRect(0, 0, W * 0.28, H);
      else if (pat === 'stripe_right') ctx.fillRect(W * 0.72, 0, W * 0.28, H);
      else if (pat === 'stripe_center') ctx.fillRect(W * 0.36, 0, W * 0.28, H);
      else if (pat === 'stripe_middle') ctx.fillRect(0, H * 0.40, W, H * 0.20);
      else if (pat === 'small_stripes') {
        for (let sx = 0; sx < W; sx += 16) ctx.fillRect(sx, 0, 8, H);
      } else if (pat === 'stripe_downright') {
        ctx.lineWidth = 14;
        ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(W, H); ctx.stroke();
      } else if (pat === 'stripe_downleft') {
        ctx.lineWidth = 14;
        ctx.beginPath(); ctx.moveTo(W, 0); ctx.lineTo(0, H); ctx.stroke();
      } else if (pat === 'cross') {
        ctx.lineWidth = 12;
        ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(W, H); ctx.moveTo(W, 0); ctx.lineTo(0, H); ctx.stroke();
      } else if (pat === 'straight_cross') {
        ctx.fillRect(W * 0.38, 0, W * 0.24, H);
        ctx.fillRect(0, H * 0.41, W, H * 0.18);
      } else if (pat === 'diagonal_left') {
        ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(W, 0); ctx.lineTo(0, H); ctx.closePath(); ctx.fill();
      } else if (pat === 'diagonal_up_right') {
        ctx.beginPath(); ctx.moveTo(W, 0); ctx.lineTo(W, H); ctx.lineTo(0, H); ctx.closePath(); ctx.fill();
      } else if (pat === 'diagonal_right') {
        ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(W, 0); ctx.lineTo(W, H); ctx.closePath(); ctx.fill();
      } else if (pat === 'diagonal_up_left') {
        ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(0, H); ctx.lineTo(W, H); ctx.closePath(); ctx.fill();
      } else if (pat === 'half_vertical') ctx.fillRect(0, 0, W * 0.5, H);
      else if (pat === 'half_vertical_right') ctx.fillRect(W * 0.5, 0, W * 0.5, H);
      else if (pat === 'half_horizontal') ctx.fillRect(0, 0, W, H * 0.5);
      else if (pat === 'half_horizontal_bottom') ctx.fillRect(0, H * 0.5, W, H * 0.5);
      else if (pat === 'square_bottom_left') ctx.fillRect(0, H * 0.72, W * 0.45, H * 0.28);
      else if (pat === 'square_bottom_right') ctx.fillRect(W * 0.55, H * 0.72, W * 0.45, H * 0.28);
      else if (pat === 'square_top_left') ctx.fillRect(0, 0, W * 0.45, H * 0.28);
      else if (pat === 'square_top_right') ctx.fillRect(W * 0.55, 0, W * 0.45, H * 0.28);
      else if (pat === 'triangle_bottom') {
        ctx.beginPath(); ctx.moveTo(0, H); ctx.lineTo(W * 0.5, H * 0.55); ctx.lineTo(W, H); ctx.closePath(); ctx.fill();
      } else if (pat === 'triangle_top') {
        ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(W * 0.5, H * 0.45); ctx.lineTo(W, 0); ctx.closePath(); ctx.fill();
      } else if (pat === 'triangles_bottom') {
        for (let tx = 0; tx < W; tx += 16) {
          ctx.beginPath(); ctx.moveTo(tx, H); ctx.lineTo(tx + 8, H - 16); ctx.lineTo(tx + 16, H); ctx.closePath(); ctx.fill();
        }
      } else if (pat === 'triangles_top') {
        for (let tx = 0; tx < W; tx += 16) {
          ctx.beginPath(); ctx.moveTo(tx, 0); ctx.lineTo(tx + 8, 16); ctx.lineTo(tx + 16, 0); ctx.closePath(); ctx.fill();
        }
      } else if (pat === 'border' || pat === 'curly_border') {
        ctx.lineWidth = 10;
        ctx.strokeRect(5, 5, W - 10, H - 10);
        if (pat === 'curly_border') {
          for (let y = 10; y < H - 10; y += 16) { ctx.fillRect(6, y, 6, 8); ctx.fillRect(W - 12, y, 6, 8); }
        }
      } else if (pat === 'bricks') {
        ctx.globalAlpha = 0.72;
        for (let y = 0; y < H; y += 16) {
          const off = (y % 32 === 0) ? 0 : 12;
          for (let x = -12; x < W; x += 24) ctx.fillRect(x + off, y, 20, 12);
        }
      } else if (pat === 'rhombus') {
        ctx.beginPath();
        ctx.moveTo(W * 0.5, H * 0.20); ctx.lineTo(W * 0.88, H * 0.50);
        ctx.lineTo(W * 0.5, H * 0.80); ctx.lineTo(W * 0.12, H * 0.50);
        ctx.closePath(); ctx.fill();
      } else if (pat === 'circle') {
        ctx.beginPath(); ctx.arc(W * 0.5, H * 0.5, W * 0.30, 0, Math.PI * 2); ctx.fill();
      } else if (pat === 'gradient' || pat === 'gradient_up') {
        const g = ctx.createLinearGradient(0, pat === 'gradient' ? 0 : H, 0, pat === 'gradient' ? H : 0);
        g.addColorStop(0, col);
        g.addColorStop(1, 'rgba(0,0,0,0)');
        ctx.fillStyle = g;
        ctx.fillRect(0, 0, W, H);
      } else if (pat === 'creeper') {
        ctx.fillRect(14, 34, 14, 14); ctx.fillRect(36, 34, 14, 14);
        ctx.fillRect(24, 48, 16, 16);
        ctx.fillRect(18, 56, 8, 22); ctx.fillRect(38, 56, 8, 22);
        ctx.fillRect(24, 62, 16, 10);
      } else if (pat === 'skull') {
        ctx.fillRect(16, 26, 32, 28);
        ctx.clearRect(20, 36, 8, 8); ctx.clearRect(36, 36, 8, 8);
        ctx.fillRect(24, 54, 16, 10);
        ctx.lineWidth = 6;
        ctx.beginPath(); ctx.moveTo(14, 66); ctx.lineTo(50, 92); ctx.moveTo(50, 66); ctx.lineTo(14, 92); ctx.stroke();
      } else if (pat === 'flower') {
        ctx.fillRect(24, 46, 16, 16);
        ctx.fillRect(24, 24, 16, 18); ctx.fillRect(24, 66, 16, 18);
        ctx.fillRect(8, 46, 14, 16); ctx.fillRect(42, 46, 14, 16);
        ctx.fillRect(14, 32, 10, 12); ctx.fillRect(40, 32, 10, 12);
        ctx.fillRect(14, 64, 10, 12); ctx.fillRect(40, 64, 10, 12);
      } else if (pat === 'ominous' || pat === 'illager') {
        ctx.fillStyle = '#383c42';
        ctx.fillRect(12, 22, 40, 56);
        ctx.fillStyle = '#9ca3af';
        ctx.fillRect(16, 28, 32, 10);
        ctx.fillStyle = '#111827';
        ctx.fillRect(16, 38, 32, 6);
        ctx.fillStyle = '#22d3ee';
        ctx.fillRect(18, 46, 10, 8); ctx.fillRect(36, 46, 10, 8);
        ctx.fillStyle = '#6b7280';
        ctx.fillRect(27, 52, 10, 20);
      } else {
        ctx.beginPath(); ctx.arc(W * 0.5, H * 0.5, 18, 0, Math.PI * 2); ctx.lineWidth = 6; ctx.stroke();
        ctx.fillRect(W * 0.5 - 6, H * 0.5 - 6, 12, 12);
      }
      ctx.restore();
    }
    return canvas;
  }

  _getBannerAtlasTileKey(baseColor = 'white', patterns = []) {
    if (!this.chunkAtlas?.registerCanvasTile) return null;
    const baseKey = String(baseColor || 'white').toLowerCase().replace(/^minecraft:/, '');
    const list = Array.isArray(patterns) ? patterns : [];
    const sig = `${baseKey}|${list.map((p) => `${p?.pattern || ''}:${p?.color || 'white'}`).join(',')}`;
    const existing = this._bannerAtlasKeyCache.get(sig);
    if (existing) return existing;
    // Short deterministic FNV-1a hex suffix
    let h = 2166136261 >>> 0;
    for (let i = 0; i < sig.length; i++) {
      h ^= sig.charCodeAt(i);
      h = Math.imul(h, 16777619) >>> 0;
    }
    const texKey = `banner_pat_${baseKey}_${h.toString(16)}`;
    const canvas = this._renderBannerPatternCanvas(baseKey, list);
    const tile = this.chunkAtlas.registerCanvasTile(texKey, canvas);
    if (!tile) return null;
    this._bannerAtlasKeyCache.set(sig, texKey);
    return texKey;
  }

  _getBannerPatternMat(baseColor = 'white', patterns = []) {
    const baseKey = String(baseColor || 'white').toLowerCase().replace(/^minecraft:/, '');
    const list = Array.isArray(patterns) ? patterns : [];
    const cacheKey = `${baseKey}|${list.map((p) => `${p.pattern || ''}:${p.color || 'white'}`).join(',')}`;
    const cached = this._bannerPatternMatCache.get(cacheKey);
    if (cached) {
      this._bannerPatternMatCache.delete(cacheKey);
      this._bannerPatternMatCache.set(cacheKey, cached);
      return cached;
    }

    const canvas = this._renderBannerPatternCanvas(baseKey, list);
    const tex = new THREE.CanvasTexture(canvas);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.NearestFilter;
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.generateMipmaps = false;
    const mat = new THREE.MeshStandardMaterial({ map: tex, roughness: 0.88, metalness: 0.02 });
    mat.userData.shared = true;
    this._bannerPatternMatCache.set(cacheKey, mat);
    if (this._bannerPatternMatCache.size > 128) {
      const oldestKey = this._bannerPatternMatCache.keys().next().value;
      const oldMat = this._bannerPatternMatCache.get(oldestKey);
      this._bannerPatternMatCache.delete(oldestKey);
      if (oldMat) {
        if (oldMat.map) oldMat.map.dispose();
        oldMat.dispose();
      }
    }
    return mat;
  }

  _buildAtlasBoxesGeo(boxes) {
    const pos = [];
    const norm = [];
    const uv = [];
    const col = [];
    const su = [-1, 1, 1, -1];
    const sv = [-1, -1, 1, 1];
    const EPS = 0.0004;
    for (let bi = 0; bi < boxes.length; bi++) {
      const b = boxes[bi];
      const hx = b.w * 0.5, hy = b.h * 0.5, hz = b.d * 0.5;
      const cx = b.x || 0, cy = b.y || 0, cz = b.z || 0;
      const faces = b.faces;
      for (let fi = 0; fi < 6; fi++) {
        const f = CUBE_FACES[fi];
        const texKey = Array.isArray(faces) ? faces[fi] : faces;
        if (!texKey) continue;
        const tile = this.chunkAtlas ? this.chunkAtlas.getTile(texKey) : null;
        const u0 = tile ? tile.u0 + EPS : 0;
        const u1 = tile ? tile.u1 - EPS : 1;
        const v0 = tile ? tile.v0 + EPS : 0;
        const v1 = tile ? tile.v1 - EPS : 1;
        const faceUV = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        const shade = worldNormalShade(f.n);
        const pts = [];
        for (let c = 0; c < 4; c++) {
          const pu = su[c], pv = sv[c];
          pts.push([
            cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
            cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
            cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
          ]);
        }
        for (const idx of [0, 1, 2, 0, 2, 3]) {
          pos.push(pts[idx][0], pts[idx][1], pts[idx][2]);
          norm.push(f.n[0], f.n[1], f.n[2]);
          uv.push(faceUV[idx][0], faceUV[idx][1]);
          col.push(shade, shade, shade);
        }
      }
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    geo.userData.sharedGeo = true;
    return geo;
  }

  _getMinecartHullResources() {
    if (!this._minecartHullSheet) {
      this._minecartHullSheet = createCompositeTexture(THREE, this.textures, 32, 32, [
        { kind: 'minecart_bottom', x: 0, y: 0, w: 32, h: 16 },
        { kind: 'minecart_side', x: 0, y: 16, w: 32, h: 16 },
      ]);
    }
    if (!this._minecartHullMat) {
      this._minecartHullMat = new THREE.MeshStandardMaterial({
        map: this._minecartHullSheet.tex,
        roughness: 0.45,
        metalness: 0.25,
        vertexColors: true,
      });
      this._minecartHullMat.userData.shared = true;
    }
    let hullGeo = this._minecartGeoCache.get('hull');
    if (!hullGeo) {
      const boxes = [
        { w: 0.88, h: 0.08, d: 0.70, x: 0, y: 0.10, z: 0, bottom: true },
        { w: 0.88, h: 0.42, d: 0.08, x: 0, y: 0.31, z: 0.31, bottom: false },
        { w: 0.88, h: 0.42, d: 0.08, x: 0, y: 0.31, z: -0.31, bottom: false },
        { w: 0.08, h: 0.42, d: 0.54, x: 0.40, y: 0.31, z: 0, bottom: false },
        { w: 0.08, h: 0.42, d: 0.54, x: -0.40, y: 0.31, z: 0, bottom: false },
        { w: 0.76, h: 0.06, d: 0.54, x: 0, y: 0.15, z: 0, bottom: true },
        { w: 0.16, h: 0.12, d: 0.06, x: -0.26, y: 0.06, z: -0.30, bottom: false },
        { w: 0.16, h: 0.12, d: 0.06, x: -0.26, y: 0.06, z: 0.30, bottom: false },
        { w: 0.16, h: 0.12, d: 0.06, x: 0.26, y: 0.06, z: -0.30, bottom: false },
        { w: 0.16, h: 0.12, d: 0.06, x: 0.26, y: 0.06, z: 0.30, bottom: false },
      ];
      const pos = [], norm = [], uv = [], col = [];
      const su = [-1, 1, 1, -1], sv = [-1, -1, 1, 1];
      const EPS = 0.004;
      for (const b of boxes) {
        const hx = b.w * 0.5, hy = b.h * 0.5, hz = b.d * 0.5;
        const v0 = b.bottom ? (0.5 + EPS) : EPS;
        const v1 = b.bottom ? (1.0 - EPS) : (0.5 - EPS);
        const u0 = EPS, u1 = 1.0 - EPS;
        const faceUV = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        for (let fi = 0; fi < 6; fi++) {
          const f = CUBE_FACES[fi];
          const shade = worldNormalShade(f.n);
          const pts = [];
          for (let c = 0; c < 4; c++) {
            const pu = su[c], pv = sv[c];
            pts.push([
              b.x + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
              b.y + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
              b.z + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
            ]);
          }
          for (const idx of [0, 1, 2, 0, 2, 3]) {
            pos.push(pts[idx][0], pts[idx][1], pts[idx][2]);
            norm.push(f.n[0], f.n[1], f.n[2]);
            uv.push(faceUV[idx][0], faceUV[idx][1]);
            col.push(shade, shade, shade);
          }
        }
      }
      hullGeo = new THREE.BufferGeometry();
      hullGeo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
      hullGeo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
      hullGeo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
      hullGeo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
      hullGeo.computeBoundingBox();
      hullGeo.computeBoundingSphere();
      hullGeo.userData.sharedGeo = true;
      this._minecartGeoCache.set('hull', hullGeo);
    }
    return { geo: hullGeo, mat: this._minecartHullMat };
  }

  _getMinecartPayloadResources(variant, flash = false, fuelLit = false, cargoTier = 'empty') {
    const effTier = variant === 'furnace' ? (fuelLit ? 'lit' : 'empty') : (variant === 'hopper' || variant === 'chest' ? (cargoTier || 'empty') : 'empty');
    const cacheKey = `${variant}:${effTier}`;
    let geo = this._minecartGeoCache.get(cacheKey);
    if (!geo) {
      if (variant === 'hopper') {
        const boxes = [
          { w: 0.64, h: 0.18, d: 0.07, x: 0, y: 0.55, z: 0.235, faces: 'hopper' },
          { w: 0.64, h: 0.18, d: 0.07, x: 0, y: 0.55, z: -0.235, faces: 'hopper' },
          { w: 0.07, h: 0.18, d: 0.40, x: 0.285, y: 0.55, z: 0, faces: 'hopper' },
          { w: 0.07, h: 0.18, d: 0.40, x: -0.285, y: 0.55, z: 0, faces: 'hopper' },
          { w: 0.50, h: 0.08, d: 0.40, x: 0, y: 0.54, z: 0, faces: 'hopper_inside' },
          { w: 0.42, h: 0.20, d: 0.38, x: 0, y: 0.36, z: 0, faces: 'hopper' },
        ];
        if (effTier === 'partial') {
          // Elevated item-bed layer inside loaded hopper minecart (merged -> still 2 draw calls!)
          boxes.push({ w: 0.46, h: 0.06, d: 0.36, x: 0, y: 0.595, z: 0, faces: 'barrel_top' });
        } else if (effTier === 'full') {
          // Full elevated item-bed + gleaming gold/mineral crest inside full hopper minecart
          boxes.push(
            { w: 0.48, h: 0.08, d: 0.38, x: 0, y: 0.625, z: 0, faces: 'barrel_top' },
            { w: 0.26, h: 0.05, d: 0.22, x: 0, y: 0.67, z: 0, faces: 'gold_block' },
          );
        }
        geo = this._buildAtlasBoxesGeo(boxes);
      } else if (variant === 'chest') {
        if (!this._chestCartSheet) {
          this._chestCartSheet = createCompositeTexture(THREE, this.textures, 64, 16, [
            { kind: 'chest_side', x: 0, y: 0, w: 16, h: 16 },
            { kind: 'chest_top', x: 16, y: 0, w: 16, h: 16 },
            { kind: 'chest_front', x: 32, y: 0, w: 16, h: 16 },
            { kind: 'gold_block', x: 48, y: 0, w: 16, h: 16 },
          ]);
        }
        if (!this._chestCartMat) {
          this._chestCartMat = new THREE.MeshStandardMaterial({
            map: this._chestCartSheet.tex,
            roughness: 0.84,
            metalness: 0.04,
            vertexColors: true,
          });
          this._chestCartMat.userData.shared = true;
        }
        const pos = [], norm = [], uv = [], col = [];
        const su = [-1, 1, 1, -1], sv = [-1, -1, 1, 1];
        const EPS = 0.002;
        const emitChestBox = (cx, cy, cz, hx, hy, hz, faceTile) => {
          for (let fi = 0; fi < 6; fi++) {
            const f = CUBE_FACES[fi];
            const ti = faceTile[fi];
            const u0 = ti / 4 + EPS, u1 = (ti + 1) / 4 - EPS, v0 = EPS, v1 = 1 - EPS;
            const faceUV = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
            const shade = worldNormalShade(f.n);
            const pts = [];
            for (let c = 0; c < 4; c++) {
              const pu = su[c], pv = sv[c];
              pts.push([
                cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
                cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
                cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
              ]);
            }
            for (const idx of [0, 1, 2, 0, 2, 3]) {
              pos.push(pts[idx][0], pts[idx][1], pts[idx][2]);
              norm.push(f.n[0], f.n[1], f.n[2]);
              uv.push(faceUV[idx][0], faceUV[idx][1]);
              col.push(shade, shade, shade);
            }
          }
        };
        emitChestBox(0, 0.46, 0, 0.31, 0.27, 0.27, [0, 0, 1, 1, 2, 0]);
        if (effTier === 'partial' || effTier === 'full') {
          // Protruding gleaming brass latch on loaded chest minecart
          emitChestBox(0, 0.50, 0.285, 0.045, 0.075, 0.025, [3, 3, 3, 3, 3, 3]);
        }
        if (effTier === 'full') {
          // Full-band golden telemetry rim collar around upper chest lid
          emitChestBox(0, 0.74, 0, 0.32, 0.022, 0.28, [3, 3, 3, 3, 3, 3]);
        }
        geo = new THREE.BufferGeometry();
        geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
        geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
        geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
        geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
        geo.computeBoundingBox();
        geo.computeBoundingSphere();
        geo.userData.sharedGeo = true;
      } else if (variant === 'tnt') {
        geo = this._buildAtlasBoxesGeo([
          { w: 0.62, h: 0.54, d: 0.54, x: 0, y: 0.46, z: 0, faces: ['tnt_side', 'tnt_side', 'tnt_top', 'tnt_bottom', 'tnt_side', 'tnt_side'] },
        ]);
      } else if (variant === 'furnace') {
        const frontTex = fuelLit ? 'furnace_on' : 'furnace';
        const boxes = [
          { w: 0.62, h: 0.54, d: 0.54, x: 0, y: 0.46, z: 0, faces: [frontTex, 'furnace_side', 'furnace_top', 'furnace_top', 'furnace_side', 'furnace_side'] },
        ];
        if (fuelLit) {
          boxes.push({ w: 0.02, h: 0.16, d: 0.30, x: 0.315, y: 0.36, z: 0, faces: 'magma_block' });
        }
        geo = this._buildAtlasBoxesGeo(boxes);
      } else {
        return null;
      }
      this._minecartGeoCache.set(cacheKey, geo);
    }
    if (variant === 'chest') {
      if (!this._chestCartMat) return null;
      return { geo, mat: this._chestCartMat };
    }
    const matOpts = variant === 'tnt' && flash
      ? { emissive: 0xffffff, emissiveIntensity: 0.45 }
      : (variant === 'furnace' && fuelLit
        ? { emissive: 0xff7722, emissiveIntensity: 0.36 }
        : {});
    return { geo, mat: this._makeAtlasMat(1, 1.0, matOpts) };
  }

  _getMinecartPayloadMesh(variant, flash = false, fuelLit = false, cargoTier = 'empty') {
    const res = this._getMinecartPayloadResources(variant, flash, fuelLit, cargoTier);
    if (!res) return null;
    const mesh = new THREE.Mesh(res.geo, res.mat);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    return mesh;
  }

  /**
   * Reorders the 6 face quads of unit BoxGeometry so faces sharing the same material slot are contiguous,
   * reducing 6 WebGL draw groups down to K unique groups (e.g. K=2 for mob heads & Slime inner core!).
   */
  _getGroupedUnitBoxGeo(groupIds) {
    const key = groupIds.join(',');
    const cached = this._groupedBoxGeoCache.get(key);
    if (cached) return cached;
    const srcIdx = this.geoCube.index.array;
    const buckets = new Map();
    for (let fi = 0; fi < 6; fi++) {
      const gid = groupIds[fi];
      let arr = buckets.get(gid);
      if (!arr) { arr = []; buckets.set(gid, arr); }
      const base = fi * 6;
      for (let k = 0; k < 6; k++) arr.push(srcIdx[base + k]);
    }
    const newIdx = new Uint16Array(36);
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', this.geoCube.getAttribute('position'));
    geo.setAttribute('normal', this.geoCube.getAttribute('normal'));
    geo.setAttribute('uv', this.geoCube.getAttribute('uv'));
    let cursor = 0;
    const sortedGids = Array.from(buckets.keys()).sort((a, b) => a - b);
    for (let gi = 0; gi < sortedGids.length; gi++) {
      const gid = sortedGids[gi];
      const arr = buckets.get(gid);
      for (let k = 0; k < arr.length; k++) newIdx[cursor + k] = arr[k];
      geo.addGroup(cursor, arr.length, gid);
      cursor += arr.length;
    }
    geo.setIndex(new THREE.BufferAttribute(newIdx, 1));
    geo.boundingBox = this.geoCube.boundingBox || (this.geoCube.computeBoundingBox(), this.geoCube.boundingBox);
    geo.boundingSphere = this.geoCube.boundingSphere || (this.geoCube.computeBoundingSphere(), this.geoCube.boundingSphere);
    geo.userData.sharedGeo = true;
    this._groupedBoxGeoCache.set(key, geo);
    return geo;
  }

  _resolveGroupedBoxResources(facesOrTex, opacity = 1.0, opts = {}) {
    if (!Array.isArray(facesOrTex)) {
      return { geo: this.geoCube, mat: this._makeStdMat(facesOrTex, opacity, opts) };
    }
    const uniqueMats = [];
    const matToSlot = new Map();
    const groupIds = new Array(6);
    for (let i = 0; i < 6; i++) {
      const m = this._makeStdMat(facesOrTex[i], opacity, opts);
      let slot = matToSlot.get(m);
      if (slot === undefined) {
        slot = uniqueMats.length;
        matToSlot.set(m, slot);
        uniqueMats.push(m);
      }
      groupIds[i] = slot;
    }
    if (uniqueMats.length === 1) {
      return { geo: this.geoCube, mat: uniqueMats[0] };
    }
    return { geo: this._getGroupedUnitBoxGeo(groupIds), mat: uniqueMats };
  }

  _makeAoCubeMesh(sixMats, bx, by, bz, isSolidAt, rotY = 0, rotZ = 0, rotX = 0, cullFn = null) {
    this._usedNeighbor = true;
    const uniqueMats = [];
    const matToSlot = new Map();
    const slotMap = new Array(6);
    for (let i = 0; i < 6; i++) {
      const m = sixMats[i];
      let slot = matToSlot.get(m);
      if (slot === undefined) {
        slot = uniqueMats.length;
        matToSlot.set(m, slot);
        uniqueMats.push(m);
      }
      slotMap[i] = slot;
    }
    const geo = buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ, rotX, cullFn, slotMap);
    if (!geo) return null;
    const mesh = new THREE.Mesh(geo, uniqueMats.length === 1 ? uniqueMats[0] : uniqueMats);
    mesh.userData.faceMatSlot = slotMap;
    return mesh;
  }

  /**
   * Cached 1-draw-call Mojang [0..16] multi-element BufferGeometry packed into the shared Chunk Texture Atlas.
   * Returns null if any texture tile cannot fit into the atlas (caller falls back to _makeMcElementsMerged).
   */
  _buildAtlasMcElemsGeo(cacheKey, elements) {
    if (cacheKey && this._atlasMcGeoCache.has(cacheKey)) {
      return this._atlasMcGeoCache.get(cacheKey);
    }
    if (!this.chunkAtlas) return null;
    const pos = [];
    const norm = [];
    const uv = [];
    const col = [];
    const su = [-1, 1, 1, -1];
    const sv = [-1, -1, 1, 1];
    const EPS = 0.0004;
    const cornerPos = [[0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]];

    for (let ei = 0; ei < elements.length; ei++) {
      const el = elements[ei];
      const [x1, y1, z1] = el.from;
      const [x2, y2, z2] = el.to;
      const cx = (x1 + x2) / 32 - 0.5;
      const cy = (y1 + y2) / 32 - 0.5;
      const cz = (z1 + z2) / 32 - 0.5;
      const hx = (x2 - x1) / 32;
      const hy = (y2 - y1) / 32;
      const hz = (z2 - z1) / 32;

      const elemRot = el.elemRot || null;
      let hasElemRot = false;
      if (elemRot && elemRot.angle) {
        hasElemRot = true;
        const rad = (elemRot.angle * Math.PI) / 180;
        if (elemRot.axis === 'x') _mcAxis.set(1, 0, 0);
        else if (elemRot.axis === 'z') _mcAxis.set(0, 0, 1);
        else _mcAxis.set(0, 1, 0);
        _mcRotMat.makeRotationAxis(_mcAxis, rad);
        const o = elemRot.origin || [8, 8, 8];
        _mcOrigin.set(o[0] / 16 - 0.5, o[1] / 16 - 0.5, o[2] / 16 - 0.5);
      }

      for (const [faceName, def] of Object.entries(el.faces || {})) {
        if (!def || !def.tex) continue;
        const f = FACE_BY_NAME[faceName];
        if (!f) continue;
        const tile = this.chunkAtlas.getTile(def.tex);
        if (!tile) return null;

        const fuv = def.uv || defaultMcFaceUV(faceName, el.from, el.to);
        const steps = ((((def.rot || 0) / 90) | 0) % 4 + 4) % 4;
        const [u1, v1, u2, v2] = fuv;
        const baseUV = [
          [u1 / 16, 1 - v2 / 16],
          [u2 / 16, 1 - v2 / 16],
          [u2 / 16, 1 - v1 / 16],
          [u1 / 16, 1 - v1 / 16],
        ];

        _mcTmpN.set(f.n[0], f.n[1], f.n[2]);
        if (hasElemRot) _mcTmpN.transformDirection(_mcRotMat);
        const shade = worldNormalShade([Math.round(_mcTmpN.x), Math.round(_mcTmpN.y), Math.round(_mcTmpN.z)]);

        for (let c = 0; c < 4; c++) {
          const pu = su[c];
          const pv = sv[c];
          _mcTmpP.set(
            cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
            cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
            cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
          );
          if (hasElemRot) _mcTmpP.sub(_mcOrigin).applyMatrix4(_mcRotMat).add(_mcOrigin);
          cornerPos[c][0] = _mcTmpP.x;
          cornerPos[c][1] = _mcTmpP.y;
          cornerPos[c][2] = _mcTmpP.z;
        }

        for (const idx of [0, 1, 2, 0, 2, 3]) {
          const cp = cornerPos[idx];
          pos.push(cp[0], cp[1], cp[2]);
          norm.push(_mcTmpN.x, _mcTmpN.y, _mcTmpN.z);
          const buv = baseUV[(idx + steps) & 3];
          const mu = Math.max(tile.u0 + EPS, Math.min(tile.u1 - EPS, tile.u0 + buv[0] * tile.span));
          const mv = Math.max(tile.v0 + EPS, Math.min(tile.v1 - EPS, tile.v0 + buv[1] * tile.span));
          uv.push(mu, mv);
          col.push(shade, shade, shade);
        }
      }
    }

    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    if (cacheKey) {
      geo.userData.sharedGeo = true;
      this._atlasMcGeoCache.set(cacheKey, geo);
    } else {
      geo.userData.disposeGeo = true;
    }
    return geo;
  }

  /**
   * Multi-group cached atlas geometry for instanced Redstone diodes & torches:
   * group 0 = base atlas geometry, optional group 1 = glowing redstone torch tips (1-2 draw calls total!).
   */
  _buildAtlasMcElemsMultiGroupGeo(cacheKey, baseElems, litElems = []) {
    if (cacheKey && this._redstoneGeoCache.has(cacheKey)) {
      return this._redstoneGeoCache.get(cacheKey);
    }
    if (!this.chunkAtlas) return null;
    const pos = [];
    const norm = [];
    const uv = [];
    const col = [];
    const su = [-1, 1, 1, -1];
    const sv = [-1, -1, 1, 1];
    const EPS = 0.0004;
    const cornerPos = [[0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]];

    const emitList = (elements) => {
      const startVert = pos.length / 3;
      for (let ei = 0; ei < elements.length; ei++) {
        const el = elements[ei];
        const [x1, y1, z1] = el.from;
        const [x2, y2, z2] = el.to;
        const cx = (x1 + x2) / 32 - 0.5;
        const cy = (y1 + y2) / 32 - 0.5;
        const cz = (z1 + z2) / 32 - 0.5;
        const hx = (x2 - x1) / 32;
        const hy = (y2 - y1) / 32;
        const hz = (z2 - z1) / 32;
        const elemRot = el.elemRot || null;
        let hasElemRot = false;
        if (elemRot && elemRot.angle) {
          hasElemRot = true;
          const rad = (elemRot.angle * Math.PI) / 180;
          if (elemRot.axis === 'x') _mcAxis.set(1, 0, 0);
          else if (elemRot.axis === 'z') _mcAxis.set(0, 0, 1);
          else _mcAxis.set(0, 1, 0);
          _mcRotMat.makeRotationAxis(_mcAxis, rad);
          const o = elemRot.origin || [8, 8, 8];
          _mcOrigin.set(o[0] / 16 - 0.5, o[1] / 16 - 0.5, o[2] / 16 - 0.5);
        }
        for (const [faceName, def] of Object.entries(el.faces || {})) {
          if (!def || !def.tex) continue;
          const f = FACE_BY_NAME[faceName];
          if (!f) continue;
          const tile = this.chunkAtlas.getTile(def.tex);
          if (!tile) return -1;
          const fuv = def.uv || defaultMcFaceUV(faceName, el.from, el.to);
          const steps = ((((def.rot || 0) / 90) | 0) % 4 + 4) % 4;
          const [u1, v1, u2, v2] = fuv;
          const baseUV = [
            [u1 / 16, 1 - v2 / 16],
            [u2 / 16, 1 - v2 / 16],
            [u2 / 16, 1 - v1 / 16],
            [u1 / 16, 1 - v1 / 16],
          ];
          _mcTmpN.set(f.n[0], f.n[1], f.n[2]);
          if (hasElemRot) _mcTmpN.transformDirection(_mcRotMat);
          const shade = worldNormalShade([Math.round(_mcTmpN.x), Math.round(_mcTmpN.y), Math.round(_mcTmpN.z)]);
          for (let c = 0; c < 4; c++) {
            const pu = su[c], pv = sv[c];
            _mcTmpP.set(
              cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
              cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
              cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
            );
            if (hasElemRot) _mcTmpP.sub(_mcOrigin).applyMatrix4(_mcRotMat).add(_mcOrigin);
            cornerPos[c][0] = _mcTmpP.x;
            cornerPos[c][1] = _mcTmpP.y;
            cornerPos[c][2] = _mcTmpP.z;
          }
          for (const idx of [0, 1, 2, 0, 2, 3]) {
            const cp = cornerPos[idx];
            pos.push(cp[0], cp[1], cp[2]);
            norm.push(_mcTmpN.x, _mcTmpN.y, _mcTmpN.z);
            const buv = baseUV[(idx + steps) & 3];
            const mu = Math.max(tile.u0 + EPS, Math.min(tile.u1 - EPS, tile.u0 + buv[0] * tile.span));
            const mv = Math.max(tile.v0 + EPS, Math.min(tile.v1 - EPS, tile.v0 + buv[1] * tile.span));
            uv.push(mu, mv);
            col.push(shade, shade, shade);
          }
        }
      }
      return (pos.length / 3) - startVert;
    };

    const baseCount = emitList(baseElems);
    if (baseCount < 0) return null;
    const litStart = pos.length / 3;
    const litCount = litElems.length ? emitList(litElems) : 0;
    if (litCount < 0) return null;

    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
    if (litCount > 0) {
      geo.addGroup(0, baseCount, 0);
      geo.addGroup(litStart, litCount, 1);
    }
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    geo.userData.sharedGeo = true;
    geo.userData.hasLitGroup = litCount > 0;
    if (cacheKey) this._redstoneGeoCache.set(cacheKey, geo);
    return geo;
  }

  _getInstancedRedstoneSpec(b, op, bx, by, bz) {
    if (!b || op <= 0.01) return null;
    if (b.waterlogged === true || b.props?.waterlogged === 'true') return null;
    const t = b.type;
    const isRail = t === 'rail' || t === 'powered_rail' || t === 'detector_rail' || t === 'activator_rail';
    const isBtn = t === 'button' || t.endsWith('_button');
    const isBulb = isCopperBulbType(t);
    if (
      t !== 'repeater' && t !== 'comparator' && t !== 'torch' && t !== 'dust' &&
      !isRail && t !== 'lever' && !isBtn && t !== 'observer' &&
      t !== 'piston' && t !== 'sticky_piston' && t !== 'piston_head' && t !== 'lamp' && !isBulb
    ) {
      return null;
    }
    const opKey = quantizeOpacity(op);
    const mat4 = new THREE.Matrix4();

    if (isRail) {
      const isPow = !!b.powered || b.props?.powered === 'true';
      const rShape = b.props?.shape || b.axis || 'north_south';
      const isAsc = rShape.startsWith('ascending_');
      const isCorner = rShape === 'south_east' || rShape === 'south_west' || rShape === 'north_west' || rShape === 'north_east';
      let rTex = t;
      if (isCorner && t === 'rail' && (!b.kind || b.kind === 'normal')) {
        rTex = 'rail_corner';
      } else if (t === 'rail') {
        rTex = b.kind === 'powered'
          ? (isPow ? 'powered_rail_on' : 'powered_rail')
          : (b.kind === 'detector' ? (isPow ? 'detector_rail_on' : 'detector_rail') : (b.kind === 'activator' ? (isPow ? 'activator_rail_on' : 'activator_rail') : 'rail'));
      } else if (isPow) {
        rTex = `${t}_on`;
      }
      let rotY = 0;
      if (isAsc) {
        if (rShape === 'ascending_west') rotY = Math.PI / 2;
        else if (rShape === 'ascending_south') rotY = Math.PI;
        else if (rShape === 'ascending_east') rotY = -Math.PI / 2;
      } else {
        if (rShape === 'east_west') rotY = Math.PI / 2;
        else if (rShape === 'south_west') rotY = -Math.PI / 2;
        else if (rShape === 'north_west') rotY = Math.PI;
        else if (rShape === 'north_east') rotY = Math.PI / 2;
      }
      this._tmpVec3.set(bx + 0.5, by + 0.5 + (isAsc ? 0.015 : -0.485), bz + 0.5);
      this._tmpEuler.set(0, rotY, 0, 'YXZ');
      this._tmpQuat.setFromEuler(this._tmpEuler);
      this._tmpScale.set(1, 1, 1);
      mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
      return {
        poolKey: `rail|${rTex}|${isAsc ? 1 : 0}|${opKey}`,
        kind: 'rail',
        opKey,
        matrix: mat4,
        pickBoxes: [isAsc ? [0, 0, 0, 1, 0.75, 1] : [0, 0, 0, 1, 0.12, 1]],
      };
    }

    if (t === 'lever' || isBtn) {
      const opp = { north: 'south', south: 'north', east: 'west', west: 'east' };
      const att = b.attached || (b.props?.face === 'ceiling' ? 'up' : (b.props?.face === 'wall' ? (opp[b.props?.facing] || 'north') : 'down'));
      const facing = b.props?.facing || null;
      const isPow = !!b.powered || b.props?.powered === 'true';
      let rx = 0, ry = 0;
      if (att === 'up') {
        rx = Math.PI;
        ry = facing ? (FACING_NORTH_YAW[facing] ?? 0) : 0;
      } else if (att === 'north') {
        rx = Math.PI / 2; ry = 0;
      } else if (att === 'south') {
        rx = Math.PI / 2; ry = Math.PI;
      } else if (att === 'west') {
        rx = Math.PI / 2; ry = Math.PI / 2;
      } else if (att === 'east') {
        rx = Math.PI / 2; ry = -Math.PI / 2;
      } else if (facing) {
        ry = FACING_NORTH_YAW[facing] ?? 0;
      }
      this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
      this._tmpEuler.set(rx, ry, 0, 'YXZ');
      this._tmpQuat.setFromEuler(this._tmpEuler);
      this._tmpScale.set(1, 1, 1);
      mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
      let pickBox;
      if (att === 'up') pickBox = [3 / 16, 10 / 16, 3 / 16, 13 / 16, 1, 13 / 16];
      else if (att === 'north') pickBox = [3 / 16, 3 / 16, 0, 13 / 16, 13 / 16, 6 / 16];
      else if (att === 'south') pickBox = [3 / 16, 3 / 16, 10 / 16, 13 / 16, 13 / 16, 1];
      else if (att === 'west') pickBox = [0, 3 / 16, 3 / 16, 6 / 16, 13 / 16, 13 / 16];
      else if (att === 'east') pickBox = [10 / 16, 3 / 16, 3 / 16, 1, 13 / 16, 13 / 16];
      else pickBox = t === 'lever' ? [3 / 16, 0, 3 / 16, 13 / 16, 10 / 16, 13 / 16] : [4 / 16, 0, 4 / 16, 12 / 16, 4 / 16, 12 / 16];
      if (t === 'lever') {
        return {
          poolKey: `lever|${isPow ? 1 : 0}|${opKey}`,
          kind: 'lever',
          opKey,
          matrix: mat4,
          pickBoxes: [pickBox],
        };
      }
      const bTex = t === 'button' ? (b.wood ? 'oak_planks' : 'stone') : this._catalogSixFaces(t, 'stone')[0];
      return {
        poolKey: `button|${bTex}|${isPow ? 1 : 0}|${opKey}`,
        kind: 'button',
        opKey,
        matrix: mat4,
        pickBoxes: [pickBox],
      };
    }

    if (t === 'observer') {
      const f = b.facing || b.props?.facing || 'west';
      const isVert = f === 'up' || f === 'down';
      const rotX = f === 'up' ? -Math.PI / 2 : (f === 'down' ? Math.PI / 2 : 0);
      const rotY = isVert ? -Math.PI / 2 : (DIR_YAW[f] ?? 0);
      const isPow = !!b.powered || b.props?.powered === 'true';
      this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
      this._tmpEuler2.set(rotX, rotY, 0, 'XYZ');
      this._tmpQuat.setFromEuler(this._tmpEuler2);
      this._tmpScale.set(1, 1, 1);
      mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
      return {
        poolKey: `observer|${isPow ? 1 : 0}|${opKey}`,
        kind: 'observer',
        opKey,
        matrix: mat4,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
      };
    }

    if (t === 'piston' || t === 'sticky_piston') {
      const isExt = !!b.extended || b.props?.extended === 'true';
      const f = b.facing || b.props?.facing || 'east';
      const rotY = (f === 'up' || f === 'down') ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
      this._tmpEuler2.set(0, rotY, rotZ, 'XYZ');
      this._tmpQuat.setFromEuler(this._tmpEuler2);
      this._tmpScale.set(1, 1, 1);
      mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
      const mode = isExt ? 'ext' : (t === 'sticky_piston' ? 'sticky' : 'normal');
      return {
        poolKey: `piston|${mode}|${opKey}`,
        kind: 'piston',
        opKey,
        matrix: mat4,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
      };
    }

    if (t === 'piston_head') {
      const isSticky = !!b.sticky || b.props?.type === 'sticky';
      const isShort = !!b.short || b.props?.short === 'true';
      const f = b.facing || b.props?.facing || 'east';
      const rotY = (f === 'up' || f === 'down') ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
      this._tmpEuler2.set(0, rotY, rotZ, 'XYZ');
      this._tmpQuat.setFromEuler(this._tmpEuler2);
      this._tmpScale.set(1, 1, 1);
      mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
      return {
        poolKey: `piston_head|${isSticky ? 1 : 0}|${isShort ? 1 : 0}|${opKey}`,
        kind: 'piston_head',
        opKey,
        matrix: mat4,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
      };
    }

    if (t === 'lamp' || isBulb) {
      const lit = !!b.lit || b.props?.lit === 'true';
      const texKey = t === 'lamp' ? (lit ? 'lamp_on' : 'lamp_off') : resolveCopperBulbTex(b);
      const kindTag = t === 'lamp' ? 'lamp' : 'bulb';
      this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
      this._tmpQuat.identity();
      this._tmpScale.set(1, 1, 1);
      mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
      return {
        poolKey: `${kindTag}|${texKey}|${lit ? 1 : 0}|${opKey}`,
        kind: kindTag,
        opKey,
        matrix: mat4,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
      };
    }

    if (t === 'dust') {
      const power = Math.max(0, Math.min(15, b.power | 0));
      const { showDot, armMask, climbMask } = this._computeDustMask(b, bx, by, bz, this._posLookup, this._boundIsSolidAt);
      return {
        poolKey: `dust|${opKey}`,
        kind: 'dust',
        showDot,
        armMask,
        climbMask,
        power,
        opKey,
        matrix: mat4,
        pickBoxes: [[0, 0, 0, 1, 0.08, 1]],
        neighborDependent: true,
      };
    }

    if (t === 'torch') {
      const lit = b.lit !== false;
      const att = b.attached || 'down';
      const pos = this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
      const euler = this._tmpEuler.set(0, 0, 0, 'XYZ');
      if (att !== 'down' && att !== 'up') {
        const v = DIR_VEC[att] || [-1, 0, 0];
        pos.x += v[0] * 0.28;
        pos.y += 0.16;
        pos.z += v[2] * 0.28;
        euler.z = v[0] * 0.3927;
        euler.x = -v[2] * 0.3927;
      }
      this._tmpQuat.setFromEuler(euler);
      this._tmpScale.set(1, 1, 1);
      mat4.compose(pos, this._tmpQuat, this._tmpScale);
      let pickBox;
      if (att !== 'down' && att !== 'up') {
        const v = DIR_VEC[att] || [-1, 0, 0];
        const cx = 0.5 + v[0] * 0.28;
        const cz = 0.5 + v[2] * 0.28;
        pickBox = [Math.max(0, cx - 0.18), 0.15, Math.max(0, cz - 0.18), Math.min(1, cx + 0.18), 0.85, Math.min(1, cz + 0.18)];
      } else {
        pickBox = [5 / 16, 0, 5 / 16, 11 / 16, 11 / 16, 11 / 16];
      }
      return {
        poolKey: `torch|${lit ? 1 : 0}|${opKey}`,
        kind: 'torch',
        lit,
        opKey,
        matrix: mat4,
        pickBoxes: [pickBox],
      };
    }

    if (t === 'repeater') {
      const lit = !!b.powered;
      const delay = Math.max(1, Math.min(4, b.delay || 1));
      const locked = !!b.locked;
      const rotY = DIR_YAW[b.facing || 'east'] ?? 0;
      this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
      this._tmpEuler.set(0, rotY, 0, 'YXZ');
      this._tmpQuat.setFromEuler(this._tmpEuler);
      this._tmpScale.set(1, 1, 1);
      mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
      return {
        poolKey: `repeater|${delay}|${locked ? 1 : 0}|${lit ? 1 : 0}|${opKey}`,
        kind: 'repeater',
        delay,
        locked,
        lit,
        opKey,
        matrix: mat4,
        pickBoxes: [[0, 0, 0, 1, 6 / 16, 1]],
      };
    }

    const outLit = (b.output | 0) > 0;
    const subLit = b.mode === 'subtract';
    const rotY = DIR_YAW[b.facing || 'east'] ?? 0;
    this._tmpVec3.set(bx + 0.5, by + 0.5, bz + 0.5);
    this._tmpEuler.set(0, rotY, 0, 'YXZ');
    this._tmpQuat.setFromEuler(this._tmpEuler);
    this._tmpScale.set(1, 1, 1);
    mat4.compose(this._tmpVec3, this._tmpQuat, this._tmpScale);
    return {
      poolKey: `comparator|${subLit ? 1 : 0}|${outLit ? 1 : 0}|${opKey}`,
      kind: 'comparator',
      subLit,
      outLit,
      opKey,
      matrix: mat4,
      pickBoxes: [[0, 0, 0, 1, 6 / 16, 1]],
    };
  }

  _getInstancedRedstoneRes(poolKey) {
    const parts = poolKey.split('|');
    const kind = parts[0];
    const opKey = Number(parts[parts.length - 1]) || 1000;
    const qOp = opKey / 1000;
    const pass = opKey < 990 ? 3 : 1;
    const geoKey = parts.slice(0, -1).join('|');

    if (kind === 'rail') {
      const rTex = parts[1];
      const isAsc = parts[2] === '1';
      const isLit = rTex.endsWith('_on');
      const mat = this._makeStdMat(rTex, qOp, {
        cutout: true,
        side: THREE.DoubleSide,
        ...(isLit ? { emissive: 0xffffff, emissiveIntensity: 0.95, emissiveMap: `${rTex}_emissive` } : {}),
      });
      return {
        geo: isAsc ? this.geoRailSlope : this.geoDustPlane,
        mat,
        castShadow: false,
        receiveShadow: pass !== 3,
        renderOrder: pass === 3 ? 2 : 0,
      };
    }

    const pegFaces = {
      up: { tex: 'torch_wood', uv: [7, 6, 9, 8] },
      down: { tex: 'torch_wood', uv: [7, 14, 9, 16] },
      north: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      south: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      east: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      west: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
    };
    const makeTipFaces = (tex) => ({
      up: { tex, uv: [7, 6, 9, 8] }, down: { tex, uv: [7, 6, 9, 8] },
      north: { tex, uv: [7, 6, 9, 8] }, south: { tex, uv: [7, 6, 9, 8] },
      east: { tex, uv: [7, 6, 9, 8] }, west: { tex, uv: [7, 6, 9, 8] },
    });

    let geo = this._redstoneGeoCache.get(geoKey);
    if (!geo) {
      const baseElems = [];
      const litElems = [];
      if (kind === 'torch') {
        const lit = parts[1] === '1';
        baseElems.push({ from: [7, 0, 7], to: [9, 8, 9], faces: pegFaces });
        const tipEl = { from: [7, 8, 7], to: [9, 10, 9], faces: makeTipFaces(lit ? 'torch_head_on' : 'torch_head_off') };
        if (lit) litElems.push(tipEl);
        else baseElems.push(tipEl);
      } else if (kind === 'repeater') {
        const delay = Number(parts[1]) || 1;
        const locked = parts[2] === '1';
        const lit = parts[3] === '1';
        const rearPx = 9 - (delay - 1) * 2;
        baseElems.push(
          {
            from: [0, 0, 0], to: [16, 2, 16],
            faces: {
              up: { tex: lit ? 'repeater_top_on' : 'repeater_top_off', uv: [0, 0, 16, 16] },
              down: { tex: 'diode_side', uv: [0, 0, 16, 16] },
              north: { tex: 'diode_side', uv: [0, 14, 16, 16] },
              south: { tex: 'diode_side', uv: [0, 14, 16, 16] },
              east: { tex: 'diode_side', uv: [0, 14, 16, 16] },
              west: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            },
          },
          { from: [12, 2, 7], to: [14, 5, 9], faces: pegFaces },
        );
        if (locked) {
          const bdFaces = {
            up: { tex: 'bedrock' }, down: { tex: 'bedrock' },
            north: { tex: 'bedrock' }, south: { tex: 'bedrock' },
            east: { tex: 'bedrock' }, west: { tex: 'bedrock' },
          };
          baseElems.push({ from: [rearPx - 1, 2, 2], to: [rearPx + 1, 4, 14], faces: bdFaces });
        } else {
          baseElems.push({ from: [rearPx - 1, 2, 7], to: [rearPx + 1, 5, 9], faces: pegFaces });
        }
        const tipFaces = makeTipFaces(lit ? 'torch_head_on' : 'torch_head_off');
        const dst = lit ? litElems : baseElems;
        dst.push({ from: [12, 5, 7], to: [14, 7, 9], faces: tipFaces });
        if (!locked) dst.push({ from: [rearPx - 1, 5, 7], to: [rearPx + 1, 7, 9], faces: tipFaces });
      } else if (kind === 'comparator') {
        const subLit = parts[1] === '1';
        const outLit = parts[2] === '1';
        baseElems.push(
          {
            from: [0, 0, 0], to: [16, 2, 16],
            faces: {
              up: { tex: outLit ? 'comparator_top_on' : 'comparator_top_off', uv: [0, 0, 16, 16] },
              down: { tex: 'diode_side', uv: [0, 0, 16, 16] },
              north: { tex: 'diode_side', uv: [0, 14, 16, 16] },
              south: { tex: 'diode_side', uv: [0, 14, 16, 16] },
              east: { tex: 'diode_side', uv: [0, 14, 16, 16] },
              west: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            },
          },
          { from: [3, 2, 4], to: [5, 5, 6], faces: pegFaces },
          { from: [3, 2, 10], to: [5, 5, 12], faces: pegFaces },
        );
        const rearDst = outLit ? litElems : baseElems;
        const rearTip = makeTipFaces(outLit ? 'torch_head_on' : 'torch_head_off');
        rearDst.push(
          { from: [3, 5, 4], to: [5, 7, 6], faces: rearTip },
          { from: [3, 5, 10], to: [5, 7, 12], faces: rearTip },
        );
        if (subLit) {
          baseElems.push({ from: [12, 2, 7], to: [14, 5, 9], faces: pegFaces });
          litElems.push({ from: [12, 5, 7], to: [14, 7, 9], faces: makeTipFaces('torch_head_on') });
        } else {
          baseElems.push({ from: [12, 2, 7], to: [14, 4, 9], faces: makeTipFaces('torch_head_off') });
        }
      } else if (kind === 'lever') {
        const isPow = parts[1] === '1';
        const cobbleF = {
          up: { tex: 'cobblestone' }, down: { tex: 'cobblestone' },
          north: { tex: 'cobblestone' }, south: { tex: 'cobblestone' },
          east: { tex: 'cobblestone' }, west: { tex: 'cobblestone' },
        };
        const stickF = {
          up: { tex: 'torch_wood' }, down: { tex: 'torch_wood' },
          north: { tex: 'torch_wood' }, south: { tex: 'torch_wood' },
          east: { tex: 'torch_wood' }, west: { tex: 'torch_wood' },
        };
        baseElems.push(
          { from: [5, 0, 4], to: [11, 3, 12], faces: cobbleF },
          { from: [7, 1, 7], to: [9, 11, 9], elemRot: { angle: isPow ? 45 : -45, axis: 'x', origin: [8, 2, 8] }, faces: stickF },
        );
      } else if (kind === 'button') {
        const bTex = parts[1];
        const isPow = parts[2] === '1';
        const bf = {
          up: { tex: bTex }, down: { tex: bTex },
          north: { tex: bTex }, south: { tex: bTex },
          east: { tex: bTex }, west: { tex: bTex },
        };
        baseElems.push({ from: [5, 0, 6], to: [11, isPow ? 1 : 2, 10], faces: bf });
      } else if (kind === 'observer') {
        const isPow = parts[1] === '1';
        const baseFaces = {
          east:  { tex: 'observer_face', uv: [0, 0, 16, 16] },
          up:    { tex: 'observer_top', uv: [0, 0, 16, 16] },
          down:  { tex: 'observer_top', uv: [0, 0, 16, 16] },
          south: { tex: 'observer_side', uv: [0, 0, 16, 16] },
          north: { tex: 'observer_side', uv: [0, 0, 16, 16] },
        };
        if (isPow) {
          baseElems.push({ from: [0, 0, 0], to: [16, 16, 16], faces: baseFaces });
          litElems.push({ from: [0, 0, 0], to: [16, 16, 16], faces: { west: { tex: 'observer_back_on', uv: [0, 0, 16, 16] } } });
        } else {
          baseFaces.west = { tex: 'observer_back_off', uv: [0, 0, 16, 16] };
          baseElems.push({ from: [0, 0, 0], to: [16, 16, 16], faces: baseFaces });
        }
      } else if (kind === 'piston') {
        const mode = parts[1];
        if (mode === 'ext') {
          baseElems.push(
            {
              from: [0, 0, 0], to: [12, 16, 16],
              faces: {
                east:  { tex: 'piston_inner', uv: [0, 0, 16, 16] },
                west:  { tex: 'piston_back', uv: [0, 0, 16, 16] },
                up:    { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
                down:  { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
                south: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
                north: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 270 },
              },
            },
            {
              from: [12, 6, 6], to: [16, 10, 10],
              faces: {
                up:    { tex: 'piston_side', uv: [0, 0, 4, 4] },
                down:  { tex: 'piston_side', uv: [0, 0, 4, 4] },
                south: { tex: 'piston_side', uv: [0, 0, 4, 4] },
                north: { tex: 'piston_side', uv: [0, 0, 4, 4] },
              },
            },
          );
        } else {
          const faceTex = mode === 'sticky' ? 'sticky_piston_face' : 'piston_face';
          baseElems.push({
            from: [0, 0, 0], to: [16, 16, 16],
            faces: {
              east:  { tex: faceTex, uv: [0, 0, 16, 16] },
              west:  { tex: 'piston_back', uv: [0, 0, 16, 16] },
              up:    { tex: 'piston_side_x', uv: [0, 0, 16, 16] },
              down:  { tex: 'piston_side_x', uv: [0, 0, 16, 16] },
              south: { tex: 'piston_side_x', uv: [0, 0, 16, 16] },
              north: { tex: 'piston_side_x_flip', uv: [0, 0, 16, 16] },
            },
          });
        }
      } else if (kind === 'piston_head') {
        const isSticky = parts[1] === '1';
        const isShort = parts[2] === '1';
        const rodX0 = isShort ? 4 : 0;
        const rodUvLen = isShort ? 8 : 12;
        baseElems.push(
          {
            from: [12, 0, 0], to: [16, 16, 16],
            faces: {
              east: { tex: isSticky ? 'sticky_piston_face' : 'piston_face', uv: [0, 0, 16, 16] },
              west: { tex: 'piston_face', uv: [0, 0, 16, 16] },
              up: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
              down: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
              south: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
              north: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 270 },
            },
          },
          {
            from: [rodX0, 6, 6], to: [12, 10, 10],
            faces: {
              up: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
              down: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
              south: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
              north: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
              west: { tex: 'piston_face', uv: [6, 6, 10, 10] },
            },
          },
        );
      } else if (kind === 'lamp' || kind === 'bulb') {
        const texKey = parts[1];
        const allF = {
          east: { tex: texKey, uv: [0, 0, 16, 16] }, west: { tex: texKey, uv: [0, 0, 16, 16] },
          up: { tex: texKey, uv: [0, 0, 16, 16] }, down: { tex: texKey, uv: [0, 0, 16, 16] },
          south: { tex: texKey, uv: [0, 0, 16, 16] }, north: { tex: texKey, uv: [0, 0, 16, 16] },
        };
        baseElems.push({ from: [0, 0, 0], to: [16, 16, 16], faces: allF });
      }
      geo = this._buildAtlasMcElemsMultiGroupGeo(geoKey, baseElems, litElems);
      if (!geo) return null;
    }

    let mat;
    if ((kind === 'lamp' || kind === 'bulb') && parts[2] === '1') {
      mat = this._makeAtlasMat(pass, qOp, {
        emissive: kind === 'lamp' ? 0xffb347 : 0xff9e33,
        emissiveIntensity: kind === 'lamp' ? 0.48 : 0.52,
      });
    } else {
      const baseMat = this._makeAtlasMat(pass, qOp);
      const litOpts = kind === 'observer'
        ? { emissive: 0xff2218, emissiveIntensity: 0.45 }
        : { emissive: 0xd91810, emissiveIntensity: 0.58 };
      mat = geo.userData.hasLitGroup
        ? [baseMat, this._makeAtlasMat(pass, qOp, litOpts)]
        : baseMat;
    }
    return { geo, mat, castShadow: kind !== 'torch' && kind !== 'button' && qOp > 0.4, receiveShadow: pass !== 3, renderOrder: pass === 3 ? 2 : 0 };
  }

  _isSuperBatchableRedstonePool(poolKey, count) {
    if (count <= 0 || count >= 8) return false;
    const parts = poolKey.split('|');
    const kind = parts[0];
    if (kind === 'dust') return false;
    const opKey = Number(parts[parts.length - 1]) || 1000;
    if (opKey < 990) return false;
    // W16-GL6: Merge low-count (< 8) unpowered flat/corner/sloped rails into 1 shared cutout atlas mesh!
    if (kind === 'rail') return !parts[1].endsWith('_on') && !!this.chunkAtlas?.getTile(parts[1]);
    // W18-GL2: Merge ALL low-count (< 8) opaque & emissive diodes, torches, observers, lamps, & 4-stage copper bulbs!
    if (
      kind === 'lever' || kind === 'button' || kind === 'piston' || kind === 'piston_head' ||
      kind === 'observer' || kind === 'torch' || kind === 'repeater' || kind === 'comparator' ||
      kind === 'lamp' || kind === 'bulb'
    ) return true;
    return false;
  }

  _rebuildRedstoneStaticSuperBatch() {
    for (const field of ['_redstoneStaticAtlasMesh', '_redstoneEmissiveRedMesh', '_redstoneEmissiveWarmMesh', '_redstoneCutoutAtlasMesh']) {
      if (this[field]) {
        this.worldGroup.remove(this[field]);
        this._disposeObject(this[field]);
        this[field] = null;
      }
    }
    if (!this._superBatchedRsPools.size) return;

    // W19-GL2: Collapse all opaque + emissive-red + emissive-warm static redstone pools into ONE DC via per-vertex `aEmissive`!
    const allStaticSlices = [];
    const railGeos = [];
    let totalStaticVerts = 0;
    let totalRailVerts = 0;

    const emRedCol = new THREE.Color(0xe61c12);
    const emRedR = emRedCol.r * 0.54, emRedG = emRedCol.g * 0.54, emRedB = emRedCol.b * 0.54;
    const emWarmCol = new THREE.Color(0xffa83c);
    const emWarmR = emWarmCol.r * 0.50, emWarmG = emWarmCol.g * 0.50, emWarmB = emWarmCol.b * 0.50;

    for (const poolKey of this._superBatchedRsPools) {
      const entriesMap = this._rsPoolEntries.get(poolKey);
      if (!entriesMap || !entriesMap.size) continue;
      const parts = poolKey.split('|');
      const kind = parts[0];
      if (kind === 'rail') {
        const rTex = parts[1];
        const isAsc = parts[2] === '1';
        const tile = this.chunkAtlas ? this.chunkAtlas.getTile(rTex) : null;
        if (!tile) continue;
        const geo = isAsc ? this.geoRailSlope : this.geoDustPlane;
        const idxAttr = geo.index;
        const vc = idxAttr ? idxAttr.count : geo.attributes.position.count;
        totalRailVerts += vc * entriesMap.size;
        railGeos.push({ geo, tile, entriesMap });
        continue;
      }
      const res = this._getInstancedRedstoneRes(poolKey);
      if (!res?.geo || !res.geo.attributes?.position) continue;
      const geo = res.geo;
      const totalVc = geo.attributes.position.count;
      if ((kind === 'lamp' || kind === 'bulb') && parts[2] === '1') {
        totalStaticVerts += totalVc * entriesMap.size;
        allStaticSlices.push({ geo, start: 0, count: totalVc, entriesMap, er: emWarmR, eg: emWarmG, eb: emWarmB });
      } else if (geo.userData.hasLitGroup && geo.groups.length >= 2) {
        const g0 = geo.groups[0];
        const g1 = geo.groups[1];
        if (g0.count > 0) {
          totalStaticVerts += g0.count * entriesMap.size;
          allStaticSlices.push({ geo, start: g0.start, count: g0.count, entriesMap, er: 0, eg: 0, eb: 0 });
        }
        if (g1.count > 0) {
          totalStaticVerts += g1.count * entriesMap.size;
          allStaticSlices.push({ geo, start: g1.start, count: g1.count, entriesMap, er: emRedR, eg: emRedG, eb: emRedB });
        }
      } else {
        totalStaticVerts += totalVc * entriesMap.size;
        allStaticSlices.push({ geo, start: 0, count: totalVc, entriesMap, er: 0, eg: 0, eb: 0 });
      }
    }

    const tmpP = this._tmpVec3;
    const tmpN = this._tmpVec3b;
    const normMat = new THREE.Matrix3();

    if (totalStaticVerts > 0) {
      const posArr = new Float32Array(totalStaticVerts * 3);
      const normArr = new Float32Array(totalStaticVerts * 3);
      const uvArr = new Float32Array(totalStaticVerts * 2);
      const colArr = new Float32Array(totalStaticVerts * 3);
      const emArr = new Float32Array(totalStaticVerts * 3);
      const faceBlockSpans = [];
      let vOff = 0;

      for (let pi = 0; pi < allStaticSlices.length; pi++) {
        const { geo, start, count, entriesMap, er, eg, eb } = allStaticSlices[pi];
        const gPos = geo.attributes.position.array;
        const gNorm = geo.attributes.normal.array;
        const gUv = geo.attributes.uv.array;
        const gCol = geo.attributes.color ? geo.attributes.color.array : null;
        for (const entry of entriesMap.values()) {
          const m = entry.rsMatrix;
          normMat.getNormalMatrix(m);
          for (let i = 0; i < count; i++) {
            const vi = start + i;
            const s3 = vi * 3;
            const p3 = (vOff + i) * 3;
            tmpP.set(gPos[s3], gPos[s3 + 1], gPos[s3 + 2]).applyMatrix4(m);
            posArr[p3] = tmpP.x;
            posArr[p3 + 1] = tmpP.y;
            posArr[p3 + 2] = tmpP.z;
            tmpN.set(gNorm[s3], gNorm[s3 + 1], gNorm[s3 + 2]).applyMatrix3(normMat).normalize();
            normArr[p3] = tmpN.x;
            normArr[p3 + 1] = tmpN.y;
            normArr[p3 + 2] = tmpN.z;
            if (gCol) {
              colArr[p3] = gCol[s3];
              colArr[p3 + 1] = gCol[s3 + 1];
              colArr[p3 + 2] = gCol[s3 + 2];
            } else {
              colArr[p3] = 1; colArr[p3 + 1] = 1; colArr[p3 + 2] = 1;
            }
            emArr[p3] = er;
            emArr[p3 + 1] = eg;
            emArr[p3 + 2] = eb;
            const s2 = vi * 2;
            const p2 = (vOff + i) * 2;
            uvArr[p2] = gUv[s2];
            uvArr[p2 + 1] = gUv[s2 + 1];
          }
          vOff += count;
          faceBlockSpans.push({ triEnd: vOff / 3, block: entry.block, x: entry.x, y: entry.y, z: entry.z });
        }
      }

      const mergedGeo = new THREE.BufferGeometry();
      mergedGeo.setAttribute('position', new THREE.BufferAttribute(posArr, 3));
      mergedGeo.setAttribute('normal', new THREE.BufferAttribute(normArr, 3));
      mergedGeo.setAttribute('uv', new THREE.BufferAttribute(uvArr, 2));
      mergedGeo.setAttribute('color', new THREE.BufferAttribute(colArr, 3));
      mergedGeo.setAttribute('aEmissive', new THREE.BufferAttribute(emArr, 3));
      mergedGeo.computeBoundingBox();
      mergedGeo.computeBoundingSphere();
      mergedGeo.userData.disposeGeo = true;

      const mesh = new THREE.Mesh(mergedGeo, this._makeAtlasMat(1, 1.0, { useVertexEmissive: true }));
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      mesh.frustumCulled = false;
      mesh.userData.isInstancedRedstone = true;
      mesh.userData.isRedstoneStaticSuperBatch = true;
      mesh.userData.faceBlockSpans = faceBlockSpans;
      this.worldGroup.add(mesh);
      this._redstoneStaticAtlasMesh = mesh;
    }

    if (totalRailVerts > 0) {
      const ATLAS_EPS = 0.0004;
      const posArr = new Float32Array(totalRailVerts * 3);
      const normArr = new Float32Array(totalRailVerts * 3);
      const uvArr = new Float32Array(totalRailVerts * 2);
      const colArr = new Float32Array(totalRailVerts * 3);
      const faceBlockSpans = [];
      let vOff = 0;

      for (let pi = 0; pi < railGeos.length; pi++) {
        const { geo, tile, entriesMap } = railGeos[pi];
        const gPos = geo.attributes.position.array;
        const gNorm = geo.attributes.normal.array;
        const gUv = geo.attributes.uv.array;
        const idxAttr = geo.index;
        const vc = idxAttr ? idxAttr.count : geo.attributes.position.count;
        for (const entry of entriesMap.values()) {
          const m = entry.rsMatrix;
          normMat.getNormalMatrix(m);
          for (let i = 0; i < vc; i++) {
            const vi = idxAttr ? idxAttr.getX(i) : i;
            const s3 = vi * 3;
            const p3 = (vOff + i) * 3;
            tmpP.set(gPos[s3], gPos[s3 + 1], gPos[s3 + 2]).applyMatrix4(m);
            posArr[p3] = tmpP.x;
            posArr[p3 + 1] = tmpP.y;
            posArr[p3 + 2] = tmpP.z;
            tmpN.set(gNorm[s3], gNorm[s3 + 1], gNorm[s3 + 2]).applyMatrix3(normMat).normalize();
            normArr[p3] = tmpN.x;
            normArr[p3 + 1] = tmpN.y;
            normArr[p3 + 2] = tmpN.z;
            colArr[p3] = 1; colArr[p3 + 1] = 1; colArr[p3 + 2] = 1;
            const s2 = vi * 2;
            const p2 = (vOff + i) * 2;
            const mu = Math.max(tile.u0 + ATLAS_EPS, Math.min(tile.u1 - ATLAS_EPS, tile.u0 + gUv[s2] * tile.span));
            const mv = Math.max(tile.v0 + ATLAS_EPS, Math.min(tile.v1 - ATLAS_EPS, tile.v0 + gUv[s2 + 1] * tile.span));
            uvArr[p2] = mu;
            uvArr[p2 + 1] = mv;
          }
          vOff += vc;
          faceBlockSpans.push({ triEnd: vOff / 3, block: entry.block, x: entry.x, y: entry.y, z: entry.z });
        }
      }

      const mergedGeo = new THREE.BufferGeometry();
      mergedGeo.setAttribute('position', new THREE.BufferAttribute(posArr, 3));
      mergedGeo.setAttribute('normal', new THREE.BufferAttribute(normArr, 3));
      mergedGeo.setAttribute('uv', new THREE.BufferAttribute(uvArr, 2));
      mergedGeo.setAttribute('color', new THREE.BufferAttribute(colArr, 3));
      mergedGeo.computeBoundingBox();
      mergedGeo.computeBoundingSphere();
      mergedGeo.userData.disposeGeo = true;

      const mesh = new THREE.Mesh(mergedGeo, this._makeAtlasMat(2, 1.0, { side: THREE.DoubleSide }));
      mesh.castShadow = false;
      mesh.receiveShadow = true;
      mesh.frustumCulled = false;
      mesh.userData.isInstancedRedstone = true;
      mesh.userData.isRedstoneCutoutSuperBatch = true;
      mesh.userData.faceBlockSpans = faceBlockSpans;
      this.worldGroup.add(mesh);
      this._redstoneCutoutAtlasMesh = mesh;
    }
  }

  _flushDirtyRedstonePools() {
    if (!this._dirtyRsPools.size) return false;
    let flushed = false;
    let superBatchDirty = false;
    for (const poolKey of this._dirtyRsPools) {
      const entriesMap = this._rsPoolEntries.get(poolKey);
      const count = entriesMap ? entriesMap.size : 0;
      let pool = this._instancedRedstone.get(poolKey);
      if (count === 0) {
        if (pool) {
          this.worldGroup.remove(pool.mesh);
          this._disposeObject(pool.mesh);
          this._instancedRedstone.delete(poolKey);
        }
        if (this._superBatchedRsPools.delete(poolKey)) {
          superBatchDirty = true;
        }
        this._rsPoolEntries.delete(poolKey);
        flushed = true;
        continue;
      }
      if (this._isSuperBatchableRedstonePool(poolKey, count)) {
        if (pool) {
          this.worldGroup.remove(pool.mesh);
          this._disposeObject(pool.mesh);
          this._instancedRedstone.delete(poolKey);
        }
        this._superBatchedRsPools.add(poolKey);
        superBatchDirty = true;
        flushed = true;
        continue;
      } else if (this._superBatchedRsPools.delete(poolKey)) {
        superBatchDirty = true;
      }
      if (poolKey.startsWith('dust|')) {
        if (pool) {
          this.worldGroup.remove(pool.mesh);
          this._disposeObject(pool.mesh);
        }
        const parts = poolKey.split('|');
        const qOp = (Number(parts[parts.length - 1]) || 1000) / 1000;
        let totalVerts = 0;
        for (const entry of entriesMap.values()) {
          const g = this._getDustMergedGeo(entry.dustShowDot, entry.dustArmMask, entry.dustClimbMask);
          totalVerts += g.attributes.position.count;
        }
        if (totalVerts === 0) {
          this._instancedRedstone.delete(poolKey);
          flushed = true;
          continue;
        }
        const posArr = new Float32Array(totalVerts * 3);
        const normArr = new Float32Array(totalVerts * 3);
        const uvArr = new Float32Array(totalVerts * 2);
        const colArr = new Float32Array(totalVerts * 3);
        const emArr = new Float32Array(totalVerts * 3);
        let vOff = 0;
        for (const entry of entriesMap.values()) {
          const g = this._getDustMergedGeo(entry.dustShowDot, entry.dustArmMask, entry.dustClimbMask);
          const gPos = g.attributes.position.array;
          const gNorm = g.attributes.normal.array;
          const gUv = g.attributes.uv.array;
          const vc = g.attributes.position.count;
          const ox = entry.x + 0.5, oy = entry.y + 0.5, oz = entry.z + 0.5;
          const pw = entry.dustPower | 0;
          const c = powerToThreeColor(pw);
          const cr = c.r, cg = c.g, cb = c.b;
          const er = pw > 0 ? cr * 0.55 : 0;
          const eg = pw > 0 ? cg * 0.55 : 0;
          const eb = pw > 0 ? cb * 0.55 : 0;
          for (let i = 0; i < vc; i++) {
            const p3 = (vOff + i) * 3;
            const s3 = i * 3;
            posArr[p3] = gPos[s3] + ox;
            posArr[p3 + 1] = gPos[s3 + 1] + oy;
            posArr[p3 + 2] = gPos[s3 + 2] + oz;
            normArr[p3] = gNorm[s3];
            normArr[p3 + 1] = gNorm[s3 + 1];
            normArr[p3 + 2] = gNorm[s3 + 2];
            colArr[p3] = cr;
            colArr[p3 + 1] = cg;
            colArr[p3 + 2] = cb;
            emArr[p3] = er;
            emArr[p3 + 1] = eg;
            emArr[p3 + 2] = eb;
            const p2 = (vOff + i) * 2;
            const s2 = i * 2;
            uvArr[p2] = gUv[s2];
            uvArr[p2 + 1] = gUv[s2 + 1];
          }
          vOff += vc;
        }
        const geo = new THREE.BufferGeometry();
        geo.setAttribute('position', new THREE.BufferAttribute(posArr, 3));
        geo.setAttribute('normal', new THREE.BufferAttribute(normArr, 3));
        geo.setAttribute('uv', new THREE.BufferAttribute(uvArr, 2));
        geo.setAttribute('color', new THREE.BufferAttribute(colArr, 3));
        geo.setAttribute('aEmissive', new THREE.BufferAttribute(emArr, 3));
        geo.computeBoundingBox();
        geo.computeBoundingSphere();
        geo.userData.disposeGeo = true;
        const mesh = new THREE.Mesh(geo, this._getDustBatchMat(qOp));
        mesh.castShadow = false;
        mesh.receiveShadow = true;
        mesh.renderOrder = qOp < 0.99 ? 2 : 0;
        mesh.frustumCulled = false;
        mesh.userData.isMergedDust = true;
        mesh.userData.isInstancedRedstone = true;
        this.worldGroup.add(mesh);
        this._instancedRedstone.set(poolKey, { mesh, capacity: count, isDustBatch: true });
        flushed = true;
        continue;
      }
      if (!pool || pool.capacity < count || (pool.capacity > 64 && count * 4 < pool.capacity)) {
        if (pool) {
          this.worldGroup.remove(pool.mesh);
          this._disposeObject(pool.mesh);
        }
        const res = this._getInstancedRedstoneRes(poolKey);
        if (!res) continue;
        const cap = nextPow2(Math.max(8, count));
        const im = new THREE.InstancedMesh(res.geo, res.mat, cap);
        im.castShadow = res.castShadow;
        im.receiveShadow = res.receiveShadow;
        im.renderOrder = res.renderOrder;
        im.frustumCulled = false;
        im.userData.isInstancedRedstone = true;
        this.worldGroup.add(im);
        pool = { mesh: im, capacity: cap };
        this._instancedRedstone.set(poolKey, pool);
      }
      pool.mesh.count = count;
      let idx = 0;
      for (const entry of entriesMap.values()) {
        pool.mesh.setMatrixAt(idx++, entry.rsMatrix);
      }
      pool.mesh.instanceMatrix.needsUpdate = true;
      flushed = true;
    }
    if (superBatchDirty) {
      this._rebuildRedstoneStaticSuperBatch();
    }
    this._dirtyRsPools.clear();
    return flushed;
  }

  _mergeUnitBoxesGeo(boxes, { cacheKey = null, withColors = false } = {}) {
    if (cacheKey && this._mobStaticGeoCache.has(cacheKey)) {
      return this._mobStaticGeoCache.get(cacheKey);
    }
    const pos = [];
    const norm = [];
    const uv = [];
    const col = withColors ? [] : null;
    const su = [-1, 1, 1, -1];
    const sv = [-1, -1, 1, 1];
    const cUV = [[0, 0], [1, 0], [1, 1], [0, 1]];
    const tmpCol = new THREE.Color();

    for (let bi = 0; bi < boxes.length; bi++) {
      const b = boxes[bi];
      const hx = b.w * 0.5, hy = b.h * 0.5, hz = b.d * 0.5;
      const cx = b.x || 0, cy = b.y || 0, cz = b.z || 0;
      if (withColors) tmpCol.setHex(b.color ?? 0xffffff);
      for (let fi = 0; fi < 6; fi++) {
        const f = CUBE_FACES[fi];
        const pts = [];
        for (let c = 0; c < 4; c++) {
          const pu = su[c], pv = sv[c];
          pts.push([
            cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
            cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
            cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
          ]);
        }
        for (const idx of [0, 1, 2, 0, 2, 3]) {
          pos.push(pts[idx][0], pts[idx][1], pts[idx][2]);
          norm.push(f.n[0], f.n[1], f.n[2]);
          uv.push(cUV[idx][0], cUV[idx][1]);
          if (withColors) col.push(tmpCol.r, tmpCol.g, tmpCol.b);
        }
      }
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    if (withColors) geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    if (cacheKey) {
      geo.userData.sharedGeo = true;
      this._mobStaticGeoCache.set(cacheKey, geo);
    } else {
      geo.userData.disposeGeo = true;
    }
    return geo;
  }

  _getEndermanEyesResources() {
    if (!this._endermanEyeMat) {
      this._endermanEyeMat = new THREE.MeshBasicMaterial({ vertexColors: true });
      this._endermanEyeMat.userData.shared = true;
    }
    const geo = this._mergeUnitBoxesGeo([
      { w: 0.15, h: 0.055, d: 0.012, x: -0.12, y: 2.41, z: 0.234, color: 0xf0abfc },
      { w: 0.06, h: 0.055, d: 0.016, x: -0.12, y: 2.41, z: 0.237, color: 0xd946ef },
      { w: 0.15, h: 0.055, d: 0.012, x:  0.12, y: 2.41, z: 0.234, color: 0xf0abfc },
      { w: 0.06, h: 0.055, d: 0.016, x:  0.12, y: 2.41, z: 0.237, color: 0xd946ef },
    ], { cacheKey: 'enderman_eyes_vc', withColors: true });
    return { geo, mat: this._endermanEyeMat };
  }

  _getEndermiteBodyGeo() {
    return this._mergeUnitBoxesGeo([
      { w: 0.24, h: 0.18, d: 0.18, x: 0, y: 0.09,  z:  0.22 },
      { w: 0.36, h: 0.24, d: 0.28, x: 0, y: 0.12,  z:  0.00 },
      { w: 0.22, h: 0.15, d: 0.18, x: 0, y: 0.075, z: -0.22 },
      { w: 0.12, h: 0.10, d: 0.12, x: 0, y: 0.05,  z: -0.36 },
    ], { cacheKey: 'endermite_body_4seg' });
  }

  _getSilverfishBodyGeo() {
    // Authentic vanilla 7-segment graduated Silverfish body + 3 dorsal bristle/spine crests on segments 2, 3, and 5 (1 draw call!)
    return this._mergeUnitBoxesGeo([
      // 7 tapered body segments (+Z head -> -Z tail)
      { w: 3 / 16, h: 2 / 16, d: 2 / 16, x: 0, y: 1.0 / 16, z:  0.34 },
      { w: 4 / 16, h: 3 / 16, d: 2 / 16, x: 0, y: 1.5 / 16, z:  0.215 },
      { w: 6 / 16, h: 4 / 16, d: 3 / 16, x: 0, y: 2.0 / 16, z:  0.06 },
      { w: 3 / 16, h: 3 / 16, d: 3 / 16, x: 0, y: 1.5 / 16, z: -0.125 },
      { w: 2 / 16, h: 2 / 16, d: 3 / 16, x: 0, y: 1.0 / 16, z: -0.31 },
      { w: 2 / 16, h: 1.2 / 16, d: 2 / 16, x: 0, y: 0.6 / 16, z: -0.465 },
      { w: 1 / 16, h: 1 / 16, d: 2 / 16, x: 0, y: 0.5 / 16, z: -0.59 },
      // 3 dorsal bristle/spine crests over segments 2 (idx 1), 3 (idx 2), and 5 (idx 4)
      { w: 9 / 16, h: 5.5 / 16, d: 2.2 / 16, x: 0, y: 3.1 / 16, z:  0.06 },
      { w: 6 / 16, h: 4.0 / 16, d: 2.2 / 16, x: 0, y: 2.5 / 16, z:  0.215 },
      { w: 4.2 / 16, h: 3.0 / 16, d: 2.2 / 16, x: 0, y: 1.8 / 16, z: -0.31 },
    ], { cacheKey: 'silverfish_body_7seg_crests' });
  }

  _getMooshroomMushroomsGeo() {
    const cacheKey = 'mooshroom_mushrooms_3x';
    if (this._mobStaticGeoCache.has(cacheKey)) return this._mobStaticGeoCache.get(cacheKey);
    const placements = [
      { x:  0.11, y: 1.29, z:  0.18, s: 0.34 },
      { x: -0.12, y: 1.29, z: -0.24, s: 0.34 },
      { x:  0.04, y: 1.38, z:  0.56, s: 0.28 },
    ];
    const pos = [];
    const norm = [];
    const uv = [];
    const corners = [
      [-0.5, -0.5, 0, 0],
      [ 0.5, -0.5, 1, 0],
      [ 0.5,  0.5, 1, 1],
      [-0.5,  0.5, 0, 1],
    ];
    for (const p of placements) {
      for (const ang of [Math.PI / 4, -Math.PI / 4]) {
        const c = Math.cos(ang), s = Math.sin(ang);
        const pts = corners.map(([lx, ly, cu, cv]) => [
          p.x + lx * p.s * c,
          p.y + ly * p.s,
          p.z - lx * p.s * s,
          cu,
          cv,
        ]);
        for (const idx of [0, 1, 2, 0, 2, 3]) {
          pos.push(pts[idx][0], pts[idx][1], pts[idx][2]);
          norm.push(s, 0, c);
          uv.push(pts[idx][3], pts[idx][4]);
        }
      }
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    geo.userData.sharedGeo = true;
    this._mobStaticGeoCache.set(cacheKey, geo);
    return geo;
  }

  _getChiseledBookshelfBits(b, bx, by, bz) {
    let bits = '';
    if (typeof b.occupied_slots === 'number') {
      for (let i = 0; i < 6; i++) bits += ((b.occupied_slots >> i) & 1) ? '1' : '0';
      return bits;
    }
    const props = b.props || {};
    let anyPropTrue = false;
    for (let i = 0; i < 6; i++) {
      const v = props[`slot_${i}_occupied`];
      const occ = v === 'true' || v === true;
      if (occ) anyPropTrue = true;
      bits += occ ? '1' : '0';
    }
    if (!anyPropTrue && this._invByPos) {
      const inv = this._invByPos.get(posKey(bx, by, bz));
      if (inv && Array.isArray(inv.slots)) {
        const occArr = [false, false, false, false, false, false];
        for (let i = 0; i < inv.slots.length; i++) {
          const st = inv.slots[i];
          if (st && (st.count || 0) > 0) {
            const sIdx = st.slot !== undefined ? Number(st.slot) : i;
            if (sIdx >= 0 && sIdx < 6) occArr[sIdx] = true;
          }
        }
        bits = occArr.map((v) => (v ? '1' : '0')).join('');
      }
    }
    return bits;
  }

  _makeDustMat(texKey, power, opacity) {
    const p = Math.max(0, Math.min(15, power | 0));
    const opKey = quantizeOpacity(opacity);
    const qOpacity = opKey / 1000;
    const cacheKey = `${texKey}|${p}|${opKey}`;
    const cached = this._dustMatCache.get(cacheKey);
    if (cached) return cached;

    const entry = this.textures.getTexture(texKey);
    const col = powerToThreeColor(p);
    const em = p > 0 ? 0xd80800 : 0x000000;
    const emInt = p > 0 ? 0.06 + (p / 15) * 0.14 : 0;
    const mat = new THREE.MeshStandardMaterial({
      map: entry.tex,
      color: col,
      emissive: em,
      emissiveIntensity: emInt,
      roughness: 0.9,
      transparent: true,
      alphaTest: 0.15,
      opacity: qOpacity,
      side: THREE.DoubleSide,
      polygonOffset: true,
      polygonOffsetFactor: -1,
    });
    mat.userData.shared = true;
    this._dustMatCache.set(cacheKey, mat);
    return mat;
  }

  _makeColorMat(colorHex, opts = {}) {
    const roughness = opts.roughness ?? 0.85;
    const metalness = opts.metalness ?? 0.04;
    const emissive = opts.emissive ?? 0x000000;
    const emHex = typeof emissive === 'number' ? emissive : (emissive?.getHex ? emissive.getHex() : 0);
    const emissiveIntensity = opts.emissiveIntensity ?? 0;
    const opKey = quantizeOpacity(opts.opacity ?? 1.0);
    const opacity = opKey / 1000;
    const transparent = opts.transparent !== undefined ? !!opts.transparent : opacity < 0.99;
    const depthWrite = opts.depthWrite !== undefined ? opts.depthWrite : true;
    const key = `${colorHex}|${Math.round(roughness * 100)}|${Math.round(metalness * 100)}|${emHex}|${Math.round(emissiveIntensity * 100)}|${transparent ? 1 : 0}|${opKey}|${depthWrite ? 1 : 0}`;
    const cached = this._colorMatCache.get(key);
    if (cached) return cached;

    const mat = new THREE.MeshStandardMaterial({
      color: colorHex,
      roughness,
      metalness,
      emissive: emHex,
      emissiveIntensity,
      transparent,
      opacity,
      depthWrite,
    });
    mat.userData.shared = true;
    this._colorMatCache.set(key, mat);
    return mat;
  }

  _makeFullbrightMat(colorHex, { opacity = 1.0, transparent = false, depthWrite = true, side = THREE.FrontSide } = {}) {
    const opKey = quantizeOpacity(opacity);
    const qOp = opKey / 1000;
    const tr = transparent || qOp < 0.99;
    const key = `${colorHex}|${opKey}|${tr ? 1 : 0}|${depthWrite ? 1 : 0}|${side}`;
    const cached = this._fullbrightMatCache.get(key);
    if (cached) return cached;
    const mat = new THREE.MeshBasicMaterial({
      color: colorHex,
      transparent: tr,
      opacity: qOp,
      depthWrite,
      side,
    });
    mat.userData.shared = true;
    this._fullbrightMatCache.set(key, mat);
    return mat;
  }

  _updateB36Rod(ud, effOff) {
    const rod = ud?.b36Rod;
    const dv = ud?.b36Dv;
    if (!rod || !dv) return;
    // Bridge continuously from stationary piston base cavity (-0.75) to gliding piston head plate (effOff + 0.25)
    const s0 = -0.75;
    const s1 = effOff + 0.25;
    const len = Math.max(0.01, s1 - s0);
    const mid = 0.5 * (s0 + s1);
    rod.visible = len > 0.02;
    rod.position.set(dv[0] * mid, dv[1] * mid, dv[2] * mid);
    // Rod mesh is pre-oriented along dv using local +X as shaft axis (0..16 -> unit length 1.0)
    rod.scale.set(len, 1, 1);
  }

  _getTorchGlowMat() {
    if (this._torchGlowMat) return this._torchGlowMat;
    const c = document.createElement('canvas');
    c.width = 32; c.height = 32;
    const ctx = c.getContext('2d');
    const g = ctx.createRadialGradient(16, 16, 1, 16, 16, 15);
    g.addColorStop(0.0, 'rgba(255, 110, 64, 0.72)');
    g.addColorStop(0.35, 'rgba(255, 42, 24, 0.34)');
    g.addColorStop(1.0, 'rgba(255, 20, 12, 0.0)');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 32, 32);
    const tex = new THREE.CanvasTexture(c);
    tex.colorSpace = THREE.SRGBColorSpace;
    const mat = new THREE.SpriteMaterial({
      map: tex,
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
    });
    mat.userData.shared = true;
    this._torchGlowMat = mat;
    return mat;
  }

  _makeItemSpriteMat(texKey) {
    const cached = this._itemSpriteMatCache.get(texKey);
    if (cached) return cached;
    const entry = this.textures.getTexture(texKey);
    const mat = new THREE.SpriteMaterial({
      map: entry.tex,
      transparent: true,
      alphaTest: 0.15,
    });
    mat.userData.shared = true;
    this._itemSpriteMatCache.set(texKey, mat);
    return mat;
  }

  _catalogSixFaces(blockId, fallbackKey = null) {
    const entry = getCatalogEntry(blockId);
    const fb = fallbackKey || blockId;
    if (!entry || !entry.f) return [fb, fb, fb, fb, fb, fb];
    const f = entry.f;
    if (typeof f === 'string') {
      const k = f || fb;
      return [k, k, k, k, k, k];
    }
    if (Array.isArray(f) && f.length === 3) {
      const [up, down, side] = f;
      return [side || fb, side || fb, up || fb, down || fb, side || fb, side || fb];
    }
    if (Array.isArray(f) && f.length === 6) {
      return f.map((k) => k || fb);
    }
    return [fb, fb, fb, fb, fb, fb];
  }

  _makeSixFaceMats(faceKeys, opacity, opts = {}) {
    const uniq = new Set(faceKeys);
    if (uniq.size === 1) return this._makeStdMat(faceKeys[0], opacity, opts);
    const map = new Map();
    const mats = faceKeys.map((k) => {
      if (!map.has(k)) map.set(k, this._makeStdMat(k, opacity, opts));
      return map.get(k);
    });
    if (mats.every((m) => m === mats[0])) return mats[0];
    return mats;
  }

  _makeMcElem(from, to, faceDefs, opacity = 1.0, elemRot = null, { castShadow = true, receiveShadow = true } = {}) {
    const { geo, matKeys } = buildMcElementGeometry(from, to, faceDefs, elemRot);
    const mats = matKeys.map((mk) => this._makeStdMat(mk.tex, opacity, { vertexColors: true, ...mk.opts }));
    const mesh = new THREE.Mesh(geo, mats.length === 1 ? mats[0] : mats);
    mesh.castShadow = castShadow && opacity > 0.4;
    mesh.receiveShadow = receiveShadow;
    return mesh;
  }

  _makeMcElementsMerged(elements, opacity = 1.0, { castShadow = true, receiveShadow = true } = {}) {
    const { geo, matKeys } = buildMergedMcElementsGeometry(elements);
    const mats = matKeys.map((mk) => this._makeStdMat(mk.tex, opacity, { vertexColors: true, ...mk.opts }));
    const allSame = mats.length <= 1 || mats.every((m) => m === mats[0]);
    const mesh = new THREE.Mesh(geo, allSame ? mats[0] : mats);
    mesh.castShadow = castShadow && opacity > 0.4;
    mesh.receiveShadow = receiveShadow;
    return mesh;
  }

  _makeSignalSprite(text, bgColor = 'rgba(20, 22, 28, 0.88)', textColor = '#f1f5f9') {
    const cacheKey = `${text}|${bgColor}|${textColor}`;
    let mat = this._signalSpriteMatCache.get(cacheKey);
    if (!mat) {
      const c = document.createElement('canvas');
      c.width = 64; c.height = 64;
      const ctx = c.getContext('2d');
      ctx.fillStyle = bgColor;
      ctx.beginPath();
      ctx.roundRect(10, 14, 44, 36, 10);
      ctx.fill();
      ctx.strokeStyle = 'rgba(255,255,255,0.22)';
      ctx.lineWidth = 2;
      ctx.stroke();
      ctx.fillStyle = textColor;
      ctx.font = 'bold 26px ui-monospace, monospace';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(String(text), 32, 33);
      const tex = new THREE.CanvasTexture(c);
      tex.colorSpace = THREE.SRGBColorSpace;
      mat = new THREE.SpriteMaterial({ map: tex, depthTest: false });
      mat.userData.shared = true;
      this._signalSpriteMatCache.set(cacheKey, mat);
    }
    const sp = new THREE.Sprite(mat);
    sp.scale.set(0.42, 0.42, 1);
    return sp;
  }

  _buildBlockLabelSprite(b, x, y, z) {
    if (!this.xray.showSignalLabels) return null;
    const t = b.type;
    if (t === 'dust' && (b.power | 0) > 0) {
      const sp = this._makeSignalSprite(b.power, 'rgba(155, 22, 18, 0.92)', '#ffffff');
      sp.position.set(x + 0.5, y + 0.34, z + 0.5);
      return sp;
    }
    if (t === 'repeater') {
      const d = Math.max(1, Math.min(4, Number(b.delay ?? b.props?.delay ?? 1) | 0));
      const tag = b.locked ? `${d}L` : `${d}t`;
      const sp = this._makeSignalSprite(tag, b.powered ? 'rgba(155, 22, 18, 0.92)' : 'rgba(20, 24, 34, 0.90)', b.powered ? '#fef08a' : '#cbd5e1');
      sp.position.set(x + 0.5, y + 0.50, z + 0.5);
      return sp;
    }
    if (t === 'comparator' && (b.output | 0) > 0) {
      const sp = this._makeSignalSprite(b.output, 'rgba(20, 24, 34, 0.92)', '#7cc4fa');
      sp.position.set(x + 0.5, y + 0.52, z + 0.5);
      return sp;
    }
    if (t === 'hopper') {
      if (b.locked) {
        const sp = this._makeSignalSprite('LCK', 'rgba(127, 29, 29, 0.92)', '#fca5a5');
        sp.position.set(x + 0.5, y + 1.16, z + 0.5);
        return sp;
      }
      if ((b.signal | 0) > 0) {
        const sp = this._makeSignalSprite(b.signal, 'rgba(20, 24, 34, 0.92)', '#f59e0b');
        sp.position.set(x + 0.5, y + 1.16, z + 0.5);
        return sp;
      }
      return null;
    }
    if (t === 'jukebox') {
      const playing = !!b.has_record || b.props?.has_record === 'true' || !!b.record || !!b.props?.record || (b.signal | 0) > 0;
      if (playing) {
        const sig = (b.signal | 0) || 1;
        const sp = this._makeSignalSprite(`D${sig}`, 'rgba(18, 30, 44, 0.92)', '#38bdf8');
        sp.position.set(x + 0.5, y + 1.18, z + 0.5);
        return sp;
      }
      return null;
    }
    if (t === 'target' && ((b.power | 0) > 0 || (b.signal | 0) > 0)) {
      const v = (b.power | 0) || (b.signal | 0);
      const sp = this._makeSignalSprite(v, 'rgba(155, 22, 18, 0.92)', '#ffffff');
      sp.position.set(x + 0.5, y + 1.18, z + 0.5);
      return sp;
    }
    if (t === 'lectern' || (t === 'container' && b.kind === 'lectern')) {
      const sig = b.signal | 0;
      if (sig > 0 || b.has_book || b.props?.has_book === 'true') {
        const sp = this._makeSignalSprite(sig > 0 ? `P${sig}` : 'BK', 'rgba(20, 24, 34, 0.92)', '#facc15');
        sp.position.set(x + 0.5, y + 1.18, z + 0.5);
        return sp;
      }
      return null;
    }
    if (t === 'daylight_detector') {
      const v = (b.power | 0) || (b.signal | 0);
      if (v > 0) {
        const inv = !!b.inverted || b.props?.inverted === 'true';
        const sp = this._makeSignalSprite(v, inv ? 'rgba(15, 23, 42, 0.92)' : 'rgba(69, 39, 10, 0.92)', inv ? '#7cc4fa' : '#fde047');
        sp.position.set(x + 0.5, y + 0.72, z + 0.5);
        return sp;
      }
      return null;
    }
    if (isCopperBulbType(t)) {
      if (b.lit || b.props?.lit === 'true') {
        const sp = this._makeSignalSprite('15', 'rgba(69, 39, 10, 0.92)', '#fbbf24');
        sp.position.set(x + 0.5, y + 1.18, z + 0.5);
        return sp;
      }
      return null;
    }
    if ((t === 'container' || CONTAINER_KINDS.has(t)) && (b.signal | 0) > 0) {
      const sp = this._makeSignalSprite(b.signal, 'rgba(20, 24, 34, 0.92)', '#f59e0b');
      sp.position.set(x + 0.5, y + 1.18, z + 0.5);
      return sp;
    }
    if ((t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') && ((b.power | 0) > 0 || (b.frequency | 0) > 0)) {
      const freq = (b.power | 0) || (b.frequency | 0);
      const sp = this._makeSignalSprite(`F${freq}`, 'rgba(12, 34, 44, 0.92)', '#22d3ee');
      sp.position.set(x + 0.5, y + 1.12, z + 0.5);
      return sp;
    }
    return null;
  }

  /** Fast zero-rebuild in-place material swap for hot redstone power/lit toggles during 60fps simulation. */
  _tryPatchBlockInPlace(prev, info) {
    this._lastPatchChangedShadow = false;
    const node = prev.node;
    const b = info.b;
    const t = b.type;
    if (!node) {
      // Fast O(1) in-place update for instanced Redstone components (repeater, comparator, torch)
      if (prev.instanced && prev.block && prev.block.type === t) {
        const nextRs = this._getInstancedRedstoneSpec(b, info.op, info.x, info.y, info.z);
        if (nextRs) {
          const oldPoolKey = prev.rsPoolKey;
          const newPoolKey = nextRs.poolKey;
          const key = posKey(info.x, info.y, info.z);
          if (oldPoolKey !== newPoolKey) {
            const oldMap = this._rsPoolEntries.get(oldPoolKey);
            if (oldMap) oldMap.delete(key);
            this._dirtyRsPools.add(oldPoolKey);
            let newMap = this._rsPoolEntries.get(newPoolKey);
            if (!newMap) { newMap = new Map(); this._rsPoolEntries.set(newPoolKey, newMap); }
            prev.rsPoolKey = newPoolKey;
            prev.rsMatrix.copy(nextRs.matrix);
            prev.pickBoxes = nextRs.pickBoxes;
            if (nextRs.kind === 'dust') {
              prev.dustShowDot = nextRs.showDot;
              prev.dustArmMask = nextRs.armMask;
              prev.dustClimbMask = nextRs.climbMask;
              prev.dustPower = nextRs.power;
            }
            newMap.set(key, prev);
            this._dirtyRsPools.add(newPoolKey);
          } else {
            prev.rsMatrix.copy(nextRs.matrix);
            prev.pickBoxes = nextRs.pickBoxes;
            if (nextRs.kind === 'dust') {
              prev.dustShowDot = nextRs.showDot;
              prev.dustArmMask = nextRs.armMask;
              prev.dustClimbMask = nextRs.climbMask;
              prev.dustPower = nextRs.power;
            }
            this._dirtyRsPools.add(newPoolKey);
          }
          prev.sig = info.sig;
          prev.block = b;
          if (prev.labelSprite) {
            this.labelGroup.remove(prev.labelSprite);
            prev.labelSprite = null;
          }
          const nextLbl = this._buildBlockLabelSprite(b, info.x, info.y, info.z);
          if (nextLbl) {
            this.labelGroup.add(nextLbl);
            prev.labelSprite = nextLbl;
          }
          return true;
        }
      }
      // Fast O(1) in-place patch for batched hopper lock ring & static container signal/item changes without chunk rebuild!
      if (prev.batched && prev.block && prev.block.type === t) {
        const ob = prev.block;
        const canPatchBatched =
          (t === 'hopper' && (ob.facing || ob.props?.facing || 'down') === (b.facing || b.props?.facing || 'down')) ||
          (t === 'daylight_detector' && (!!ob.inverted || ob.props?.inverted === 'true') === (!!b.inverted || b.props?.inverted === 'true')) ||
          ((t === 'lectern' || (t === 'container' && b.kind === 'lectern')) &&
            (ob.facing || ob.props?.facing || 'south') === (b.facing || b.props?.facing || 'south') &&
            (ob.props?.has_book === 'true' || !!ob.has_book || (ob.signal | 0) > 0) === (b.props?.has_book === 'true' || !!b.has_book || (b.signal | 0) > 0)) ||
          ((t === 'dropper' || t === 'dispenser') && (ob.facing || ob.props?.facing || 'east') === (b.facing || b.props?.facing || 'east')) ||
          ((t === 'barrel' || (t === 'container' && b.kind === 'barrel')) &&
            (ob.facing || ob.props?.facing || 'up') === (b.facing || b.props?.facing || 'up') &&
            (ob.props?.open === 'true') === (b.props?.open === 'true')) ||
          ((t === 'crafter' || (t === 'container' && b.kind === 'crafter')) &&
            (ob.facing || ob.props?.facing || 'south') === (b.facing || b.props?.facing || 'south') &&
            (ob.orientation || ob.props?.orientation || '') === (b.orientation || b.props?.orientation || '') &&
            (!!ob.crafting || ob.props?.crafting === 'true') === (!!b.crafting || b.props?.crafting === 'true') &&
            (!!ob.triggered || ob.props?.triggered === 'true') === (!!b.triggered || b.props?.triggered === 'true')) ||
          (t === 'target') ||
          ((t === 'furnace' || t === 'blast_furnace' || t === 'smoker' || (t === 'container' && (b.kind === 'furnace' || b.kind === 'blast_furnace' || b.kind === 'smoker'))) &&
            (ob.facing || ob.props?.facing || 'south') === (b.facing || b.props?.facing || 'south') &&
            (!!ob.lit || ob.props?.lit === 'true') === (!!b.lit || b.props?.lit === 'true') &&
            getMcId(ob) === getMcId(b)) ||
          ((t === 'shulker_box' || t.endsWith('_shulker_box') || (t === 'container' && b.kind === 'shulker_box')) &&
            (ob.facing || ob.props?.facing || 'up') === (b.facing || b.props?.facing || 'up') &&
            getMcId(ob) === getMcId(b)) ||
          ((t === 'chest' || t === 'trapped_chest' || t === 'ender_chest' || t === 'copper_chest' ||
            (t === 'container' && (b.kind === 'chest' || b.kind === 'trapped_chest' || b.kind === 'ender_chest' || b.kind === 'copper_chest'))) &&
            (ob.facing || ob.props?.facing || 'south') === (b.facing || b.props?.facing || 'south') &&
            (ob.props?.type || 'single') === (b.props?.type || 'single') &&
            getMcId(ob) === getMcId(b));
        if (canPatchBatched) {
          if (prev.staticSpec?.hasHopperLockRing) {
            const lk = posKey(info.x, info.y, info.z);
            const wasLocked = this._lockedHopperCoords.has(lk);
            const nowLocked = !!b.locked;
            if (nowLocked && !wasLocked) {
              this._lockedHopperCoords.set(lk, [info.x, info.y, info.z]);
              this._lockedHopperDirty = true;
            } else if (!nowLocked && wasLocked) {
              this._lockedHopperCoords.delete(lk);
              this._lockedHopperDirty = true;
            }
          }
          prev.sig = info.sig;
          prev.block = b;
          if (prev.labelSprite) {
            this.labelGroup.remove(prev.labelSprite);
            prev.labelSprite = null;
          }
          const nextLbl = this._buildBlockLabelSprite(b, info.x, info.y, info.z);
          if (nextLbl) {
            this.labelGroup.add(nextLbl);
            prev.labelSprite = nextLbl;
          }
          return true;
        }
      }
      return false;
    }
    const oldB = node.userData?.block;
    if (!oldB || oldB.type !== b.type) return false;
    const op = info.op;

    if (t === 'lamp') {
      const lit = !!b.lit;
      node.material = this._makeStdMat(lit ? 'lamp_on' : 'lamp_off', op, {
        emissive: lit ? 0xffb347 : 0,
        emissiveIntensity: lit ? 0.48 : 0,
        vertexColors: true,
      });
    } else if (isCopperBulbType(t)) {
      const lit = !!b.lit || b.props?.lit === 'true';
      const texKey = resolveCopperBulbTex(b);
      node.material = this._makeStdMat(texKey, op, {
        emissive: lit ? 0xff9e33 : 0,
        emissiveIntensity: lit ? 0.52 : 0,
        vertexColors: true,
      });
    } else if (t === 'observer' && (oldB.facing || 'west') === (b.facing || 'west') && Array.isArray(node.material)) {
      const backIdx = node.userData?.faceMatSlot ? node.userData.faceMatSlot[1] : 1;
      node.material[backIdx] = this._makeStdMat(b.powered ? 'observer_back_on' : 'observer_back_off', op, {
        emissive: b.powered ? 0xff2218 : 0,
        emissiveIntensity: b.powered ? 0.45 : 0,
        vertexColors: true,
      });
    } else if (t === 'torch' && (oldB.attached || 'down') === (b.attached || 'down')) {
      const lit = b.lit !== false;
      const tipMat = this._makeStdMat(lit ? 'torch_head_on' : 'torch_head_off', op, {
        emissive: lit ? 0xd91810 : 0x000000,
        emissiveIntensity: lit ? 0.55 : 0,
        vertexColors: true,
      });
      let patched = false;
      node.traverse((ch) => {
        if (ch.userData?.isTorchTip) { ch.material = tipMat; patched = true; }
        if (ch.userData?.isTorchGlow) { ch.visible = lit && op > 0.3; }
      });
      if (!patched) return false;
    } else if (
      t === 'repeater' &&
      (oldB.facing || 'east') === (b.facing || 'east') &&
      (oldB.delay || 1) === (b.delay || 1) &&
      !!oldB.locked === !!b.locked
    ) {
      const lit = !!b.powered;
      const topMat = this._makeStdMat(lit ? 'repeater_top_on' : 'repeater_top_off', op, { vertexColors: true });
      const tipMat = this._makeStdMat(lit ? 'torch_head_on' : 'torch_head_off', op, {
        emissive: lit ? 0xd91810 : 0x000000,
        emissiveIntensity: lit ? 0.55 : 0,
        vertexColors: true,
      });
      if (node.userData?.diodeTopMesh && node.userData?.diodeTipMesh) {
        node.userData.diodeTopMesh.material = topMat;
        node.userData.diodeTipMesh.material = tipMat;
        if (node.userData.diodeGlowGroup) node.userData.diodeGlowGroup.visible = lit && op > 0.3;
      } else {
        const base = node.children[0];
        if (!base || !Array.isArray(base.material)) return false;
        base.material[0] = topMat;
        let patched = false;
        node.traverse((ch) => {
          if (ch.userData?.isTorchTip) { ch.material = tipMat; patched = true; }
          if (ch.userData?.isTorchGlow) { ch.visible = lit && op > 0.3; }
        });
        if (!patched) return false;
      }
    } else if (
      t === 'comparator' &&
      (oldB.facing || 'east') === (b.facing || 'east') &&
      (oldB.mode || 'compare') === (b.mode || 'compare')
    ) {
      const outLit = (b.output | 0) > 0;
      const topMat = this._makeStdMat(outLit ? 'comparator_top_on' : 'comparator_top_off', op, { vertexColors: true });
      const tipMat = this._makeStdMat(outLit ? 'torch_head_on' : 'torch_head_off', op, {
        emissive: outLit ? 0xd91810 : 0x000000,
        emissiveIntensity: outLit ? 0.55 : 0,
        vertexColors: true,
      });
      if (node.userData?.diodeTopMesh && node.userData?.diodeTipMesh) {
        node.userData.diodeTopMesh.material = topMat;
        node.userData.diodeTipMesh.material = tipMat;
        if (node.userData.diodeGlowGroup) node.userData.diodeGlowGroup.visible = outLit && op > 0.3;
      } else {
        const base = node.children[0];
        if (!base || !Array.isArray(base.material)) return false;
        base.material[0] = topMat;
        let patched = 0;
        for (let i = 1; i < node.children.length; i++) {
          const ch = node.children[i];
          if (!ch.userData?.isComparatorRear) continue;
          ch.traverse((sub) => {
            if (sub.userData?.isTorchTip) { sub.material = tipMat; patched++; }
            if (sub.userData?.isTorchGlow) { sub.visible = outLit && op > 0.3; }
          });
        }
        if (!patched) return false;
      }
    } else if (t === 'note_block') {
      const wasPow = !!oldB.powered || oldB.props?.powered === 'true';
      const pow = !!b.powered || b.props?.powered === 'true';
      const noteVal = Number(b.note ?? b.props?.note ?? 0);
      if (pow && !node.isGroup) return false; // rebuild to attach floating pitch-colored musical note sprite!
      // Keep authentic wooden note_block texture (never neon-tint the cube!) and emit pitch-colored musical note sprite
      if (node.isGroup && node.userData.noteSprite) {
        node.userData.noteSprite.visible = pow;
        node.userData.noteSprite.material.color.setHex(notePitchHex(noteVal));
        node.userData.animated = pow;
        if (pow) this._animatedBlockNodes.add(node);
        else this._animatedBlockNodes.delete(node);
      } else if (node.isMesh) {
        node.material = this._makeStdMat('note_block', op, { vertexColors: true });
      }
      if (pow && !wasPow) {
        this._spawnNoteParticle(info.x + 0.5, info.y + 1.08, info.z + 0.5, noteVal);
      }
      if (pow !== wasPow) {
        const aboveKey = posKey(info.x, info.y + 1, info.z);
        const aboveEntry = this._blockMeshes.get(aboveKey);
        if (aboveEntry && (aboveEntry.type === 'dragon_head' || aboveEntry.type === 'dragon_wall_head' || aboveEntry.type === 'piglin_head' || aboveEntry.type === 'piglin_wall_head')) {
          this._selfDirty.add(aboveKey);
        }
      }
    } else if (
      (t === 'rail' || t.endsWith('_rail')) &&
      (oldB.kind || 'normal') === (b.kind || 'normal') &&
      (oldB.props?.shape || oldB.axis || 'north_south') === (b.props?.shape || b.axis || 'north_south') &&
      !!oldB.waterlogged === !!b.waterlogged &&
      oldB.props?.waterlogged === b.props?.waterlogged
    ) {
      const mat = this._makeRailMat(b, op);
      let patched = false;
      node.traverse((ch) => {
        if (ch.userData?.isRailMesh) { ch.material = mat; patched = true; }
      });
      if (!patched) return false;
    } else if (t === 'dust' && !!oldB.dot === !!b.dot && serializeProps(oldB.props) === serializeProps(b.props)) {
      const power = b.power | 0;
      if (node.userData?.isMergedDust) {
        node.material = this._getDustSheetMat(power, op);
      } else {
        const dotMat = this._makeDustMat('redstone_dust_dot', power, op);
        const armMat = this._makeDustMat('redstone_dust_arm', power, op);
        let climbMat = null;
        for (let i = 0; i < node.children.length; i++) {
          const ch = node.children[i];
          const part = ch.userData?.dustPart;
          if (part === 'dot') ch.material = dotMat;
          else if (part === 'arm') ch.material = armMat;
          else if (part === 'line') {
            if (!climbMat) climbMat = this._makeDustMat('redstone_dust_line', power, op);
            ch.material = climbMat;
          }
        }
      }
    } else if (
      t === 'moving_piston' &&
      node.userData?.b36Mover &&
      (oldB.facing || 'east') === (b.facing || 'east') &&
      !!oldB.extending === !!b.extending &&
      (oldB.moved?.type || '') === (b.moved?.type || '') &&
      (oldB.moved?.facing || '') === (b.moved?.facing || '') &&
      !!oldB.moved?.sticky === !!b.moved?.sticky
    ) {
      const dv = node.userData.b36Dv || DIR_VEC[b.facing || 'east'] || [1, 0, 0];
      const prevOff = Number(node.userData.b36CurOffset ?? (Number(oldB.progress || 0) / 3.0 - 1.0));
      const curOff = Number(b.progress || 0) / 3.0 - 1.0;
      node.userData.b36PrevOffset = prevOff;
      node.userData.b36CurOffset = curOff;
      const effOff = prevOff + (curOff - prevOff) * this._tickAlpha;
      node.userData.b36Mover.position.set(dv[0] * effOff, dv[1] * effOff, dv[2] * effOff);
      this._updateB36Rod(node.userData, effOff);
      this._lastPatchChangedShadow = true;
    } else if (
      t === 'lever' &&
      node.userData?.leverHandlePivot &&
      (oldB.attached || '') === (b.attached || '') &&
      (oldB.props?.face || '') === (b.props?.face || '') &&
      (oldB.props?.facing || '') === (b.props?.facing || '')
    ) {
      const isPow = !!b.powered || b.props?.powered === 'true';
      node.userData.leverHandlePivot.rotation.x = isPow ? Math.PI / 4 : -Math.PI / 4;
      this._lastPatchChangedShadow = true;
    } else if (
      (t === 'button' || t.endsWith('_button')) &&
      node.userData?.buttonMesh &&
      !!oldB.wood === !!b.wood &&
      (oldB.attached || '') === (b.attached || '') &&
      (oldB.props?.face || '') === (b.props?.face || '') &&
      (oldB.props?.facing || '') === (b.props?.facing || '')
    ) {
      const isPow = !!b.powered || b.props?.powered === 'true';
      node.userData.buttonMesh.scale.y = isPow ? 0.5 : 1.0;
      this._lastPatchChangedShadow = true;
    } else if (
      (t === 'trapdoor' || t.endsWith('_trapdoor')) &&
      node.userData?.trapdoorHinge &&
      (oldB.facing || oldB.props?.facing || 'north') === (b.facing || b.props?.facing || 'north') &&
      (oldB.props?.half || 'bottom') === (b.props?.half || 'bottom') &&
      getMcId(oldB) === getMcId(b) &&
      !!oldB.waterlogged === !!b.waterlogged &&
      oldB.props?.waterlogged === b.props?.waterlogged
    ) {
      const isOpen = !!b.open || b.props?.open === 'true';
      const isTop = b.props?.half === 'top';
      node.userData.trapdoorHinge.rotation.x = isOpen ? (isTop ? -Math.PI / 2 : Math.PI / 2) : 0;
      this._lastPatchChangedShadow = true;
    } else if (
      (t === 'iron_door' || t === 'oak_door' || t.endsWith('_door')) &&
      node.userData?.doorHinge &&
      (oldB.facing || oldB.props?.facing || 'north') === (b.facing || b.props?.facing || 'north') &&
      (oldB.props?.half || 'lower') === (b.props?.half || 'lower') &&
      (oldB.props?.hinge || 'left') === (b.props?.hinge || 'left') &&
      !!oldB.waterlogged === !!b.waterlogged &&
      oldB.props?.waterlogged === b.props?.waterlogged
    ) {
      const isOpen = !!b.open || b.props?.open === 'true';
      const isRight = b.props?.hinge === 'right';
      node.userData.doorHinge.rotation.y = isOpen ? (isRight ? -Math.PI / 2 : Math.PI / 2) : 0;
      this._lastPatchChangedShadow = true;
    } else if (
      t === 'hopper' &&
      node.userData?.hopperLockRing &&
      (oldB.facing || oldB.props?.facing || 'down') === (b.facing || b.props?.facing || 'down') &&
      !!oldB.waterlogged === !!b.waterlogged &&
      oldB.props?.waterlogged === b.props?.waterlogged
    ) {
      node.userData.hopperLockRing.visible = !!b.locked;
    } else if (
      (t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') &&
      (oldB.facing || oldB.props?.facing || 'north') === (b.facing || b.props?.facing || 'north') &&
      !!oldB.waterlogged === !!b.waterlogged &&
      oldB.props?.waterlogged === b.props?.waterlogged
    ) {
      const lit = (b.power | 0) > 0;
      // Swap between 1-mesh merged static idle tendrils and 1-InstancedMesh animated tendrils cleanly on state transition
      if (lit && node.userData?.sculkStaticTendrils) return false;
      if (!lit && (node.userData?.sculkTendrils || node.userData?.sculkTendrilInstanced)) return false;
      if (node.userData?.sculkTendrilInstanced) {
        node.userData.sculkTendrilInstanced.material = this._makeStdMat(lit ? 'sculk_sensor_tendril_active' : 'sculk_sensor_tendril_inactive', op, {
          cutout: true, side: THREE.DoubleSide, vertexColors: true,
          emissive: lit ? 0x22d3ee : 0, emissiveIntensity: lit ? 0.45 : 0,
        });
      } else if (node.userData?.sculkTendrils) {
        const tendrilMat = this._makeStdMat(lit ? 'sculk_sensor_tendril_active' : 'sculk_sensor_tendril_inactive', op, {
          cutout: true, side: THREE.DoubleSide, vertexColors: true,
          emissive: lit ? 0x22d3ee : 0, emissiveIntensity: lit ? 0.45 : 0,
        });
        for (let i = 0; i < node.userData.sculkTendrils.length; i++) {
          const piv = node.userData.sculkTendrils[i];
          if (piv.children[0]) piv.children[0].material = tendrilMat;
          if (!lit) piv.rotation.z = 0;
        }
      }
      if (node.userData?.sculkAmethyst) {
        const amMat = this._makeStdMat('calibrated_sculk_sensor_amethyst', op, {
          cutout: true, side: THREE.DoubleSide, vertexColors: true,
          emissive: 0x9b5de5, emissiveIntensity: lit ? 0.72 : 0.25,
        });
        for (const am of node.userData.sculkAmethyst) am.material = amMat;
      }
      node.userData.sculkLit = lit;
      if (lit) this._animatedBlockNodes.add(node);
      else this._animatedBlockNodes.delete(node);
    } else if (t === 'daylight_detector' && Array.isArray(node.material)) {
      const inv = !!b.inverted || b.props?.inverted === 'true';
      node.material[0] = this._makeStdMat(inv ? 'daylight_detector_inverted_top' : 'daylight_detector_top', op, { vertexColors: true });
    } else if (
      t === 'chiseled_bookshelf' &&
      Array.isArray(node.material) &&
      (oldB.facing || oldB.props?.facing || 'north') === (b.facing || b.props?.facing || 'north')
    ) {
      const bits = this._getChiseledBookshelfBits(b, info.x, info.y, info.z);
      const frontKey = bits === '000000'
        ? 'chiseled_bookshelf_empty'
        : (bits === '111111' ? 'chiseled_bookshelf_occupied' : `chiseled_bookshelf_slots_${bits}`);
      const frontIdx = node.userData?.faceMatSlot ? node.userData.faceMatSlot[5] : 5;
      node.material[frontIdx] = this._makeStdMat(frontKey, op, { vertexColors: true });
    } else if (
      (t === 'composter' || (t === 'container' && b.kind === 'composter')) &&
      node.userData?.composterFill
    ) {
      const lvl = Math.min(8, Math.max(0, Number(b.signal ?? b.props?.level ?? 0)));
      const fill = node.userData.composterFill;
      fill.visible = lvl > 0;
      if (lvl > 0) {
        const fillY = Math.min(15, 1 + lvl * 2);
        fill.position.y = (fillY - 15) / 16;
        fill.material = this._makeStdMat(lvl >= 8 ? 'composter_ready' : 'composter_compost', op, { vertexColors: true });
      }
    } else if (
      (t === 'cauldron' || t === 'water_cauldron' || t === 'lava_cauldron' || t === 'powder_snow_cauldron' || (t === 'container' && b.kind === 'cauldron')) &&
      node.userData?.cauldronFill
    ) {
      const mcId = getMcId(b) || (t === 'container' ? (b.kind || 'cauldron') : t);
      const lvl = Number(b.signal ?? b.props?.level ?? (mcId === 'lava_cauldron' ? 3 : 0));
      const fill = node.userData.cauldronFill;
      const show = mcId === 'lava_cauldron' || lvl > 0;
      fill.visible = show;
      if (show) {
        const fy = mcId === 'lava_cauldron' ? 15 : (6 + Math.min(3, Math.max(1, lvl)) * 3);
        const ftex = mcId === 'lava_cauldron' ? 'lava' : (mcId === 'powder_snow_cauldron' ? 'powder_snow' : 'water');
        fill.position.y = (fy - 15) / 16;
        fill.material = this._makeStdMat(ftex, op, {
          vertexColors: true,
          ...(mcId === 'lava_cauldron' ? { emissive: 0xff6a00, emissiveIntensity: 0.35 } : {}),
        });
        fill.renderOrder = ftex === 'water' ? 2 : 0;
      }
    } else if (
      (t === 'lectern' || (t === 'container' && b.kind === 'lectern')) &&
      node.userData?.lecternBook &&
      (oldB.facing || oldB.props?.facing || 'south') === (b.facing || b.props?.facing || 'south')
    ) {
      const hasBook = b.props?.has_book === 'true' || b.props?.has_book === true || !!b.has_book || (b.signal | 0) > 0;
      node.userData.lecternBook.visible = hasBook;
    } else if (
      (t === 'lightning_rod' || t.endsWith('_lightning_rod')) &&
      node.userData?.lightningRodMesh &&
      (oldB.facing || oldB.props?.facing || 'up') === (b.facing || b.props?.facing || 'up') &&
      !!oldB.waterlogged === !!b.waterlogged &&
      oldB.props?.waterlogged === b.props?.waterlogged
    ) {
      const pow = !!b.powered || b.props?.powered === 'true';
      const baseTex = node.userData.lightningRodBaseTex || t;
      node.userData.lightningRodMesh.material = this._makeStdMat(pow ? 'lightning_rod_on' : baseTex, op, {
        vertexColors: true,
        ...(pow ? { emissive: 0xd8f8ff, emissiveIntensity: 0.85 } : {}),
      });
      if (node.userData.lightningSparks) {
        node.userData.lightningSparks.visible = pow && op > 0.3;
      }
      node.userData.animated = pow;
      if (pow) this._animatedBlockNodes.add(node);
      else this._animatedBlockNodes.delete(node);
    } else if (
      (t === 'redstone_ore' || t === 'deepslate_redstone_ore') &&
      node.userData?.redstoneOreMesh
    ) {
      const lit = b.lit === true || b.props?.lit === 'true';
      const oreTex = node.userData.redstoneOreTex || t;
      node.userData.redstoneOreMesh.material = this._makeStdMat(oreTex, op, {
        vertexColors: true,
        ...(lit ? { emissive: 0xffc4b8, emissiveIntensity: 0.22, emissiveMap: oreTex } : {}),
      });
      if (node.userData.redstoneOreSparks) {
        node.userData.redstoneOreSparks.visible = lit && op > 0.3;
      }
      node.userData.animated = lit;
      if (lit) this._animatedBlockNodes.add(node);
      else this._animatedBlockNodes.delete(node);
    } else {
      return false;
    }

    prev.sig = info.sig;
    node.userData.block = b;
    if (prev.labelSprite) {
      this.labelGroup.remove(prev.labelSprite);
      prev.labelSprite = null;
    }
    const nextLbl = this._buildBlockLabelSprite(b, info.x, info.y, info.z);
    if (nextLbl) {
      this.labelGroup.add(nextLbl);
      prev.labelSprite = nextLbl;
    }
    return true;
  }

  _computeSceneKey() {
    return [
      this.xray.minX,
      this.xray.maxX,
      this.xray.minY,
      this.xray.maxY,
      this.xray.minZ,
      this.xray.maxZ,
      this.xray.ghostY ?? 'n',
      Math.round((this.xray.ghostOpacity ?? 0.25) * 1000),
      Math.round(this.xray.solidOpacity * 1000),
      Math.round(this.xray.containerOpacity * 1000),
      Math.round(this.xray.redstoneOpacity * 1000),
      this.xray.showSignalLabels ? 1 : 0,
      this.envMode,
      getCatalogEntry('stone') ? 1 : 0,
    ].join('|');
  }

  _effectiveBlockOpacity(b) {
    let op = this._categoryOpacity(b.type);
    if (this.xray.ghostY !== null && b.pos && b.pos[1] === this.xray.ghostY) {
      op = Math.min(op, this.xray.ghostOpacity ?? 0.25);
    }
    return op;
  }

  _isOccluderBlock(nb) {
    if (!nb) return false;
    if (FULL_OCCLUDER_EXCLUDE.has(nb.type)) return false;
    if (
      nb.type.endsWith('copper_golem_statue') ||
      nb.type.endsWith('_copper_chest') ||
      nb.type.endsWith('_lightning_rod')
    ) return false;
    if (nb.type === 'container' && nb.kind && FULL_OCCLUDER_EXCLUDE.has(nb.kind)) return false;
    if ((nb.type === 'piston' || nb.type === 'sticky_piston') && nb.extended) return false;
    const cat = getCatalogEntry(nb.type);
    if (cat) {
      if (cat.tr) return false;
      if (cat.shape === 'slab') return nb.props?.type === 'double';
      if (cat.shape !== 'cube' && cat.shape !== 'shulker') return false;
    } else if (
      nb.type.includes('glass') || nb.type.endsWith('_leaves') ||
      nb.type === 'ice' || nb.type === 'frosted_ice'
    ) {
      return false;
    }
    return true;
  }

  _isSolidAt(x, y, z) {
    if (x < this.xray.minX || x > this.xray.maxX || y < this.xray.minY || y > this.xray.maxY || z < this.xray.minZ || z > this.xray.maxZ) return false;
    if (this.xray.ghostY !== null && y === this.xray.ghostY) return false;
    const nb = this._posLookup.get(posKey(x, y, z));
    if (!this._isOccluderBlock(nb)) return false;
    return this._categoryOpacity(nb.type) > 0.7;
  }

  _isFullOpaqueAt(x, y, z) {
    if (x < this.xray.minX || x > this.xray.maxX || y < this.xray.minY || y > this.xray.maxY || z < this.xray.minZ || z > this.xray.maxZ) return false;
    if (this.xray.ghostY !== null && y === this.xray.ghostY) return false;
    const nb = this._posLookup.get(posKey(x, y, z));
    if (!this._isOccluderBlock(nb)) return false;
    return this._categoryOpacity(nb.type) >= 0.99;
  }

  _makeBlockInfo(b) {
    if (!b || !b.pos || b.type === 'air') return null;
    const [x, y, z] = b.pos;
    if (x < this.xray.minX || x > this.xray.maxX || y < this.xray.minY || y > this.xray.maxY || z < this.xray.minZ || z > this.xray.maxZ) return null;
    const op = this._effectiveBlockOpacity(b);
    if (op <= 0.01) return null;
    const occBase = this._isOccluderBlock(b);
    return {
      b,
      x,
      y,
      z,
      op,
      sig: blockSig(b, op),
      isOccluder: occBase && op > 0.7,
      isFullOpaque: occBase && op >= 0.99,
      isFullCube: occBase || isFullCubeTranslucent(b.type),
    };
  }

  _resetWorldBounds() {
    const wb = this._worldBounds;
    wb.minX = Infinity; wb.minY = Infinity; wb.minZ = Infinity;
    wb.maxX = -Infinity; wb.maxY = -Infinity; wb.maxZ = -Infinity;
    wb.dirty = false;
  }

  _expandWorldBounds(x, y, z) {
    const wb = this._worldBounds;
    if (wb.dirty) return;
    if (x < wb.minX) wb.minX = x;
    if (y < wb.minY) wb.minY = y;
    if (z < wb.minZ) wb.minZ = z;
    if (x > wb.maxX) wb.maxX = x;
    if (y > wb.maxY) wb.maxY = y;
    if (z > wb.maxZ) wb.maxZ = z;
  }

  _ensureWorldBounds() {
    const wb = this._worldBounds;
    if (!wb.dirty) return wb;
    let minX = Infinity, minY = Infinity, minZ = Infinity;
    let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
    for (const entry of this._blockMeshes.values()) {
      if (!entry.node && !entry.batched) continue;
      if (entry.x < minX) minX = entry.x;
      if (entry.y < minY) minY = entry.y;
      if (entry.z < minZ) minZ = entry.z;
      if (entry.x > maxX) maxX = entry.x;
      if (entry.y > maxY) maxY = entry.y;
      if (entry.z > maxZ) maxZ = entry.z;
    }
    wb.minX = minX; wb.minY = minY; wb.minZ = minZ;
    wb.maxX = maxX; wb.maxY = maxY; wb.maxZ = maxZ;
    wb.dirty = false;
    return wb;
  }

  _markBoundsDirtyIfEdge(x, y, z) {
    const wb = this._worldBounds;
    if (wb.dirty) return;
    if (x <= wb.minX || x >= wb.maxX || y <= wb.minY || y >= wb.maxY || z <= wb.minZ || z >= wb.maxZ) {
      wb.dirty = true;
    }
  }

  setPlaybackActive(playing) {
    const next = !!playing;
    const changed = this._isPlaying !== next;
    this._isPlaying = next;
    this._simPaused = !next;
    if (!this._isPlaying) {
      if (this._shadowUpdatePending) this._markShadowDirty(true);
      if (this._tickAlpha < 1.0) this.setTickInterpolation(1.0);
    }
    if (changed && this._entityMeshes?.size) {
      this._rebuildStaticMobSuperBatch();
      this.requestRender();
    }
  }

  _markShadowDirty(force = false) {
    if (this._isOrbitDragging && !force) {
      this._shadowUpdatePending = true;
      return;
    }
    const now = performance.now();
    if (force || !this._isPlaying || now - this._lastShadowUpdateMs >= this._shadowIntervalMs) {
      this.renderer.shadowMap.needsUpdate = true;
      this._lastShadowUpdateMs = now;
      this._shadowUpdatePending = false;
    } else {
      this._shadowUpdatePending = true;
    }
  }

  /** Smooth 60 FPS sub-tick interpolation for B36 moving pistons, entity positions/yaw, and mob walk limb swings. */
  setTickInterpolation(alpha) {
    const a = Math.max(0, Math.min(1, Number(alpha)));
    this._tickAlpha = a;
    let moved = false;

    for (const grp of this._b36Nodes) {
      const ud = grp.userData;
      if (!ud?.b36Mover || !ud.b36Dv) continue;
      const prevOff = ud.b36PrevOffset;
      const curOff = ud.b36CurOffset;
      if (prevOff === curOff) continue;
      const off = prevOff + (curOff - prevOff) * a;
      const dv = ud.b36Dv;
      ud.b36Mover.position.set(dv[0] * off, dv[1] * off, dv[2] * off);
      this._updateB36Rod(ud, off);
      moved = true;
    }

    for (const entry of this._entityMeshes.values()) {
      const grp = entry.grp;
      if (!grp) continue;
      if (entry.prevPos && entry.curPos && entry.prevPos.distanceToSquared(entry.curPos) > 1e-8) {
        grp.position.lerpVectors(entry.prevPos, entry.curPos, a);
        moved = true;
      }
      if (entry.prevYaw !== undefined && entry.curYaw !== undefined) {
        let dYaw = entry.curYaw - entry.prevYaw;
        while (dYaw > Math.PI) dYaw -= Math.PI * 2;
        while (dYaw < -Math.PI) dYaw += Math.PI * 2;
        if (Math.abs(dYaw) > 1e-5) {
          grp.rotation.y = entry.prevYaw + dYaw * a;
          moved = true;
        }
      }
      if (entry.prevPitch !== undefined && entry.curPitch !== undefined) {
        const dPitch = entry.curPitch - entry.prevPitch;
        if (Math.abs(dPitch) > 1e-5) {
          grp.rotation.x = entry.prevPitch + dPitch * a;
          moved = true;
        }
      }
      const limbs = grp.userData?.swingLimbs;
      if (limbs && limbs.length) {
        const spd = entry.horizSpeed || 0;
        if (spd > 0.004) {
          const ph = entry.prevWalkPhase + (entry.walkPhase - entry.prevWalkPhase) * a;
          const gain = Math.min(1.0, spd * 4.2);
          const s = Math.sin(ph) * gain;
          for (let i = 0; i < limbs.length; i++) {
            const lb = limbs[i];
            if (lb.axis === 'y') lb.pivot.rotation.y = (lb.baseRot || 0) + s * lb.sign * lb.amp;
            else lb.pivot.rotation.x = s * lb.sign * lb.amp;
          }
          moved = true;
        } else {
          let decayed = false;
          for (let i = 0; i < limbs.length; i++) {
            const lb = limbs[i];
            if (lb.axis === 'y') {
              const base = lb.baseRot || 0;
              const diff = lb.pivot.rotation.y - base;
              if (Math.abs(diff) > 1e-3) {
                lb.pivot.rotation.y = base + diff * 0.65;
                decayed = true;
              } else if (diff !== 0) {
                lb.pivot.rotation.y = base;
              }
            } else if (lb.pivot.rotation.x !== 0) {
              lb.pivot.rotation.x *= 0.65;
              if (Math.abs(lb.pivot.rotation.x) < 1e-3) lb.pivot.rotation.x = 0;
              decayed = true;
            }
          }
          if (decayed) moved = true;
        }
      }
    }

    // Smooth sub-tick interpolation for instanced minecart batches
    if (this._instancedMinecarts.size > 0) {
      const pos = this._tmpVec3;
      const quat = this._tmpQuat;
      const hullQ = this._tmpQuat2.setFromAxisAngle(this._tmpVec3b.set(0, 1, 0), Math.PI / 2);
      const euler = this._tmpEuler;
      const sc = this._tmpScale.set(1, 1, 1);
      for (const batch of this._instancedMinecarts.values()) {
        let batchMoved = false;
        const list = batch.entries;
        for (let i = 0; i < list.length; i++) {
          const it = list[i];
          const posMoved = it.prevPos.distanceToSquared(it.curPos) > 1e-8;
          let dYaw = it.curYaw - it.prevYaw;
          while (dYaw > Math.PI) dYaw -= Math.PI * 2;
          while (dYaw < -Math.PI) dYaw += Math.PI * 2;
          const yawMoved = Math.abs(dYaw) > 1e-5;
          const dPitch = it.curPitch - it.prevPitch;
          const pitchMoved = Math.abs(dPitch) > 1e-5;
          if (!posMoved && !yawMoved && !pitchMoved) continue;
          pos.lerpVectors(it.prevPos, it.curPos, a);
          euler.set(it.prevPitch + dPitch * a, it.prevYaw + dYaw * a, 0, 'YXZ');
          quat.setFromEuler(euler).multiply(hullQ);
          this._tmpMat4.compose(pos, quat, sc);
          batch.hullMesh.setMatrixAt(i, this._tmpMat4);
          if (batch.payloadMesh) batch.payloadMesh.setMatrixAt(i, this._tmpMat4);
          batchMoved = true;
        }
        if (batchMoved) {
          batch.hullMesh.instanceMatrix.needsUpdate = true;
          if (batch.payloadMesh) batch.payloadMesh.instanceMatrix.needsUpdate = true;
          moved = true;
        }
      }
    }

    // Smooth sub-tick interpolation + limb walk swing for instanced mob batches
    if (this._instancedMobs.size > 0) {
      if (this._writeInstancedMobMatrices(a, false)) {
        moved = true;
      }
    }

    if (moved) {
      if (this._dynMobBuckets.length > 0) this._updateDynamicMobAtlasBatch();
      this.requestRender();
    }
  }

  _shouldMarkNeighbors(prev, info) {
    const pOcc = !!(prev && (prev.isOccluder || prev.isFullOpaque));
    const nOcc = !!(info && (info.isOccluder || info.isFullOpaque));
    if (pOcc || nOcc) return true;
    const pt = prev ? prev.type : 'air';
    const nt = info ? info.b.type : 'air';
    // Non-opaque -> non-opaque transitions skip neighbor-AO chunk rebuilds unless either block participates
    // in neighbor-connected meshing (dust, fluids, stairs, panes, fences, walls, glass/slime/honey, beacons, conduits, chests, skulls, note_blocks)
    const isNeighborConnected = (t) => (
      t === 'dust' || t === 'water' || t === 'lava' || t === 'bubble_column' ||
      t === 'chest' || t === 'trapped_chest' || t === 'copper_chest' || t === 'container' ||
      t === 'glass' || t === 'tinted_glass' || t === 'ice' || t === 'frosted_ice' ||
      t === 'slime' || t === 'slime_block' || t === 'honey' || t === 'honey_block' ||
      t === 'beacon' || t === 'conduit' || t === 'note_block' || t === 'iron_bars' ||
      t.endsWith('_stairs') || t.endsWith('_pane') || t.endsWith('_fence') || t.endsWith('_wall') ||
      t.endsWith('_stained_glass') || t.endsWith('_head') || t.endsWith('_skull') || t.endsWith('_rail') || t === 'rail'
    );
    return isNeighborConnected(pt) || isNeighborConnected(nt);
  }

  _specPassMask(spec) {
    if (!spec) return 14;
    let mask = 1 << (spec.pass || 1);
    if (spec.innerCore?.pass) mask |= (1 << spec.innerCore.pass);
    if (spec.waterlogged) mask |= (1 << 3);
    if (Array.isArray(spec.boxes)) {
      for (let i = 0; i < spec.boxes.length; i++) {
        const bp = spec.boxes[i]?.pass;
        if (bp) mask |= (1 << bp);
      }
    }
    return mask;
  }

  _markChunkDirty(ck, passMask = 14) {
    const ch = this._chunks.get(ck);
    if (ch) ch.dirtyPasses = (ch.dirtyPasses || 0) | passMask;
    this._dirtyChunks.add(ck);
  }

  /**
   * Build 4-pass chunked static mesh specification for full cubes, emissive cubes, cutout blocks
   * (glass, leaves, grates, panes, trapdoors, ladders, vines, scaffolding, cross plants),
   * translucent self-culling blocks (stained glass, tinted glass, ice, slime/honey outer shells),
   * and opaque sub-voxel primitives (slabs, carpets, snow, stairs, slime/honey inner cores, hoppers).
   * Keeps chunking active even during X-Ray (op < 0.99 -> Pass 3 quantized by opacity).
   */
  _getStaticCubeSpec(b, op, bx = 0, by = 0, bz = 0) {
    if (!b || op <= 0.01) return null;
    const t = b.type;
    const props = b.props || {};
    const isWaterlogged = (b.waterlogged === true || props.waterlogged === 'true') &&
      t !== 'water' && t !== 'lava' && t !== 'bubble_column' && t !== 'moving_piston';
    const spec = this._getStaticCubeSpecCore(b, op, bx, by, bz);
    if (spec && isWaterlogged && !spec.isFullCube) {
      spec.waterlogged = true;
    }
    return spec;
  }

  _getStaticCubeSpecCore(b, op, bx = 0, by = 0, bz = 0) {
    if (!b || op <= 0.01) return null;
    const t = b.type;
    if (t === 'shelf' || t.endsWith('_shelf')) return null;
    const props = b.props || {};
    const withWl = (spec) => spec;
    const opKey = quantizeOpacity(op);
    const isXrayTrans = opKey < 990;

    // 00. W16-GL1 + W19-GL1: Chunk-Batched Sloped Fluids (`water` & `bubble_column` -> Pass 3 DoubleSide animTex:'water'; `lava` -> Pass 1 FrontSide animTex:'lava')!
    if (t === 'water' || t === 'lava' || t === 'bubble_column') {
      const isLava = t === 'lava';
      const isBubble = t === 'bubble_column';
      const bubbleDrag = isBubble && (b.drag === true || props.drag === 'true' || props.drag === true);
      return {
        kind: 'fluid',
        isLava,
        isBubble,
        bubbleDrag,
        bubbleColumn: isBubble ? { drag: bubbleDrag } : null,
        pass: isLava ? (isXrayTrans ? 3 : 1) : 3,
        opKey,
        emHex: isLava ? 0xff6a00 : 0,
        emInt: isLava ? 0.35 : 0,
        doubleSide: !isLava,
        castShadow: false,
        isFullCube: false,
        animTex: isLava ? 'lava' : 'water',
        pickBoxes: [[0, 0, 0, 1, isBubble ? 1 : (14 / 16), 1]],
      };
    }

    // 00b. Track 2.5: End Portal (`end_portal`) Animated Starry Void Surface -> Pass 1 Chunk Atlas (0 extra DC, 0 CDN 404 risk)!
    if (t === 'end_portal') {
      const vf = {
        up: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
        down: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
        north: { tex: 'end_portal_void', uv: [0, 4, 16, 16] },
        south: { tex: 'end_portal_void', uv: [0, 4, 16, 16] },
        east: { tex: 'end_portal_void', uv: [0, 4, 16, 16] },
        west: { tex: 'end_portal_void', uv: [0, 4, 16, 16] },
      };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0x0f293a,
        emInt: 0.55,
        doubleSide: false,
        castShadow: false,
        isFullCube: false,
        animTex: 'end_portal_void',
        pickBoxes: [[0, 0, 0, 1, 12 / 16, 1]],
        boxes: [{ from: [0, 0, 0], to: [16, 12, 16], faces: vf }],
      };
    }

    // 00c. W18-V10: End Gateway (`end_gateway`) Starfield Cube + Optional Vertical Magenta Beam -> Chunk Atlas (0 extra DC)!
    if (t === 'end_gateway') {
      const vf = {
        up: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
        down: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
        north: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
        south: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
        east: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
        west: { tex: 'end_portal_void', uv: [0, 0, 16, 16] },
      };
      const showBeam = !!b.beam || props.beam === 'true' || !!b.block_entity?.beam ||
        (b.block_entity?.Age !== undefined && Number(b.block_entity.Age) >= 0 && Number(b.block_entity.Age) < 200);
      const boxes = [{ from: [0, 0, 0], to: [16, 16, 16], pass: isXrayTrans ? 3 : 1, emHex: 0x164e63, emInt: 0.60, faces: vf }];
      if (showBeam) {
        const bf = {
          north: { tex: 'white_concrete', uv: [0, 0, 16, 16] },
          south: { tex: 'white_concrete', uv: [0, 0, 16, 16] },
          east:  { tex: 'white_concrete', uv: [0, 0, 16, 16] },
          west:  { tex: 'white_concrete', uv: [0, 0, 16, 16] },
        };
        boxes.push(
          { from: [6, 16, 6], to: [10, 64, 10], pass: 3, tint: 0xd946ef, emHex: 0xd946ef, emInt: 0.72, castShadow: false, faces: bf },
          { from: [6, -32, 6], to: [10, 0, 10], pass: 3, tint: 0xd946ef, emHex: 0xd946ef, emInt: 0.72, castShadow: false, faces: bf },
        );
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0x164e63,
        emInt: 0.60,
        doubleSide: false,
        castShadow: false,
        isFullCube: !showBeam,
        animTex: 'end_portal_void',
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
        boxes,
      };
    }

    // 0. W15-GL2: Inactive Conduit (< 16 prismarine ring blocks) -> Pass 1 Chunk Box!
    if (t === 'conduit') {
      let frameCount = 0;
      if (this._posLookup) {
        for (let dx = -2; dx <= 2; dx++) {
          for (let dy = -2; dy <= 2; dy++) {
            for (let dz = -2; dz <= 2; dz++) {
              const ax = Math.abs(dx), ay = Math.abs(dy), az = Math.abs(dz);
              if (!((dz === 0 && (ax === 2 || ay === 2)) || (dx === 0 && (ay === 2 || az === 2)) || (dy === 0 && (ax === 2 || az === 2)))) continue;
              const nb = this._posLookup.get(posKey(bx + dx, by + dy, bz + dz));
              if (!nb) continue;
              const nt = getMcId(nb) || nb.type;
              if (nt === 'prismarine' || nt === 'prismarine_bricks' || nt === 'dark_prismarine' || nt === 'sea_lantern') frameCount++;
            }
          }
        }
      }
      if (frameCount >= 16) return null; // Active conduit stays dynamic for animated cage/eye/wind!
      const cf = { up: { tex: 'conduit' }, down: { tex: 'conduit' }, north: { tex: 'conduit' }, south: { tex: 'conduit' }, east: { tex: 'conduit' }, west: { tex: 'conduit' } };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[5 / 16, 5 / 16, 5 / 16, 11 / 16, 11 / 16, 11 / 16]],
        boxes: [{ from: [5, 5, 5], to: [11, 11, 11], faces: cf }],
      };
    }

    // 0a. W18-GL3: BOTH Idle & Active Sculk Sensor / Calibrated Sculk Sensor keep 8px base (Pass 1) & amethyst (Pass 2) in static chunks;
    // active sensors pool ONLY their 4 wiggling tendrils into ONE global `_globalSculkTendrilPool` InstancedMesh!
    if (t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') {
      const lit = (b.power | 0) > 0 || !!b.powered || props.sculk_sensor_phase === 'active';
      const isCal = t === 'calibrated_sculk_sensor';
      const rotY = isCal ? (FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0) : 0;
      const cutPass = isXrayTrans ? 3 : 2;
      const boxes = [{
        from: [0, 0, 0], to: [16, 8, 16],
        pass: isXrayTrans ? 3 : 1,
        faces: {
          up:    { tex: isCal ? 'calibrated_sculk_sensor_top' : 'sculk_sensor_top', uv: [0, 0, 16, 16] },
          down:  { tex: 'sculk_sensor_bottom', uv: [0, 0, 16, 16] },
          north: { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
          east:  { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
          west:  { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
          south: { tex: isCal ? 'calibrated_sculk_sensor_input_side' : 'sculk_sensor_side', uv: [0, 8, 16, 16] },
        },
      }];
      if (!lit) {
        const tendrilSpecs = [
          { ox: 3, oz: 3, angle: 45 },
          { ox: 13, oz: 3, angle: -45 },
          { ox: 13, oz: 13, angle: 45 },
          { ox: 3, oz: 13, angle: -45 },
        ];
        for (const ts of tendrilSpecs) {
          boxes.push({
            from: [ts.ox - 4, 8, ts.oz],
            to: [ts.ox + 4, 16, ts.oz],
            pass: cutPass,
            doubleSide: true,
            castShadow: false,
            elemRot: { angle: ts.angle, axis: 'y', origin: [ts.ox, 8, ts.oz] },
            faces: { north: { tex: 'sculk_sensor_tendril_inactive', uv: [4, 8, 12, 16] } },
          });
        }
      }
      if (isCal) {
        const amRot = { angle: 45, axis: 'y', origin: [8, 9, 8] };
        const amEmInt = lit ? 0.72 : 0.25;
        boxes.push(
          { from: [8, 8, 1], to: [8, 20, 15], pass: cutPass, doubleSide: true, castShadow: false, emHex: 0x9b5de5, emInt: amEmInt, elemRot: amRot, faces: { east: { tex: 'calibrated_sculk_sensor_amethyst', uv: [0, 4, 16, 16] } } },
          { from: [1, 8, 8], to: [15, 20, 8], pass: cutPass, doubleSide: true, castShadow: false, emHex: 0x9b5de5, emInt: amEmInt, elemRot: amRot, faces: { north: { tex: 'calibrated_sculk_sensor_amethyst', uv: [0, 4, 16, 16] } } },
        );
      }
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 0.5, 1]],
        activeSculkTendrils: lit ? { rotY } : null,
        boxes,
      });
    }

    // 0b. W18-GL3: BOTH Unpowered & Powered Note Block stay in Pass 1 Chunk Cube; powered pools floating note into `_globalNoteQuadPool`!
    if (t === 'note_block') {
      const pow = !!b.powered || props.powered === 'true';
      const noteVal = Number(b.note ?? props.note ?? 0);
      return {
        kind: 'cube',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        faceKeys: ['note_block', 'note_block', 'note_block', 'note_block', 'note_block', 'note_block'],
        rotX: 0, rotY: 0, rotZ: 0,
        emHex: 0, emInt: 0,
        selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
        floatingNote: pow ? { colorHex: notePitchHex(noteVal), baseY: 0.86, scale: 0.42, isJukebox: false } : null,
      };
    }

    // 0c. W15-GL2: Static Pressure Plates -> Pass 1 Chunk Box!
    if (t.endsWith('_pressure_plate')) {
      const pressed = (b.power | 0) > 0 || !!b.powered || props.powered === 'true';
      const h = pressed ? 0.5 : 1.0;
      const tex = this._catalogSixFaces(t, t.includes('oak') ? 'oak_planks' : (t.includes('light_weighted') ? 'gold_block' : (t.includes('heavy_weighted') ? 'iron_block' : 'stone')))[0];
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[1 / 16, 0, 1 / 16, 15 / 16, 2 / 16, 15 / 16]],
        boxes: [{
          from: [1, 0, 1], to: [15, h, 15],
          faces: {
            up: { tex, uv: [1, 1, 15, 15] }, down: { tex, uv: [1, 1, 15, 15] },
            north: { tex, uv: [1, 15, 15, 16] }, south: { tex, uv: [1, 15, 15, 16] },
            east: { tex, uv: [1, 15, 15, 16] }, west: { tex, uv: [1, 15, 15, 16] },
          },
        }],
      });
    }

    // 0d. W15-GL2: Chiseled Bookshelf -> Pass 1 Chunk Cube (with live 6-slot bitmask front face!)
    if (t === 'chiseled_bookshelf') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const bits = this._getChiseledBookshelfBits(b, bx, by, bz);
      const frontKey = bits === '000000'
        ? 'chiseled_bookshelf_empty'
        : (bits === '111111' ? 'chiseled_bookshelf_occupied' : `chiseled_bookshelf_slots_${bits}`);
      return {
        kind: 'cube',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        faceKeys: ['chiseled_bookshelf_side', 'chiseled_bookshelf_side', 'chiseled_bookshelf_top', 'chiseled_bookshelf_top', 'chiseled_bookshelf_side', frontKey],
        rotX: 0, rotY, rotZ: 0,
        emHex: 0, emInt: 0,
        selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
      };
    }

    // 0e. W15-GL2: Beehive & Bee Nest -> Pass 1 Chunk Cube (with honey_level >= 5 front face!)
    if (t === 'beehive' || t === 'bee_nest') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const bFaces = [...this._catalogSixFaces(t, t)];
      if (Number(props.honey_level ?? b.honey_level ?? b.signal ?? 0) >= 5) {
        bFaces[5] = `${t}_front_honey`;
      }
      return {
        kind: 'cube',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        faceKeys: bFaces,
        rotX: 0, rotY, rotZ: 0,
        emHex: 0, emInt: 0,
        selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
      };
    }

    // 0f. W15-GL2 + Track 2.5: Nether Portal thin axis-aligned pane -> Pass 3 Chunk Atlas + animated purple swirl!
    if (t === 'nether_portal') {
      const isZ = (props.axis || b.axis) === 'z';
      const pFrom = isZ ? [6, 0, 0] : [0, 0, 6];
      const pTo = isZ ? [10, 16, 16] : [16, 16, 10];
      return {
        kind: 'boxes',
        pass: 3,
        opKey,
        emHex: 0x9333ea,
        emInt: 0.45,
        doubleSide: false,
        castShadow: false,
        isFullCube: false,
        animTex: 'nether_portal',
        pickBoxes: [[pFrom[0] / 16, 0, pFrom[2] / 16, pTo[0] / 16, 1, pTo[2] / 16]],
        boxes: [{
          from: pFrom, to: pTo,
          faces: {
            east: { tex: 'nether_portal', uv: [0, 0, 16, 16] },
            west: { tex: 'nether_portal', uv: [0, 0, 16, 16] },
            north: { tex: 'nether_portal', uv: [0, 0, 16, 16] },
            south: { tex: 'nether_portal', uv: [0, 0, 16, 16] },
          },
        }],
      };
    }

    // 0g. W15-GL2 + Track 2.5: Fire & Soul Fire crossed flame geometry -> Pass 2 Chunk Atlas + vertical UV anim!
    if (t === 'fire' || t === 'soul_fire') {
      const isSoul = t === 'soul_fire';
      const fTex = isSoul ? 'soul_fire_0' : 'fire_0';
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: isSoul ? 0x38bdf8 : 0xff8c1a,
        emInt: 0.72,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        animTex: fTex,
        pickBoxes: [[0.1, 0, 0.1, 0.9, 0.95, 0.9]],
        boxes: [
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: fTex, uv: [0, 0, 16, 16] } } },
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: fTex, uv: [0, 0, 16, 16] } } },
          { from: [1, 0, 2], to: [15, 14, 2], elemRot: { angle: 12, axis: 'x', origin: [8, 0, 2] }, faces: { north: { tex: fTex, uv: [0, 0, 16, 16] } } },
          { from: [1, 0, 14], to: [15, 14, 14], elemRot: { angle: -12, axis: 'x', origin: [8, 0, 14] }, faces: { south: { tex: fTex, uv: [0, 0, 16, 16] } } },
        ],
      };
    }

    // 0h. W15-GL2 + Track 2.5: Chorus Plant 6-way connected stems ([4..12]^3 center + arms!) -> Pass 1 Chunk Atlas!
    if (t === 'chorus_plant') {
      return withWl({
        kind: 'chorus_plant',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        props,
        pickBoxes: [[4 / 16, 4 / 16, 4 / 16, 12 / 16, 12 / 16, 12 / 16]],
      });
    }

    // 1. Static Hopper (7 boxes merged into Pass 1/Pass 3 chunk; lock ring toggled in-place in labelGroup!)
    if (t === 'hopper') {
      const hSide = 'hopper';
      const hTop = 'hopper_top';
      const hIn = 'hopper_inside';
      const rimFaces = {
        up: { tex: hTop }, down: { tex: hSide },
        north: { tex: hSide }, south: { tex: hSide },
        east: { tex: hSide }, west: { tex: hSide },
      };
      const f = b.facing || props.facing || 'down';
      let spFrom = [6, 0, 6], spTo = [10, 4, 10];
      const spFaces = {
        up: { tex: hSide }, down: { tex: hSide },
        north: { tex: hSide }, south: { tex: hSide },
        east: { tex: hSide }, west: { tex: hSide },
      };
      if (f === 'east') { spFrom = [12, 4, 6]; spTo = [16, 8, 10]; delete spFaces.west; }
      else if (f === 'west') { spFrom = [0, 4, 6]; spTo = [4, 8, 10]; delete spFaces.east; }
      else if (f === 'south') { spFrom = [6, 4, 12]; spTo = [10, 8, 16]; delete spFaces.north; }
      else if (f === 'north') { spFrom = [6, 4, 0]; spTo = [10, 8, 4]; delete spFaces.south; }
      else { delete spFaces.up; }
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        hasHopperLockRing: true,
        pickBoxes: [
          [0, 10 / 16, 0, 1, 1, 1],
          [4 / 16, 0, 4 / 16, 12 / 16, 10 / 16, 12 / 16],
        ],
        boxes: [
          { from: [2, 10, 2], to: [14, 11, 14], faces: { up: { tex: hIn, uv: [2, 2, 14, 14] }, down: { tex: hSide } } },
          { from: [0, 10, 0], to: [16, 16, 2], faces: rimFaces },
          { from: [0, 10, 14], to: [16, 16, 16], faces: rimFaces },
          { from: [0, 10, 2], to: [2, 16, 14], faces: rimFaces },
          { from: [14, 10, 2], to: [16, 16, 14], faces: rimFaces },
          { from: [4, 4, 4], to: [12, 10, 12], faces: { down: { tex: hSide }, north: { tex: hSide }, south: { tex: hSide }, east: { tex: hSide }, west: { tex: hSide } } },
          { from: spFrom, to: spTo, faces: spFaces },
        ],
      });
    }

    // 2. Top Slab primitive
    if (t === 'top_slab') {
      const f = {
        up: { tex: 'smooth_stone' }, down: { tex: 'smooth_stone' },
        north: { tex: 'smooth_stone' }, south: { tex: 'smooth_stone' },
        east: { tex: 'smooth_stone' }, west: { tex: 'smooth_stone' },
      };
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0.5, 0, 1, 1, 1]],
        boxes: [{ from: [0, 8, 0], to: [16, 16, 16], faces: f }],
      });
    }

    // 3. Static Trapdoors (oak_trapdoor, spruce_trapdoor, iron_trapdoor, copper_trapdoor, etc.) -> Pass 2 Cutout!
    if (t === 'trapdoor' || t.endsWith('_trapdoor')) {
      const texKey = (getMcId(b) || (t === 'trapdoor' ? 'oak_trapdoor' : t)).replace(/^waxed_/, '');
      const isOpen = !!b.open || props.open === 'true';
      const isTop = props.half === 'top';
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      let box, pickBox;
      if (isOpen) {
        box = {
          from: [0, 0, 13],
          to: [16, 16, 16],
          faces: {
            north: { tex: texKey, uv: [0, 0, 16, 16] },
            south: { tex: texKey, uv: [0, 0, 16, 16] },
            up:    { tex: texKey, uv: [0, 0, 16, 3] },
            down:  { tex: texKey, uv: [0, 13, 16, 16] },
            east:  { tex: texKey, uv: [13, 0, 16, 16] },
            west:  { tex: texKey, uv: [0, 0, 3, 16] },
          },
        };
        pickBox = rotateLocalBoxY([0, 0, 13], [16, 16, 16], rotY);
      } else {
        const y0 = isTop ? 13 : 0;
        const y1 = isTop ? 16 : 3;
        box = {
          from: [0, y0, 0],
          to: [16, y1, 16],
          faces: {
            up:    { tex: texKey, uv: [0, 0, 16, 16] },
            down:  { tex: texKey, uv: [0, 0, 16, 16] },
            north: { tex: texKey, uv: [0, 0, 16, 3] },
            south: { tex: texKey, uv: [0, 13, 16, 16] },
            east:  { tex: texKey, uv: [13, 0, 16, 16], rot: 90 },
            west:  { tex: texKey, uv: [0, 0, 3, 16], rot: 270 },
          },
        };
        pickBox = [0, y0 / 16, 0, 1, y1 / 16, 1];
      }
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [pickBox],
        boxes: [box],
      });
    }

    // 3b. W17-GL2: Static Doors (*_door) -> Pass 2 Cutout Chunk Atlas!
    if (t === 'iron_door' || t === 'oak_door' || t.endsWith('_door')) {
      const baseId = (getMcId(b) || t).replace(/^waxed_/, '');
      const isUpper = props.half === 'upper';
      const texKey = `${baseId}_${isUpper ? 'top' : 'bottom'}`;
      const isOpen = !!b.open || props.open === 'true';
      const isRight = props.hinge === 'right';
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const faceUv = isRight ? [16, 0, 0, 16] : [0, 0, 16, 16];
      const elemRot = isOpen
        ? { angle: isRight ? -90 : 90, axis: 'y', origin: [isRight ? 14.5 : 1.5, 8, 14.5] }
        : null;
      const pickFrom = isOpen ? (isRight ? [13, 0, 0] : [0, 0, 0]) : [0, 0, 13];
      const pickTo = isOpen ? (isRight ? [16, 16, 16] : [3, 16, 16]) : [16, 16, 16];
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY(pickFrom, pickTo, rotY)],
        boxes: [{
          from: [0, 0, 13],
          to: [16, 16, 16],
          ...(elemRot ? { elemRot } : {}),
          faces: {
            north: { tex: texKey, uv: faceUv },
            south: { tex: texKey, uv: faceUv },
            east:  { tex: texKey, uv: [0, 0, 3, 16] },
            west:  { tex: texKey, uv: [0, 0, 3, 16] },
            up:    { tex: texKey, uv: [0, 0, 16, 3] },
            down:  { tex: texKey, uv: [0, 13, 16, 16] },
          },
        }],
      };
    }

    // 3c. W17-GL2: Static Fence Gates (*_fence_gate) -> Pass 1 Opaque Chunk Atlas!
    if (t === 'oak_fence_gate' || t.endsWith('_fence_gate')) {
      const fTex = this._catalogSixFaces(t, 'oak_planks')[0];
      const fgFaces = {
        up: { tex: fTex }, down: { tex: fTex },
        north: { tex: fTex }, south: { tex: fTex },
        east: { tex: fTex }, west: { tex: fTex },
      };
      const yOff = props.in_wall === 'true' ? -3 : 0;
      const isOpen = !!b.open || props.open === 'true';
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const boxes = [
        { from: [0, 5 + yOff, 7],  to: [2, 16 + yOff, 9],  faces: fgFaces },
        { from: [14, 5 + yOff, 7], to: [16, 16 + yOff, 9], faces: fgFaces },
      ];
      if (isOpen) {
        boxes.push(
          { from: [2, 5 + yOff, 7],  to: [4, 15 + yOff, 15],  faces: fgFaces },
          { from: [12, 5 + yOff, 7], to: [14, 15 + yOff, 15], faces: fgFaces },
        );
      } else {
        boxes.push(
          { from: [6, 6 + yOff, 7],  to: [10, 15 + yOff, 9], faces: fgFaces },
          { from: [2, 6 + yOff, 7],  to: [6, 9 + yOff, 9],   faces: fgFaces },
          { from: [2, 12 + yOff, 7], to: [6, 15 + yOff, 9],  faces: fgFaces },
          { from: [10, 6 + yOff, 7], to: [14, 9 + yOff, 9],  faces: fgFaces },
          { from: [10, 12 + yOff, 7], to: [14, 15 + yOff, 9], faces: fgFaces },
        );
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([0, Math.max(0, 5 + yOff), 7], [16, 16 + yOff, isOpen ? 15 : 9], rotY)],
        boxes,
      };
    }

    // 3d. W17-GL3: Tripwire -> Pass 2 Cutout Chunk Atlas (0 extra DC)!
    if (t === 'tripwire') {
      const yPx = (props.attached === 'true' || b.attached === true) ? 1.5 : 1.0;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 2 / 16, 1]],
        boxes: [{
          from: [0, yPx, 0],
          to: [16, yPx, 16],
          faces: { up: { tex: 'tripwire', uv: [0, 0, 16, 16] } },
        }],
      };
    }

    // 4. Static opaque redstone/utility full cubes: target, tnt, underwater_tnt, redstone_block, dropper, dispenser, & static containers!
    if (t === 'target' || t === 'tnt' || t === 'underwater_tnt' || t === 'redstone_block') {
      const faceKeys = t === 'target'
        ? ['target_side', 'target_side', 'target_top', 'target_top', 'target_side', 'target_side']
        : (t === 'tnt'
          ? ['tnt_side', 'tnt_side', 'tnt_top', 'tnt_bottom', 'tnt_side', 'tnt_side']
          : (t === 'underwater_tnt'
            ? ['tnt_underwater_side', 'tnt_underwater_side', 'tnt_underwater_top', 'tnt_underwater_bottom', 'tnt_underwater_side', 'tnt_underwater_side']
            : ['redstone_block', 'redstone_block', 'redstone_block', 'redstone_block', 'redstone_block', 'redstone_block']));
      return {
        kind: 'cube',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        faceKeys,
        rotX: 0,
        rotY: 0,
        rotZ: 0,
        emHex: 0,
        emInt: 0,
        selfCullId: null,
        skipOpaque: true,
        useAO: true,
        castShadow: true,
        isFullCube: true,
      };
    }

    if (t === 'dropper' || t === 'dispenser' || (t === 'container' && (b.kind === 'dropper' || b.kind === 'dispenser'))) {
      const dKind = t === 'container' ? b.kind : t;
      const f = b.facing || props.facing || 'east';
      const isVert = f === 'up' || f === 'down';
      const rotY = isVert ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      const frontKey = isVert ? `${dKind}_vertical` : dKind;
      const sideKey = isVert ? 'furnace_top' : 'furnace_side';
      return {
        kind: 'cube',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        faceKeys: [frontKey, sideKey, 'furnace_top', 'furnace_top', sideKey, sideKey],
        rotX: 0,
        rotY,
        rotZ,
        emHex: 0,
        emInt: 0,
        selfCullId: null,
        skipOpaque: true,
        useAO: true,
        castShadow: true,
        isFullCube: true,
      };
    }

    // 4b. Closed / non-animating opaque containers: barrel, furnace, blast_furnace, smoker, crafter, shulker_box, chests,
    // plus static non-cube utility blocks: composter, cauldron, lectern, brewing_stand, daylight_detector!
    if (t === 'daylight_detector') {
      const inv = !!b.inverted || props.inverted === 'true';
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 6 / 16, 1]],
        boxes: [{
          from: [0, 0, 0], to: [16, 6, 16],
          faces: {
            up:    { tex: inv ? 'daylight_detector_inverted_top' : 'daylight_detector_top', uv: [0, 0, 16, 16] },
            down:  { tex: 'daylight_detector_side', uv: [0, 0, 16, 16] },
            north: { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
            south: { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
            east:  { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
            west:  { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
          },
        }],
      };
    }

    const ckStatic = t === 'container' ? (b.kind || '') : t;
    if (ckStatic === 'composter') {
      const wallFaces = {
        up: { tex: 'composter_top' }, down: { tex: 'composter_bottom' },
        north: { tex: 'composter_side' }, south: { tex: 'composter_side' },
        east: { tex: 'composter_side' }, west: { tex: 'composter_side' },
      };
      const boxes = [
        { from: [0, 0, 0],  to: [16, 16, 2],  faces: wallFaces },
        { from: [0, 0, 14], to: [16, 16, 16], faces: wallFaces },
        { from: [0, 0, 2],  to: [2, 16, 14],  faces: wallFaces },
        { from: [14, 0, 2], to: [16, 16, 14], faces: wallFaces },
        { from: [2, 0, 2],  to: [14, 2, 14],  faces: { up: { tex: 'composter_bottom' }, down: { tex: 'composter_bottom' } } },
      ];
      const lvl = Math.min(8, Math.max(0, Number(b.signal ?? props.level ?? 0)));
      if (lvl > 0) {
        const fillY = Math.min(15, 1 + lvl * 2);
        const fillTex = lvl >= 8 ? 'composter_ready' : 'composter_compost';
        boxes.push({ from: [2, 2, 2], to: [14, fillY, 14], faces: { up: { tex: fillTex, uv: [2, 2, 14, 14] } } });
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
        boxes,
      };
    }

    if (ckStatic === 'cauldron' || ckStatic === 'water_cauldron' || ckStatic === 'lava_cauldron' || ckStatic === 'powder_snow_cauldron' || ckStatic === 'potion_cauldron') {
      const mcCauldron = getMcId(b) || ckStatic;
      const wallFaces = {
        up: { tex: 'cauldron_top' }, down: { tex: 'cauldron_bottom' },
        north: { tex: 'cauldron_side' }, south: { tex: 'cauldron_side' },
        east: { tex: 'cauldron_side' }, west: { tex: 'cauldron_side' },
      };
      const footFaces = {
        north: { tex: 'cauldron_side' }, south: { tex: 'cauldron_side' },
        east: { tex: 'cauldron_side' }, west: { tex: 'cauldron_side' },
        down: { tex: 'cauldron_bottom' },
      };
      const boxes = [
        { from: [0, 3, 0],   to: [16, 16, 2],  faces: wallFaces },
        { from: [0, 3, 14],  to: [16, 16, 16], faces: wallFaces },
        { from: [0, 3, 2],   to: [2, 16, 14],  faces: wallFaces },
        { from: [14, 3, 2],  to: [16, 16, 14], faces: wallFaces },
        { from: [2, 3, 2],   to: [14, 4, 14],  faces: { up: { tex: 'cauldron_inner' }, down: { tex: 'cauldron_bottom' } } },
        { from: [0, 0, 0],   to: [4, 3, 4],    faces: footFaces },
        { from: [12, 0, 0],  to: [16, 3, 4],   faces: footFaces },
        { from: [0, 0, 12],  to: [4, 3, 16],   faces: footFaces },
        { from: [12, 0, 12], to: [16, 3, 16],  faces: footFaces },
      ];
      const potionRaw = b.potion ?? props.potion ?? b.potion_effect ?? props.potion_effect ?? b.block_entity?.potion ?? b.block_entity?.Potion ?? '';
      const isPotionCauldron = mcCauldron === 'potion_cauldron' || !!potionRaw;
      const lvl = Number(b.signal ?? props.level ?? (mcCauldron === 'lava_cauldron' ? 3 : (isPotionCauldron ? 3 : 0)));
      if (mcCauldron === 'lava_cauldron' || lvl > 0) {
        const fy = mcCauldron === 'lava_cauldron' ? 15 : (6 + Math.min(3, Math.max(1, lvl)) * 3);
        const ftex = mcCauldron === 'lava_cauldron' ? 'lava' : (mcCauldron === 'powder_snow_cauldron' ? 'powder_snow' : 'water');
        const potHex = isPotionCauldron ? resolvePotionColorHex(potionRaw || b.color || 'healing', 0xc026d3) : null;
        boxes.push({
          from: [2, 4, 2], to: [14, fy, 14],
          pass: (ftex === 'water' || isXrayTrans) ? 3 : 1,
          castShadow: false,
          ...(potHex !== null ? { tint: potHex } : {}),
          emHex: mcCauldron === 'lava_cauldron' ? 0xff6a00 : (potHex !== null ? potHex : 0),
          emInt: mcCauldron === 'lava_cauldron' ? 0.35 : (potHex !== null ? 0.14 : 0),
          faces: { up: { tex: ftex, uv: [2, 2, 14, 14] } },
        });
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
        boxes,
      };
    }

    if (ckStatic === 'lectern') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'south'] ?? Math.PI;
      const hasBook = props.has_book === 'true' || props.has_book === true || !!b.has_book || (b.signal | 0) > 0;
      const boxes = [
        {
          from: [0, 0, 0], to: [16, 2, 16],
          faces: {
            north: { tex: 'lectern_base', uv: [0, 14, 16, 16] },
            east:  { tex: 'lectern_base', uv: [0, 6, 16, 8] },
            south: { tex: 'lectern_base', uv: [0, 6, 16, 8] },
            west:  { tex: 'lectern_base', uv: [0, 6, 16, 8] },
            up:    { tex: 'lectern_base', uv: [0, 0, 16, 16], rot: 180 },
            down:  { tex: 'oak_planks',   uv: [0, 0, 16, 16] },
          },
        },
        {
          from: [4, 2, 4], to: [12, 15, 12],
          faces: {
            north: { tex: 'lectern_front', uv: [0, 0, 8, 12] },
            south: { tex: 'lectern_front', uv: [8, 4, 16, 16] },
            east:  { tex: 'lectern_sides', uv: [2, 8, 14, 16], rot: 90 },
            west:  { tex: 'lectern_sides', uv: [2, 8, 14, 16], rot: 90 },
          },
        },
        {
          from: [0.02, 10, 1], to: [15.98, 14, 14],
          elemRot: { angle: -22.5, axis: 'x', origin: [8, 12, 8] },
          faces: {
            north: { tex: 'lectern_sides', uv: [0, 0, 16, 4] },
            east:  { tex: 'lectern_sides', uv: [0, 4, 13, 8] },
            south: { tex: 'lectern_sides', uv: [0, 4, 16, 8] },
            west:  { tex: 'lectern_sides', uv: [0, 4, 13, 8] },
            up:    { tex: 'lectern_top',   uv: [0, 1, 16, 14], rot: 180 },
            down:  { tex: 'oak_planks',    uv: [0, 0, 16, 13] },
          },
        },
      ];
      if (hasBook) {
        const covF = {
          up: { tex: 'lectern_book_cover' }, down: { tex: 'lectern_book_cover' },
          north: { tex: 'lectern_book_cover' }, south: { tex: 'lectern_book_cover' },
          east: { tex: 'lectern_book_cover' }, west: { tex: 'lectern_book_cover' },
        };
        const pgF = {
          up: { tex: 'lectern_book_page' }, down: { tex: 'lectern_book_page' },
          north: { tex: 'lectern_book_page' }, south: { tex: 'lectern_book_page' },
          east: { tex: 'lectern_book_page' }, west: { tex: 'lectern_book_page' },
        };
        const bkRot = { angle: -22.5, axis: 'x', origin: [8, 12, 8] };
        boxes.push(
          { from: [2.2, 14.0, 2.5], to: [13.8, 14.6, 12.5], elemRot: bkRot, faces: covF },
          { from: [2.8, 14.6, 3.0], to: [7.8,  15.7, 12.0], elemRot: bkRot, faces: pgF },
          { from: [8.2, 14.6, 3.0], to: [13.2, 15.7, 12.0], elemRot: bkRot, faces: pgF },
          { from: [7.7, 14.5, 2.9], to: [8.3,  15.3, 12.1], elemRot: bkRot, faces: covF },
        );
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 14 / 16, 1]],
        boxes,
      };
    }

    if (ckStatic === 'brewing_stand') {
      const invCheck = b.pos ? this._invByPos.get(posKey(b.pos[0], b.pos[1], b.pos[2])) : null;
      if ((b.brew_time | 0) > 0 || (b.fuel | 0) > 0 || (invCheck && ((invCheck.brew_time | 0) > 0 || (invCheck.fuel | 0) > 0))) {
        return null; // Active brewing stand renders glowing blaze rod + rising bubbles dynamically!
      }
      const tripodPads = [
        { from: [9, 0, 5], to: [15, 2, 11], ud: [9, 5, 15, 11], ns: [9, 14, 15, 16], ew: [5, 14, 11, 16] },
        { from: [1, 0, 1], to: [7, 2, 7],   ud: [1, 1, 7, 7],   ns: [1, 14, 7, 16],  ew: [1, 14, 7, 16] },
        { from: [1, 0, 9], to: [7, 2, 15],  ud: [1, 9, 7, 15],  ns: [1, 14, 7, 16],  ew: [9, 14, 15, 16] },
      ];
      const boxes = tripodPads.map((pad) => ({
        from: pad.from, to: pad.to,
        pass: isXrayTrans ? 3 : 1,
        faces: {
          up:    { tex: 'brewing_stand_base', uv: pad.ud },
          down:  { tex: 'brewing_stand_base', uv: pad.ud },
          north: { tex: 'brewing_stand_base', uv: pad.ns },
          south: { tex: 'brewing_stand_base', uv: pad.ns },
          east:  { tex: 'brewing_stand_base', uv: pad.ew },
          west:  { tex: 'brewing_stand_base', uv: pad.ew },
        },
      }));
      const cutPass = isXrayTrans ? 3 : 2;
      boxes.push({
        from: [7, 0, 7], to: [9, 14, 9],
        pass: cutPass,
        faces: {
          up:    { tex: 'brewing_stand', uv: [7, 7, 9, 9] },
          down:  { tex: 'brewing_stand', uv: [7, 7, 9, 9] },
          north: { tex: 'brewing_stand', uv: [7, 2, 9, 16] },
          south: { tex: 'brewing_stand', uv: [7, 2, 9, 16] },
          east:  { tex: 'brewing_stand', uv: [7, 2, 9, 16] },
          west:  { tex: 'brewing_stand', uv: [7, 2, 9, 16] },
        },
      });
      const armAngles = [0, 135, 225];
      for (let i = 0; i < 3; i++) {
        boxes.push({
          from: [8, 0, 8], to: [16, 16, 8],
          pass: cutPass,
          doubleSide: true,
          castShadow: false,
          elemRot: { angle: armAngles[i], axis: 'y', origin: [8, 8, 8] },
          faces: { south: { tex: 'brewing_stand', uv: [8, 0, 16, 16] } },
        });
      }
      // Merge occupied potion bottles straight into chunk atlas (zero extra draw calls!)
      const inv = b.pos ? this._invByPos.get(posKey(b.pos[0], b.pos[1], b.pos[2])) : null;
      const slotItems = [null, null, null];
      if (inv && Array.isArray(inv.slots)) {
        for (let i = 0; i < inv.slots.length; i++) {
          const st = inv.slots[i];
          const si = st?.slot !== undefined ? Number(st.slot) : i;
          if (si >= 0 && si < 3 && (st?.count || 0) > 0) slotItems[si] = String(st.item || 'potion').toLowerCase();
        }
      }
      const bottleSlots = [
        { key: 'has_bottle_0', cx: 12, cz: 8,  fallbackTex: 'blue_concrete' },
        { key: 'has_bottle_1', cx: 4,  cz: 4,  fallbackTex: 'magenta_concrete' },
        { key: 'has_bottle_2', cx: 4,  cz: 12, fallbackTex: 'cyan_concrete' },
      ];
      const allFace = (tex) => ({
        up: { tex }, down: { tex }, north: { tex }, south: { tex }, east: { tex }, west: { tex },
      });
      const glassF = allFace('light_blue_stained_glass');
      const corkF = allFace('oak_planks');
      for (let i = 0; i < 3; i++) {
        const hasBottle = props[bottleSlots[i].key] === 'true' || !!slotItems[i];
        if (!hasBottle) continue;
        const { cx, cz, fallbackTex } = bottleSlots[i];
        const itemStr = slotItems[i] || '';
        if (!itemStr.includes('glass_bottle')) {
          const liqTex = itemStr.includes('healing') || itemStr.includes('strength') ? 'red_concrete'
            : itemStr.includes('fire') ? 'orange_concrete'
            : itemStr.includes('night') ? 'blue_concrete'
            : itemStr.includes('swift') ? 'light_blue_concrete'
            : itemStr.includes('poison') || itemStr.includes('leap') ? 'lime_concrete'
            : fallbackTex;
          boxes.push({
            from: [cx - 1.2, 2.7, cz - 1.2], to: [cx + 1.2, 5.6, cz + 1.2],
            pass: isXrayTrans ? 3 : 1,
            castShadow: false,
            emHex: 0x3b82f6, emInt: 0.22,
            faces: allFace(liqTex),
          });
        }
        boxes.push(
          { from: [cx - 1.75, 2.4, cz - 1.75], to: [cx + 1.75, 6.5, cz + 1.75], pass: 3, castShadow: false, faces: glassF },
          { from: [cx - 0.8,  6.5, cz - 0.8],  to: [cx + 0.8,  8.3, cz + 0.8],  pass: 3, castShadow: false, faces: glassF },
          { from: [cx - 0.65, 8.3, cz - 0.65], to: [cx + 0.65, 9.1, cz + 0.65], pass: isXrayTrans ? 3 : 1, castShadow: false, faces: corkF },
        );
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[1 / 16, 0, 1 / 16, 15 / 16, 14 / 16, 15 / 16]],
        boxes,
      };
    }

    if (
      ckStatic === 'barrel' ||
      ckStatic === 'crafter' ||
      ckStatic === 'furnace' || ckStatic === 'blast_furnace' || ckStatic === 'smoker' ||
      ckStatic === 'shulker_box' || ckStatic.endsWith('_shulker_box') ||
      ckStatic === 'chest' || ckStatic === 'trapped_chest' || ckStatic === 'ender_chest' || ckStatic === 'copper_chest'
    ) {
      const facing = b.facing || props.facing;
      if (ckStatic === 'chest' || ckStatic === 'trapped_chest' || ckStatic === 'ender_chest' || ckStatic === 'copper_chest') {
        if (b.open === true || props.open === 'true') return null; // Open chest renders hinged tilted lid dynamically!
        const cf = facing || 'south';
        const effectiveCk = (ckStatic === 'chest' && getMcId(b) === 'trapped_chest') ? 'trapped_chest' : ckStatic;
        const rotY = FACING_NORTH_YAW[cf] ?? Math.PI;
        return withWl({
          kind: 'chest',
          pass: isXrayTrans ? 3 : 1,
          opKey,
          emHex: 0, emInt: 0,
          doubleSide: false,
          castShadow: true,
          isFullCube: false,
          effectiveCk,
          cf,
          rotY,
          explicitChestType: props.type || 'single',
          pickBoxes: [[1 / 16, 0, 1 / 16, 15 / 16, 14 / 16, 15 / 16]],
        });
      }
      if (ckStatic === 'barrel') {
        const bf = facing || 'up';
        let rotX = 0, rotY = 0, rotZ = 0;
        if (bf === 'down') rotZ = Math.PI;
        else if (bf === 'east') rotZ = -Math.PI / 2;
        else if (bf === 'west') rotZ = Math.PI / 2;
        else if (bf === 'south') rotX = Math.PI / 2;
        else if (bf === 'north') rotX = -Math.PI / 2;
        const topKey = props.open === 'true' ? 'barrel_top_open' : 'barrel_top';
        return {
          kind: 'cube',
          pass: isXrayTrans ? 3 : 1,
          opKey,
          faceKeys: ['barrel', 'barrel', topKey, 'barrel_bottom', 'barrel', 'barrel'],
          rotX, rotY, rotZ,
          emHex: 0, emInt: 0,
          selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
        };
      }
      if (ckStatic === 'crafter') {
        // W18-V2: Full 12-way Minecraft 1.21.4 orientation + verified crafting/triggered faces!
        const rawOrient = String(props.orientation || b.orientation || '').toLowerCase();
        const [rotX, rotY, rotZ] = CRAFTER_ORIENTATION_ROT[rawOrient] || [0, FACING_NORTH_YAW[facing || 'south'] ?? Math.PI, 0];
        const isCrafting = !!b.crafting || props.crafting === 'true';
        const isTriggered = !!b.triggered || props.triggered === 'true';
        const eastKey = isCrafting ? 'crafter_east_crafting' : (isTriggered ? 'crafter_east_triggered' : 'crafter_east');
        const westKey = isCrafting ? 'crafter_west_crafting' : (isTriggered ? 'crafter_west_triggered' : 'crafter_west');
        const topKey = isCrafting ? 'crafter_top_crafting' : (isTriggered ? 'crafter_top_triggered' : 'crafter_top');
        const southKey = isTriggered ? 'crafter_south_triggered' : 'crafter_south';
        const northKey = isCrafting ? 'crafter_north_crafting' : 'crafter_north';
        return {
          kind: 'cube',
          pass: isXrayTrans ? 3 : 1,
          opKey,
          faceKeys: [eastKey, westKey, topKey, 'crafter_bottom', southKey, northKey],
          rotX, rotY, rotZ,
          emHex: 0, emInt: 0,
          selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
        };
      }
      if (ckStatic === 'shulker_box' || ckStatic.endsWith('_shulker_box')) {
        if (b.open === true || props.open === 'true') return null; // Open shulker box renders lifted rotating lid dynamically!
        const mcSh = getMcId(b);
        const shId = (mcSh && mcSh.endsWith('_shulker_box')) ? mcSh : ckStatic;
        const pfx = shId === 'shulker_box' ? 'shulker' : `shulker_${shId.slice(0, -'_shulker_box'.length)}`;
        const sf = facing || 'up';
        let rotX = 0, rotY = 0, rotZ = 0;
        if (sf === 'down') rotZ = Math.PI;
        else if (sf === 'east') rotZ = -Math.PI / 2;
        else if (sf === 'west') rotZ = Math.PI / 2;
        else if (sf === 'south') rotX = Math.PI / 2;
        else if (sf === 'north') rotX = -Math.PI / 2;
        return {
          kind: 'cube',
          pass: isXrayTrans ? 3 : 1,
          opKey,
          faceKeys: [`${pfx}_side`, `${pfx}_side`, `${pfx}_top`, `${pfx}_bottom`, `${pfx}_side`, `${pfx}_side`],
          rotX, rotY, rotZ,
          emHex: 0, emInt: 0,
          selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
        };
      }
      // Furnace / Blast Furnace / Smoker (front on -Z = matIdx 5, lit emissive ONLY on front face!)
      const rotY = FACING_NORTH_YAW[facing || 'south'] ?? Math.PI;
      const isLit = !!b.lit || props.lit === 'true';
      const furnMc = getMcId(b);
      const furnId = (furnMc === 'blast_furnace' || furnMc === 'smoker') ? furnMc : ckStatic;
      const prefix = (furnId === 'blast_furnace' || furnId === 'smoker') ? furnId : 'furnace';
      const frontKey = isLit ? `${prefix}_front_on` : `${prefix}_front`;
      const sideKey = `${prefix}_side`;
      const topKey = `${prefix}_top`;
      const botKey = prefix === 'smoker' ? 'smoker_bottom' : topKey;
      return {
        kind: 'cube',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        faceKeys: [sideKey, sideKey, topKey, botKey, sideKey, frontKey],
        faceEmissive: isLit ? [null, null, null, null, null, { emHex: 0xff7722, emInt: 0.35 }] : null,
        rotX: 0, rotY, rotZ: 0,
        emHex: 0, emInt: 0,
        selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
      };
    }

    if (
      STATIC_BATCH_EXCLUDE.has(t) ||
      REDSTONE_TYPES.has(t) ||
      CONTAINER_TYPES.has(t) ||
      isCopperBulbType(t) ||
      t.endsWith('_shulker_box') || t.endsWith('_rail')
    ) {
      return null;
    }

    let blockId = t;
    if (t === 'solid') {
      blockId = SOLID_WOOL_COLORS[(b.color | 0) % SOLID_WOOL_COLORS.length];
    } else if (t === 'slime') {
      blockId = 'slime_block';
    } else if (t === 'honey') {
      blockId = 'honey_block';
    } else if (t === 'glazed_terracotta') {
      blockId = 'cyan_glazed_terracotta';
    }

    // W18-GL3 + W18-V8: BOTH idle and playing Jukebox stay in Pass 1 Chunk Atlas (19-disc colored top slot box + pooled floating note!)
    if (blockId === 'jukebox') {
      const playing = !!b.has_record || props.has_record === 'true' || !!props.record || !!b.record || (b.signal | 0) > 0;
      if (!playing) {
        return {
          kind: 'cube',
          pass: isXrayTrans ? 3 : 1,
          opKey,
          faceKeys: ['jukebox_side', 'jukebox_side', 'jukebox_top', 'jukebox_side', 'jukebox_side', 'jukebox_side'],
          rotX: 0, rotY: 0, rotZ: 0,
          emHex: 0, emInt: 0,
          selfCullId: null, skipOpaque: true, useAO: true, castShadow: true, isFullCube: true,
        };
      }
      const discHex = resolveJukeboxDiscHex(b, props);
      const discF = {
        up: { tex: 'white_concrete' }, north: { tex: 'white_concrete' }, south: { tex: 'white_concrete' },
        east: { tex: 'white_concrete' }, west: { tex: 'white_concrete' },
      };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: true,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
        floatingNote: { colorHex: discHex, baseY: 0.82, scale: 0.38, isJukebox: true },
        boxes: [
          {
            from: [0, 0, 0], to: [16, 16, 16],
            faces: {
              east: { tex: 'jukebox_side', uv: [0, 0, 16, 16] },
              west: { tex: 'jukebox_side', uv: [0, 0, 16, 16] },
              up: { tex: 'jukebox_top', uv: [0, 0, 16, 16] },
              down: { tex: 'jukebox_side', uv: [0, 0, 16, 16] },
              south: { tex: 'jukebox_side', uv: [0, 0, 16, 16] },
              north: { tex: 'jukebox_side', uv: [0, 0, 16, 16] },
            },
          },
          {
            from: [5, 16, 7.2], to: [11, 16.55, 8.8],
            tint: discHex,
            emHex: discHex,
            emInt: 0.65,
            castShadow: false,
            faces: discF,
          },
        ],
      };
    }

    // Exclude special multi-mesh / animated / live-emissive models that have dedicated custom geometry
    if (
      ((blockId === 'lightning_rod' || blockId.endsWith('_lightning_rod')) && (!!b.powered || props.powered === 'true')) ||
      blockId === 'wet_sponge' ||
      blockId === 'enchanting_table' ||
      (blockId === 'sculk_shrieker' && (!!b.shrieking || props.shrieking === 'true')) ||
      (blockId === 'trial_spawner' && !['inactive', 'cooldown'].includes(String(props.trial_spawner_state || b.trial_spawner_state || 'active'))) ||
      (blockId === 'vault' && String(props.vault_state || b.vault_state || 'active') !== 'inactive') ||
      ((blockId === 'redstone_ore' || blockId === 'deepslate_redstone_ore') && (b.lit === true || props.lit === 'true'))
    ) {
      return null;
    }

    const cat = getCatalogEntry(blockId);
    const shape = cat?.shape || 'cube';
    const faces = this._catalogSixFaces(blockId, blockId);

    // 4a0. W16-GL4: Idle Sculk Shrieker (`!shrieking`) -> Chunk Pass 2 Cutout!
    if (blockId === 'sculk_shrieker' || shape === 'sculk_shrieker') {
      if (!!b.shrieking || props.shrieking === 'true') return null;
      const canSummon = !!b.can_summon || props.can_summon === 'true';
      const innerTex = canSummon ? 'sculk_shrieker_can_summon_inner_top' : 'sculk_shrieker_inner_top';
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 8 / 16, 1], [1 / 16, 8 / 16, 1 / 16, 15 / 16, 1, 15 / 16]],
        boxes: [
          {
            from: [0, 0, 0], to: [16, 8, 16],
            faces: {
              up:    { tex: 'sculk_shrieker_top', uv: [0, 0, 16, 16] },
              down:  { tex: 'sculk_shrieker_bottom', uv: [0, 0, 16, 16] },
              north: { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16] },
              south: { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16] },
              east:  { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16] },
              west:  { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16] },
            },
          },
          {
            from: [1, 8, 1], to: [15, 16, 15],
            faces: {
              up:    { tex: innerTex, uv: [1, 1, 15, 15] },
              north: { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8] },
              south: { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8] },
              east:  { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8] },
              west:  { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8] },
            },
          },
        ],
      });
    }

    // 4a1. Track 2.7: Amethyst Buds & Cluster 4-stage pixel-exact scaling + 6-way facing -> Chunk Pass 2!
    if (blockId === 'amethyst_cluster' || blockId.endsWith('_amethyst_bud')) {
      const f = b.facing || props.facing || 'up';
      let rotX = 0, rotZ = 0;
      if (f === 'down') rotZ = Math.PI;
      else if (f === 'east') rotZ = -Math.PI / 2;
      else if (f === 'west') rotZ = Math.PI / 2;
      else if (f === 'south') rotX = Math.PI / 2;
      else if (f === 'north') rotX = -Math.PI / 2;
      const stageSpec = blockId === 'small_amethyst_bud'
        ? { w: 8, h: 3, visW: 10, visH: 6 }
        : blockId === 'medium_amethyst_bud'
          ? { w: 10, h: 4, visW: 10, visH: 8 }
          : blockId === 'large_amethyst_bud'
            ? { w: 10, h: 5, visW: 12, visH: 12 }
            : { w: 10, h: 7, visW: 14, visH: 16 };
      const x0 = 8 - stageSpec.visW / 2;
      const x1 = 8 + stageSpec.visW / 2;
      const y1 = stageSpec.visH;
      const uvRect = [x0, 16 - y1, x1, 16];
      const pw = stageSpec.w / 16, ph = stageSpec.h / 16;
      const pLo = 0.5 - pw / 2, pHi = 0.5 + pw / 2;
      let pickBox = [pLo, 0, pLo, pHi, ph, pHi];
      if (f === 'down') pickBox = [pLo, 1 - ph, pLo, pHi, 1, pHi];
      else if (f === 'east') pickBox = [0, pLo, pLo, ph, pHi, pHi];
      else if (f === 'west') pickBox = [1 - ph, pLo, pLo, 1, pHi, pHi];
      else if (f === 'south') pickBox = [pLo, pLo, 0, pHi, pHi, ph];
      else if (f === 'north') pickBox = [pLo, pLo, 1 - ph, pHi, pHi, 1];
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0x9b5de5,
        emInt: 0.22,
        doubleSide: true,
        castShadow: false,
        rotX, rotY: 0, rotZ,
        isFullCube: false,
        pickBoxes: [pickBox],
        boxes: [
          { from: [x0, 0, 8], to: [x1, y1, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: blockId, uv: uvRect } } },
          { from: [x0, 0, 8], to: [x1, y1, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: blockId, uv: uvRect } } },
        ],
      });
    }

    // 4a2. Track 2.8: Azalea & Flowering Azalea 2-element Mojang model -> Chunk Pass 2 (canopy) + Pass 1 (stem)!
    if (blockId === 'azalea' || blockId === 'flowering_azalea') {
      const topTex = blockId === 'flowering_azalea' ? 'flowering_azalea_top' : 'azalea_top';
      const sideTex = blockId === 'flowering_azalea' ? 'flowering_azalea_side' : 'azalea_side';
      const cutPass = isXrayTrans ? 3 : 2;
      return {
        kind: 'boxes',
        pass: cutPass,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 4 / 16, 0, 1, 1, 1], [6 / 16, 0, 6 / 16, 10 / 16, 4 / 16, 10 / 16]],
        boxes: [
          {
            from: [0, 4, 0], to: [16, 16, 16], pass: cutPass,
            faces: {
              up:    { tex: topTex, uv: [0, 0, 16, 16] },
              down:  { tex: topTex, uv: [0, 0, 16, 16] },
              north: { tex: sideTex, uv: [0, 0, 16, 12] },
              south: { tex: sideTex, uv: [0, 0, 16, 12] },
              east:  { tex: sideTex, uv: [0, 0, 16, 12] },
              west:  { tex: sideTex, uv: [0, 0, 16, 12] },
            },
          },
          {
            from: [6, 0, 6], to: [10, 4, 10], pass: isXrayTrans ? 3 : 1,
            faces: {
              north: { tex: 'oak_log', uv: [6, 12, 10, 16] },
              south: { tex: 'oak_log', uv: [6, 12, 10, 16] },
              east:  { tex: 'oak_log', uv: [6, 12, 10, 16] },
              west:  { tex: 'oak_log', uv: [6, 12, 10, 16] },
              down:  { tex: 'oak_log', uv: [6, 6, 10, 10] },
            },
          },
        ],
      };
    }

    // 4a3. Track 2.6: Growing & Attached Melon/Pumpkin Stems -> Chunk Pass 2 Cutout!
    if (blockId === 'melon_stem' || blockId === 'pumpkin_stem') {
      const age = Math.max(0, Math.min(7, Math.round(Number(props.age ?? b.age ?? 7) || 0)));
      const hPx = (age + 1) * 2;
      const stemTex = `${blockId}_age${age}`;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[4 / 16, 0, 4 / 16, 12 / 16, hPx / 16, 12 / 16]],
        boxes: [
          { from: [0, 0, 8], to: [16, hPx, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: stemTex, uv: [0, 16 - hPx, 16, 16] } } },
          { from: [0, 0, 8], to: [16, hPx, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: stemTex, uv: [0, 16 - hPx, 16, 16] } } },
        ],
      };
    }
    if (blockId === 'attached_melon_stem' || blockId === 'attached_pumpkin_stem') {
      const f = b.facing || props.facing || 'east';
      const rotY = DIR_YAW[f] ?? 0;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        rotY,
        isFullCube: false,
        pickBoxes: [[4 / 16, 0, 4 / 16, 12 / 16, 10 / 16, 12 / 16]],
        boxes: [
          { from: [0, 0, 8], to: [16, 16, 8], faces: { south: { tex: blockId, uv: [0, 0, 16, 16] } } },
        ],
      };
    }

    // 4b2. W15-GL2: Unpowered Lightning Rod (+ copper variants) -> Pass 1 Chunk Atlas!
    if (blockId === 'lightning_rod' || blockId.endsWith('_lightning_rod')) {
      const f = b.facing || props.facing || 'up';
      let rotX = 0, rotZ = 0;
      if (f === 'down') rotZ = Math.PI;
      else if (f === 'east') rotZ = -Math.PI / 2;
      else if (f === 'west') rotZ = Math.PI / 2;
      else if (f === 'south') rotX = Math.PI / 2;
      else if (f === 'north') rotX = -Math.PI / 2;
      const rodTex = blockId;
      const pickBox = (f === 'east' || f === 'west')
        ? [0, 6 / 16, 6 / 16, 1, 10 / 16, 10 / 16]
        : ((f === 'north' || f === 'south') ? [6 / 16, 6 / 16, 0, 10 / 16, 10 / 16, 1] : [6 / 16, 0, 6 / 16, 10 / 16, 1, 10 / 16]);
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotX, rotY: 0, rotZ,
        isFullCube: false,
        pickBoxes: [pickBox],
        boxes: [
          {
            from: [7, 0, 7], to: [9, 12, 9],
            faces: {
              down: { tex: rodTex, uv: [0, 4, 2, 6] },
              north: { tex: rodTex, uv: [0, 4, 2, 16] }, south: { tex: rodTex, uv: [0, 4, 2, 16] },
              east: { tex: rodTex, uv: [0, 4, 2, 16] }, west: { tex: rodTex, uv: [0, 4, 2, 16] },
            },
          },
          {
            from: [6, 12, 6], to: [10, 16, 10],
            faces: {
              up: { tex: rodTex, uv: [0, 0, 4, 4] }, down: { tex: rodTex, uv: [0, 0, 4, 4] },
              north: { tex: rodTex, uv: [0, 0, 4, 4] }, south: { tex: rodTex, uv: [0, 0, 4, 4] },
              east: { tex: rodTex, uv: [0, 0, 4, 4] }, west: { tex: rodTex, uv: [0, 0, 4, 4] },
            },
          },
        ],
      });
    }

    // 4b3. W15-GL2 + Track 2.5: Heavy Core, Turtle Egg (1..4 cluster + hatch 0/1/2), & Static Mob Skulls/Heads!
    if (blockId === 'heavy_core') {
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[4 / 16, 0, 4 / 16, 12 / 16, 8 / 16, 12 / 16]],
        boxes: [{
          from: [4, 0, 4], to: [12, 8, 12],
          faces: {
            up:    { tex: 'heavy_core_top', uv: [0, 0, 16, 16] },
            down:  { tex: 'heavy_core_bottom', uv: [0, 0, 16, 16] },
            north: { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
            south: { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
            east:  { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
            west:  { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
          },
        }],
      });
    }
    if (blockId === 'turtle_egg') {
      const cnt = Math.max(1, Math.min(4, Number(props.eggs ?? b.eggs ?? 1)));
      const hatch = Math.max(0, Math.min(2, Number(props.hatch ?? b.hatch ?? 0)));
      const eggTex = hatch >= 2 ? 'turtle_egg_very_cracked' : (hatch === 1 ? 'turtle_egg_slightly_cracked' : 'turtle_egg');
      const ef = {
        up: { tex: eggTex, uv: [0, 0, 4, 4] }, down: { tex: eggTex, uv: [0, 0, 4, 4] },
        north: { tex: eggTex, uv: [0, 4, 4, 11] }, south: { tex: eggTex, uv: [0, 4, 4, 11] },
        east: { tex: eggTex, uv: [4, 4, 8, 11] }, west: { tex: eggTex, uv: [4, 4, 8, 11] },
      };
      const eggs = [[6, 6, 4, 7], [2, 3, 4, 6], [9, 9, 4, 7], [9, 3, 3, 5]];
      const boxes = [];
      for (let i = 0; i < cnt; i++) {
        const [ex, ez, ew, eh] = eggs[i];
        boxes.push({ from: [ex, 0, ez], to: [ex + ew, eh, ez + ew], faces: ef });
      }
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[2 / 16, 0, 3 / 16, 13 / 16, 7 / 16, 13 / 16]],
        boxes,
      });
    }
    if (
      shape === 'skull' &&
      blockId !== 'conduit' && blockId !== 'dragon_egg' && blockId !== 'sea_pickle' &&
      blockId !== 'sniffer_egg' && blockId !== 'cocoa' &&
      blockId !== 'dragon_head' && blockId !== 'dragon_wall_head' &&
      blockId !== 'piglin_head' && blockId !== 'piglin_wall_head'
    ) {
      const isWall = blockId.includes('wall_');
      let rotY = 0;
      if (isWall) {
        rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      } else if (props.rotation !== undefined) {
        rotY = Math.PI - ((Number(props.rotation) || 0) * Math.PI) / 8;
      } else if (b.facing || props.facing) {
        rotY = FACING_NORTH_YAW[b.facing || props.facing] ?? 0;
      }
      const from = isWall ? [4, 4, 8] : [4, 0, 4];
      const to = isWall ? [12, 12, 16] : [12, 8, 12];
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY(from, to, rotY)],
        boxes: [{
          from, to,
          faces: {
            east: { tex: faces[0], uv: [0, 0, 16, 16] }, west: { tex: faces[1], uv: [0, 0, 16, 16] },
            up: { tex: faces[2], uv: [0, 0, 16, 16] }, down: { tex: faces[3], uv: [0, 0, 16, 16] },
            south: { tex: faces[4], uv: [0, 0, 16, 16] }, north: { tex: faces[5], uv: [0, 0, 16, 16] },
          },
        }],
      });
    }

    // 4c. Big Dripleaf & Big Dripleaf Stem -> Pass 2 Cutout Chunk Atlas!
    if (blockId === 'big_dripleaf') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const tilt = props.tilt === 'full' ? -67.5 : (props.tilt === 'partial' ? -22.5 : 0);
      const leafRot = tilt ? { angle: tilt, axis: 'x', origin: [8, 15, 13] } : null;
      const stemFace = { tex: 'big_dripleaf_stem', uv: [5, 5, 11, 16] };
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 15 / 16, 1]],
        boxes: [
          {
            from: [0, 11, 0], to: [16, 15, 16],
            ...(leafRot ? { elemRot: leafRot } : {}),
            faces: {
              up: { tex: 'big_dripleaf_top', uv: [0, 0, 16, 16] },
              down: { tex: 'big_dripleaf_top', uv: [0, 0, 16, 16] },
              north: { tex: 'big_dripleaf_side', uv: [0, 0, 16, 4] },
              east: { tex: 'big_dripleaf_side', uv: [0, 0, 16, 4] },
              west: { tex: 'big_dripleaf_side', uv: [0, 0, 16, 4] },
            },
          },
          {
            from: [5, 0, 10], to: [11, 11, 16],
            faces: { north: stemFace, south: stemFace, east: stemFace, west: stemFace },
          },
        ],
      });
    }
    if (blockId === 'big_dripleaf_stem') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const stemFace = { tex: 'big_dripleaf_stem', uv: [5, 0, 11, 16] };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([5, 0, 10], [11, 16, 16], rotY)],
        boxes: [{
          from: [5, 0, 10], to: [11, 16, 16],
          faces: { north: stemFace, south: stemFace, east: stemFace, west: stemFace },
        }],
      };
    }

    // 4c2. W17-GL2: Wall & Floor Coral Fans -> Pass 2 Cutout Chunk Atlas!
    if (blockId.endsWith('_coral_wall_fan')) {
      const fanTex = blockId.replace(/_wall_fan$/, '_fan');
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([0, 4, 4], [16, 12, 16], rotY)],
        boxes: [
          { from: [0, 8, 0], to: [16, 8, 16], elemRot: { angle: -22.5, axis: 'x', origin: [8, 8, 16] }, faces: { up: { tex: fanTex, uv: [0, 0, 16, 16] } } },
          { from: [0, 8, 0], to: [16, 8, 16], elemRot: { angle: 22.5, axis: 'x', origin: [8, 8, 16] }, faces: { up: { tex: fanTex, uv: [0, 0, 16, 16] } } },
        ],
      });
    }
    if (blockId.endsWith('_coral_fan')) {
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 6 / 16, 1]],
        boxes: [
          { from: [0, 3.5, 0], to: [16, 3.5, 16], elemRot: { angle: -22.5, axis: 'x', origin: [8, 3.5, 8] }, faces: { up: { tex: blockId, uv: [0, 0, 16, 16] } } },
          { from: [0, 3.5, 0], to: [16, 3.5, 16], elemRot: { angle: 22.5, axis: 'x', origin: [8, 3.5, 8] }, faces: { up: { tex: blockId, uv: [0, 0, 16, 16] } } },
        ],
      });
    }

    // 4c3. W17-GL2 + Track 2.7: Sniffer Egg (hatch 0/1/2), Sea Pickle (1..4), Cocoa (age 0..2) -> Pass 1 Chunk Atlas!
    if (blockId === 'sniffer_egg') {
      const hatch = Math.max(0, Math.min(2, Number(props.hatch ?? b.hatch ?? 0)));
      const stage = hatch >= 2 ? 'very' : (hatch === 1 ? 'slightly' : 'not');
      const pfx = `sniffer_egg_${stage}_cracked_`;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[1 / 16, 0, 2 / 16, 15 / 16, 1, 14 / 16]],
        boxes: [{
          from: [1, 0, 2], to: [15, 16, 14],
          faces: {
            up:    { tex: `${pfx}top`, uv: [0, 0, 16, 16] },
            down:  { tex: `${pfx}bottom`, uv: [0, 0, 16, 16] },
            north: { tex: `${pfx}north`, uv: [0, 0, 16, 16] },
            south: { tex: `${pfx}south`, uv: [0, 0, 16, 16] },
            east:  { tex: `${pfx}east`, uv: [0, 0, 16, 16] },
            west:  { tex: `${pfx}west`, uv: [0, 0, 16, 16] },
          },
        }],
      };
    }
    if (blockId === 'sea_pickle') {
      const cnt = Math.max(1, Math.min(4, Number(props.pickles ?? b.pickles ?? 1)));
      const wet = b.waterlogged === true || props.waterlogged === 'true';
      const pf = {
        up: { tex: 'sea_pickle', uv: [4, 1, 8, 5] }, down: { tex: 'sea_pickle', uv: [8, 1, 12, 5] },
        north: { tex: 'sea_pickle', uv: [4, 5, 8, 11] }, south: { tex: 'sea_pickle', uv: [4, 5, 8, 11] },
        east: { tex: 'sea_pickle', uv: [4, 5, 8, 11] }, west: { tex: 'sea_pickle', uv: [4, 5, 8, 11] },
      };
      const spots = [[6, 6, 4, 6], [3, 3, 4, 5], [9, 9, 4, 7], [9, 3, 4, 5]];
      const boxes = [];
      for (let i = 0; i < cnt; i++) {
        const [px0, pz0, pw, ph] = spots[i];
        boxes.push({
          from: [px0, 0, pz0], to: [px0 + pw, ph, pz0 + pw],
          ...(wet ? { emHex: 0x86efac, emInt: 0.45 } : {}),
          faces: pf,
        });
      }
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[3 / 16, 0, 3 / 16, 13 / 16, 7 / 16, 13 / 16]],
        boxes,
      });
    }
    if (blockId === 'cocoa') {
      const age = Math.max(0, Math.min(2, Number(props.age ?? b.age ?? 0)));
      const w = 4 + age * 2;
      const h = 5 + age * 2;
      const cTex = `cocoa_stage${age}`;
      const cf = {
        up: { tex: cTex }, down: { tex: cTex },
        north: { tex: cTex }, south: { tex: cTex },
        east: { tex: cTex }, west: { tex: cTex },
      };
      const x0 = 8 - w / 2;
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([x0, 12 - h, 1], [x0 + w, 12, 1 + w], rotY)],
        boxes: [{ from: [x0, 12 - h, 1], to: [x0 + w, 12, 1 + w], faces: cf }],
      };
    }

    // 4c4. W17-GL3: Tripwire Hook (wall wood plate + angled iron lever + hook ring -> Pass 1 Chunk Atlas, 0 extra DC!)
    if (blockId === 'tripwire_hook') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const isAttached = props.attached === 'true' || !!b.attached || !!b.powered || props.powered === 'true';
      const isPowered = !!b.powered || props.powered === 'true';
      const woodF = {
        up: { tex: 'oak_planks' }, down: { tex: 'oak_planks' },
        north: { tex: 'oak_planks' }, south: { tex: 'oak_planks' },
        east: { tex: 'oak_planks' }, west: { tex: 'oak_planks' },
      };
      const ironTex = isPowered ? 'redstone_block' : (isAttached ? 'iron_block' : 'andesite');
      const ironF = {
        up: { tex: ironTex }, down: { tex: ironTex },
        north: { tex: ironTex }, south: { tex: ironTex },
        east: { tex: ironTex }, west: { tex: ironTex },
      };
      const hookRot = { angle: isAttached ? 20 : -20, axis: 'x', origin: [8, 5, 13.8] };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([5, 1, 8], [11, 9, 16], rotY)],
        boxes: [
          { from: [6, 1, 14], to: [10, 9, 16], faces: woodF },
          { from: [7.1, 4.1, 8.2], to: [8.9, 5.9, 14.0], elemRot: hookRot, ...(isPowered ? { emHex: 0xff3b30, emInt: 0.35 } : {}), faces: ironF },
          { from: [6.2, 4.3, 6.2], to: [9.8, 5.6, 8.8], elemRot: hookRot, ...(isPowered ? { emHex: 0xff3b30, emInt: 0.35 } : {}), faces: ironF },
        ],
      };
    }

    // 4c5. Track 2.4 & 2.5 & 2.6: Pink Petals (1..4 quadrants + stems), Spore Blossom, Chorus Flower (sculpted chamfered bud)!
    if (blockId === 'pink_petals') {
      const amt = Math.max(1, Math.min(4, Number(props.flower_amount ?? b.flower_amount ?? 1)));
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const quads = [[0, 0, 8, 8], [8, 0, 16, 8], [8, 8, 16, 16], [0, 8, 8, 16]];
      const boxes = [];
      for (let i = 0; i < amt; i++) {
        const [x0, z0, x1, z1] = quads[i];
        const cx = (x0 + x1) / 2, cz = (z0 + z1) / 2;
        boxes.push({
          from: [x0, 3, z0], to: [x1, 3, z1],
          faces: { up: { tex: 'pink_petals', uv: [x0, z0, x1, z1] } },
        });
        boxes.push(
          { from: [cx - 2, 0, cz], to: [cx + 2, 3, cz], elemRot: { angle: 45, axis: 'y', origin: [cx, 1.5, cz] }, faces: { north: { tex: 'pink_petals_stem', uv: [4, 12, 12, 16] } } },
          { from: [cx - 2, 0, cz], to: [cx + 2, 3, cz], elemRot: { angle: -45, axis: 'y', origin: [cx, 1.5, cz] }, faces: { north: { tex: 'pink_petals_stem', uv: [4, 12, 12, 16] } } },
        );
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        rotY,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 3 / 16, 1]],
        boxes,
      };
    }
    if (blockId === 'spore_blossom') {
      const baseF = {
        up: { tex: 'spore_blossom_base', uv: [2, 2, 14, 14] },
        down: { tex: 'spore_blossom_base', uv: [2, 2, 14, 14] },
        north: { tex: 'spore_blossom_base', uv: [2, 2, 14, 5] },
        south: { tex: 'spore_blossom_base', uv: [2, 2, 14, 5] },
        east: { tex: 'spore_blossom_base', uv: [2, 2, 14, 5] },
        west: { tex: 'spore_blossom_base', uv: [2, 2, 14, 5] },
      };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[2 / 16, 11 / 16, 2 / 16, 14 / 16, 1, 14 / 16]],
        boxes: [
          { from: [4, 13.5, 4], to: [12, 16, 12], faces: baseF },
          { from: [1, 13.5, 1], to: [15, 13.5, 9], elemRot: { angle: 34, axis: 'x', origin: [8, 13.5, 8] }, faces: { up: { tex: 'spore_blossom', uv: [0, 0, 16, 16] } } },
          { from: [1, 13.5, 7], to: [15, 13.5, 15], elemRot: { angle: -34, axis: 'x', origin: [8, 13.5, 8] }, faces: { up: { tex: 'spore_blossom', uv: [0, 0, 16, 16] } } },
          { from: [1, 13.5, 1], to: [9, 13.5, 15], elemRot: { angle: -34, axis: 'z', origin: [8, 13.5, 8] }, faces: { up: { tex: 'spore_blossom', uv: [0, 0, 16, 16] } } },
          { from: [7, 13.5, 1], to: [15, 13.5, 15], elemRot: { angle: 34, axis: 'z', origin: [8, 13.5, 8] }, faces: { up: { tex: 'spore_blossom', uv: [0, 0, 16, 16] } } },
        ],
      };
    }
    if (blockId === 'chorus_flower') {
      const cfAge = Number(props.age ?? b.age ?? 0);
      const cfTex = cfAge >= 5 ? 'chorus_flower_dead' : 'chorus_flower';
      const cf = {
        up: { tex: cfTex }, down: { tex: cfTex },
        north: { tex: cfTex }, south: { tex: cfTex },
        east: { tex: cfTex }, west: { tex: cfTex },
      };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 1, 1]],
        boxes: [
          { from: [2, 0, 2], to: [14, 16, 14], faces: cf },
          { from: [0, 2, 2], to: [16, 14, 14], faces: cf },
          { from: [2, 2, 0], to: [14, 14, 16], faces: cf },
        ],
      };
    }

    // 4d. Track 2.8: Pointed Dripstone (Authentic Mojang 1.21.4 crossed cutout planes honoring vertical_direction & thickness -> Pass 2!)
    if (blockId === 'pointed_dripstone') {
      const dir = (props.vertical_direction || b.vertical_direction) === 'up' ? 'up' : 'down';
      const rawTh = String(props.thickness || b.thickness || 'tip');
      const th = (rawTh === 'base' || rawTh === 'middle' || rawTh === 'frustum' || rawTh === 'tip_merge' || rawTh === 'tip') ? rawTh : 'tip';
      const dTex = `pointed_dripstone_${dir}_${th}`;
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[3 / 16, 0, 3 / 16, 13 / 16, 1, 13 / 16]],
        boxes: [
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: dTex, uv: [0, 0, 16, 16] } } },
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: dTex, uv: [0, 0, 16, 16] } } },
        ],
      });
    }

    // 4e. W18-V1: Decorated Pot (all 23 official 1.21.4 sherds + decorated_pot_base/neck rotated by facing -> Pass 1!)
    if (blockId === 'decorated_pot') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const rawSherds = b.block_entity?.sherds || b.sherds || props.sherds;
      let sNorth = 'decorated_pot_side';
      let sSouth = 'decorated_pot_side';
      let sEast = 'decorated_pot_side';
      let sWest = 'decorated_pot_side';
      if (Array.isArray(rawSherds)) {
        // MC Java 1.21.4 order: [back, left, right, front]
        sSouth = resolvePotterySherdTex(rawSherds[0]);
        sWest  = resolvePotterySherdTex(rawSherds[1]);
        sEast  = resolvePotterySherdTex(rawSherds[2]);
        sNorth = resolvePotterySherdTex(rawSherds[3]);
      } else if (rawSherds && typeof rawSherds === 'object') {
        sNorth = resolvePotterySherdTex(rawSherds.north ?? rawSherds.front);
        sSouth = resolvePotterySherdTex(rawSherds.south ?? rawSherds.back);
        sEast  = resolvePotterySherdTex(rawSherds.east ?? rawSherds.right);
        sWest  = resolvePotterySherdTex(rawSherds.west ?? rawSherds.left);
      }
      const bodyFaces = {
        up:    { tex: 'decorated_pot_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'decorated_pot_bottom', uv: [0, 0, 16, 16] },
        north: { tex: sNorth, uv: [0, 0, 16, 16] },
        south: { tex: sSouth, uv: [0, 0, 16, 16] },
        east:  { tex: sEast, uv: [0, 0, 16, 16] },
        west:  { tex: sWest, uv: [0, 0, 16, 16] },
      };
      const neckFaces = {
        up:    { tex: 'decorated_pot_neck_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'decorated_pot_top', uv: [0, 0, 16, 16] },
        north: { tex: 'decorated_pot_neck_side', uv: [0, 0, 16, 16] },
        south: { tex: 'decorated_pot_neck_side', uv: [0, 0, 16, 16] },
        east:  { tex: 'decorated_pot_neck_side', uv: [0, 0, 16, 16] },
        west:  { tex: 'decorated_pot_neck_side', uv: [0, 0, 16, 16] },
      };
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [[1 / 16, 0, 1 / 16, 15 / 16, 1, 15 / 16]],
        boxes: [
          { from: [1, 0, 1], to: [15, 16, 15], faces: bodyFaces },
          { from: [5, 16, 5], to: [11, 17, 11], faces: neckFaces },
          { from: [4, 17, 4], to: [12, 20, 12], faces: neckFaces },
        ],
      });
    }

    // 4f. Short Cubes (Farmland with moisture, Dirt Path -> Pass 1!)
    if (shape === 'short_cube') {
      const topTex = (blockId === 'farmland' && Number(props.moisture ?? 0) > 0) ? 'farmland_moist' : faces[2];
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 15 / 16, 1]],
        boxes: [{
          from: [0, 0, 0], to: [16, 15, 16],
          faces: {
            up:    { tex: topTex, uv: [0, 0, 16, 16] },
            down:  { tex: faces[3], uv: [0, 0, 16, 16] },
            north: { tex: faces[5], uv: [0, 1, 16, 16] },
            south: { tex: faces[4], uv: [0, 1, 16, 16] },
            east:  { tex: faces[0], uv: [0, 1, 16, 16] },
            west:  { tex: faces[1], uv: [0, 1, 16, 16] },
          },
        }],
      };
    }

    // 4g. Cactus -> Pass 1!
    if (shape === 'cactus') {
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[1 / 16, 0, 1 / 16, 15 / 16, 1, 15 / 16]],
        boxes: [{
          from: [1, 0, 1], to: [15, 16, 15],
          faces: {
            up:    { tex: 'cactus_top', uv: [1, 1, 15, 15] },
            down:  { tex: 'cactus_bottom', uv: [1, 1, 15, 15] },
            north: { tex: 'cactus_side', uv: [1, 0, 15, 16] },
            south: { tex: 'cactus_side', uv: [1, 0, 15, 16] },
            east:  { tex: 'cactus_side', uv: [1, 0, 15, 16] },
            west:  { tex: 'cactus_side', uv: [1, 0, 15, 16] },
          },
        }],
      };
    }

    // 4h. Fences & Stone Walls (neighbor-aware in _resolveDynamicBoxesForSpec -> Pass 1!)
    if (shape === 'fence') {
      return withWl({
        kind: 'fence',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        faces,
        props,
        pickBoxes: [[6 / 16, 0, 6 / 16, 10 / 16, 1, 10 / 16]],
      });
    }
    if (shape === 'wall') {
      return withWl({
        kind: 'wall',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        faces,
        props,
        pickBoxes: [[4 / 16, 0, 4 / 16, 12 / 16, 1, 12 / 16]],
      });
    }

    // 4i. Chain (crossed cutout planes honoring axis x/y/z -> Pass 2!)
    if (shape === 'chain') {
      const rotZ = props.axis === 'x' ? Math.PI / 2 : 0;
      const rotX = props.axis === 'z' ? Math.PI / 2 : 0;
      const pickBox = props.axis === 'x'
        ? [0, 6.5 / 16, 6.5 / 16, 1, 9.5 / 16, 9.5 / 16]
        : (props.axis === 'z' ? [6.5 / 16, 6.5 / 16, 0, 9.5 / 16, 9.5 / 16, 1] : [6.5 / 16, 0, 6.5 / 16, 9.5 / 16, 1, 9.5 / 16]);
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        rotX, rotY: 0, rotZ,
        isFullCube: false,
        pickBoxes: [pickBox],
        boxes: [
          { from: [6.5, 0, 8], to: [9.5, 16, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: 'chain', uv: [0, 0, 3, 16] } } },
          { from: [6.5, 0, 8], to: [9.5, 16, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: 'chain', uv: [3, 0, 6, 16] } } },
        ],
      });
    }

    // 4j. End Rod (6-direction facing base + glowing shaft -> Pass 1!)
    if (blockId === 'end_rod') {
      const f = b.facing || props.facing || 'up';
      let rotX = 0, rotZ = 0;
      if (f === 'down') rotZ = Math.PI;
      else if (f === 'east') rotZ = -Math.PI / 2;
      else if (f === 'west') rotZ = Math.PI / 2;
      else if (f === 'south') rotX = Math.PI / 2;
      else if (f === 'north') rotX = -Math.PI / 2;
      const pickBox = (f === 'east' || f === 'west')
        ? [0, 6 / 16, 6 / 16, 1, 10 / 16, 10 / 16]
        : ((f === 'north' || f === 'south') ? [6 / 16, 6 / 16, 0, 10 / 16, 10 / 16, 1] : [6 / 16, 0, 6 / 16, 10 / 16, 1, 10 / 16]);
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotX, rotY: 0, rotZ,
        isFullCube: false,
        pickBoxes: [pickBox],
        boxes: [
          {
            from: [6, 0, 6], to: [10, 1, 10],
            faces: {
              up: { tex: 'end_rod', uv: [2, 2, 6, 6] }, down: { tex: 'end_rod', uv: [2, 2, 6, 6] },
              north: { tex: 'end_rod', uv: [2, 6, 6, 7] }, south: { tex: 'end_rod', uv: [2, 6, 6, 7] },
              east: { tex: 'end_rod', uv: [2, 6, 6, 7] }, west: { tex: 'end_rod', uv: [2, 6, 6, 7] },
            },
          },
          {
            from: [7, 1, 7], to: [9, 16, 9],
            emHex: 0xfff8e7, emInt: 0.65,
            faces: {
              up: { tex: 'end_rod', uv: [2, 0, 4, 2] }, down: { tex: 'end_rod', uv: [2, 0, 4, 2] },
              north: { tex: 'end_rod', uv: [0, 0, 2, 15] }, south: { tex: 'end_rod', uv: [0, 0, 2, 15] },
              east: { tex: 'end_rod', uv: [0, 0, 2, 15] }, west: { tex: 'end_rod', uv: [0, 0, 2, 15] },
            },
          },
        ],
      };
    }

    // 4k. Lantern & Soul Lantern (glowing body + iron cap + crossed hanging chain -> Pass 2!)
    if (shape === 'lantern') {
      const isSoul = blockId.includes('soul');
      const isHanging = props.hanging === 'true';
      const lTex = isSoul ? 'soul_lantern' : 'lantern';
      const y0 = isHanging ? 1 : 0;
      const gHex = isSoul ? 0x22d3ee : 0xff8c1a;
      const chTop = isHanging ? 16 : y0 + 11;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[5 / 16, y0 / 16, 5 / 16, 11 / 16, (y0 + 9) / 16, 11 / 16]],
        boxes: [
          {
            from: [5, y0, 5], to: [11, y0 + 7, 11],
            faces: {
              north: { tex: lTex, uv: [0, 2, 6, 9], emHex: gHex, emInt: 0.42 },
              south: { tex: lTex, uv: [0, 2, 6, 9], emHex: gHex, emInt: 0.42 },
              east:  { tex: lTex, uv: [0, 2, 6, 9], emHex: gHex, emInt: 0.42 },
              west:  { tex: lTex, uv: [0, 2, 6, 9], emHex: gHex, emInt: 0.42 },
              up:    { tex: lTex, uv: [0, 9, 6, 15] },
              down:  { tex: lTex, uv: [0, 9, 6, 15] },
            },
          },
          {
            from: [6, y0 + 7, 6], to: [10, y0 + 9, 10],
            faces: {
              north: { tex: lTex, uv: [1, 0, 5, 2] }, south: { tex: lTex, uv: [1, 0, 5, 2] },
              east:  { tex: lTex, uv: [1, 0, 5, 2] }, west:  { tex: lTex, uv: [1, 0, 5, 2] },
              up:    { tex: lTex, uv: [1, 10, 5, 14] },
            },
          },
          {
            from: [6.5, y0 + 9, 8], to: [9.5, chTop, 8],
            doubleSide: true, castShadow: false,
            elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] },
            faces: { north: { tex: lTex, uv: [11, 1, 14, isHanging ? 12 : 4] } },
          },
          {
            from: [6.5, y0 + 9, 8], to: [9.5, chTop, 8],
            doubleSide: true, castShadow: false,
            elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] },
            faces: { north: { tex: lTex, uv: [11, 1, 14, isHanging ? 12 : 4] } },
          },
        ],
      };
    }

    // 4l. Non-Redstone Torches (torch, soul_torch, wall_torch, soul_wall_torch -> Pass 2!)
    if (shape === 'torch' && !blockId.includes('redstone')) {
      const isSoul = blockId.includes('soul');
      const isWall = blockId.includes('wall_');
      const tTex = faces[0];
      const rotY = isWall ? (FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0) : 0;
      const from = isWall ? [7, 3.5, 11.5] : [7, 0, 7];
      const to = isWall ? [9, 13.5, 13.5] : [9, 10, 9];
      const elemRot = isWall ? { angle: -22.5, axis: 'x', origin: [8, 8.5, 12.5] } : null;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: isSoul ? 0x38bdf8 : 0xffa838,
        emInt: 0.55,
        doubleSide: false,
        castShadow: false,
        rotY,
        isFullCube: false,
        pickBoxes: [isWall ? rotateLocalBoxY([6, 3, 10], [10, 14, 16], rotY) : [6 / 16, 0, 6 / 16, 10 / 16, 10 / 16, 10 / 16]],
        boxes: [{
          from, to, elemRot,
          faces: {
            north: { tex: tTex, uv: [7, 6, 9, 16] }, south: { tex: tTex, uv: [7, 6, 9, 16] },
            east:  { tex: tTex, uv: [7, 6, 9, 16] }, west:  { tex: tTex, uv: [7, 6, 9, 16] },
            up:    { tex: tTex, uv: [7, 6, 9, 8] },  down:  { tex: tTex, uv: [7, 14, 9, 16] },
          },
        }],
      };
    }

    // 4m. Beds (mattress + 2 oak corner legs -> Pass 1!)
    if (shape === 'bed' || blockId.endsWith('_bed')) {
      const col = blockId.endsWith('_bed') ? blockId.slice(0, -4) : 'red';
      const isHead = props.part !== 'foot';
      const topTex = `bed_${col}_${isHead ? 'head_top' : 'foot_top'}`;
      const sideTex = `bed_${col}_${isHead ? 'head_side' : 'foot_side'}`;
      const bedFaces = {
        up:   { tex: topTex, uv: [0, 0, 16, 16] },
        down: { tex: 'oak_planks', uv: [0, 0, 16, 16] },
        east: { tex: sideTex, uv: [16, 0, 0, 16] },
        west: { tex: sideTex, uv: [0, 0, 16, 16] },
      };
      if (isHead) bedFaces.north = { tex: `bed_${col}_head_end`, uv: [0, 0, 16, 16] };
      else bedFaces.south = { tex: `bed_${col}_foot_end`, uv: [0, 0, 16, 16] };
      const legFaces = {
        down: { tex: 'oak_planks' }, north: { tex: 'oak_planks' }, south: { tex: 'oak_planks' },
        east: { tex: 'oak_planks' }, west: { tex: 'oak_planks' },
      };
      const legCorners = isHead ? [[0, 0], [13, 0]] : [[0, 13], [13, 13]];
      const boxes = [{ from: [0, 3, 0], to: [16, 9, 16], faces: bedFaces }];
      for (const [lx, lz] of legCorners) {
        boxes.push({ from: [lx, 0, lz], to: [lx + 3, 3, lz + 3], faces: legFaces });
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY: FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 9 / 16, 1]],
        boxes,
      };
    }

    // 4n. Anvils (4 stepped boxes -> Pass 1!)
    if (shape === 'anvil' || blockId === 'anvil' || blockId === 'chipped_anvil' || blockId === 'damaged_anvil') {
      const topTex = blockId === 'chipped_anvil' ? 'chipped_anvil_top' : (blockId === 'damaged_anvil' ? 'damaged_anvil_top' : 'anvil_top');
      const aFaces = {
        up: { tex: 'anvil' }, down: { tex: 'anvil' },
        north: { tex: 'anvil' }, south: { tex: 'anvil' },
        east: { tex: 'anvil' }, west: { tex: 'anvil' },
      };
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([0, 0, 2], [16, 16, 14], rotY)],
        boxes: [
          { from: [2, 0, 2], to: [14, 4, 14], faces: aFaces },
          { from: [3, 4, 4], to: [13, 5, 12], faces: aFaces },
          { from: [4, 5, 6], to: [12, 10, 10], faces: aFaces },
          { from: [0, 10, 3], to: [16, 16, 13], faces: { ...aFaces, up: { tex: topTex, uv: [3, 0, 13, 16], rot: 90 } } },
        ],
      };
    }

    // 4n2. Bells (static frame + golden bell -> Pass 1 Chunk Atlas; ringing bells stay dynamic!)
    if (shape === 'bell' || blockId === 'bell') {
      if (!!b.powered || props.powered === 'true' || !!b.ringing || props.ringing === 'true') return null;
      const bellFaces = {
        up:    { tex: 'bell_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'bell_bottom', uv: [0, 0, 16, 16] },
        north: { tex: 'bell_side', uv: [0, 0, 16, 16] },
        south: { tex: 'bell_side', uv: [0, 0, 16, 16] },
        east:  { tex: 'bell_side', uv: [0, 0, 16, 16] },
        west:  { tex: 'bell_side', uv: [0, 0, 16, 16] },
      };
      const stoneFaces = {
        up: { tex: 'stone' }, down: { tex: 'stone' },
        north: { tex: 'stone' }, south: { tex: 'stone' },
        east: { tex: 'stone' }, west: { tex: 'stone' },
      };
      const woodFaces = {
        up: { tex: 'dark_oak_planks' }, down: { tex: 'dark_oak_planks' },
        north: { tex: 'dark_oak_planks' }, south: { tex: 'dark_oak_planks' },
        east: { tex: 'dark_oak_planks' }, west: { tex: 'dark_oak_planks' },
      };
      const boxes = [
        { from: [5, 4.5, 5], to: [11, 11.5, 11], faces: bellFaces },
        { from: [4, 2.5, 4], to: [12, 4.5, 12],  faces: bellFaces },
      ];
      const att = props.attachment || 'floor';
      if (att === 'ceiling') {
        boxes.push({ from: [7, 11.5, 7], to: [9, 16, 9], faces: woodFaces });
      } else if (att === 'single_wall') {
        boxes.push({ from: [0, 11.5, 7], to: [13, 13.5, 9], faces: woodFaces });
      } else if (att === 'double_wall') {
        boxes.push({ from: [0, 11.5, 7], to: [16, 13.5, 9], faces: woodFaces });
      } else {
        boxes.push(
          { from: [0, 11.5, 7],   to: [16, 13.5, 9],   faces: woodFaces },
          { from: [0, 0, 6.5],    to: [2.5, 13.5, 9.5], faces: stoneFaces },
          { from: [13.5, 0, 6.5], to: [16, 13.5, 9.5],  faces: stoneFaces },
        );
      }
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([0, 0, 4], [16, 16, 12], rotY)],
        boxes,
      };
    }

    // 4o. Flower Pot & Potted Plants (terracotta pot Pass 1 + potted plant Pass 2!)
    if (shape === 'pot') {
      const pf = {
        up: { tex: 'flower_pot' }, down: { tex: 'flower_pot' },
        north: { tex: 'flower_pot' }, south: { tex: 'flower_pot' },
        east: { tex: 'flower_pot' }, west: { tex: 'flower_pot' },
      };
      const boxes = [
        { from: [5, 0, 5], to: [11, 6, 6], faces: pf },
        { from: [5, 0, 10], to: [11, 6, 11], faces: pf },
        { from: [5, 0, 6], to: [6, 6, 10], faces: pf },
        { from: [10, 0, 6], to: [11, 6, 10], faces: pf },
        { from: [6, 0, 6], to: [10, 4, 10], faces: { up: { tex: 'dirt', uv: [6, 6, 10, 10] }, down: { tex: 'flower_pot', uv: [6, 6, 10, 10] } } },
      ];
      if (blockId !== 'flower_pot') {
        if (blockId === 'potted_cactus') {
          boxes.push({
            from: [6, 4, 6], to: [10, 15, 10],
            faces: {
              up: { tex: 'cactus_top' }, north: { tex: 'cactus_side' }, south: { tex: 'cactus_side' },
              east: { tex: 'cactus_side' }, west: { tex: 'cactus_side' },
            },
          });
        } else {
          const plantTex = faces[0] && faces[0] !== 'flower_pot' ? faces[0] : blockId.replace(/^potted_/, '');
          const plantPass = isXrayTrans ? 3 : 2;
          boxes.push(
            { from: [3, 4, 8], to: [13, 14.8, 8], pass: plantPass, doubleSide: true, castShadow: false, elemRot: { angle: 45, axis: 'y', origin: [8, 9, 8] }, faces: { north: { tex: plantTex, uv: [0, 0, 16, 16] } } },
            { from: [3, 4, 8], to: [13, 14.8, 8], pass: plantPass, doubleSide: true, castShadow: false, elemRot: { angle: -45, axis: 'y', origin: [8, 9, 8] }, faces: { north: { tex: plantTex, uv: [0, 0, 16, 16] } } },
          );
        }
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[5 / 16, 0, 5 / 16, 11 / 16, blockId === 'flower_pot' ? 6 / 16 : 14 / 16, 11 / 16]],
        boxes,
      };
    }

    // 4p. W17-GL2 + Track 2.1: End Portal Frame (catalog-independent guard + facing rotY + exact Eye UVs -> Pass 1!)
    if (shape === 'end_portal_frame' || blockId === 'end_portal_frame') {
      const hasEye = props.eye === 'true' || props.eye === true || b.eye === true;
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      const boxes = [{
        from: [0, 0, 0], to: [16, 13, 16],
        faces: {
          up:    { tex: 'end_portal_frame_top', uv: [0, 0, 16, 16] },
          down:  { tex: 'end_stone', uv: [0, 0, 16, 16] },
          north: { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
          south: { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
          east:  { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
          west:  { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
        },
      }];
      if (hasEye) {
        boxes.push({
          from: [4, 13, 4], to: [12, 16, 12],
          faces: {
            up:    { tex: 'end_portal_frame_eye', uv: [0, 0, 16, 16] },
            north: { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
            south: { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
            east:  { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
            west:  { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
          },
        });
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, hasEye ? 1 : 13 / 16, 1]],
        boxes,
      };
    }

    // 4q. Enchanting Table (12px obsidian base + floating open crimson/gold spellbook -> Pass 1 Chunk Atlas!)
    if (shape === 'enchanting_table' || blockId === 'enchanting_table') {
      const covF = { up: { tex: 'lectern_book_cover' }, down: { tex: 'lectern_book_cover' }, north: { tex: 'lectern_book_cover' }, south: { tex: 'lectern_book_cover' }, east: { tex: 'lectern_book_cover' }, west: { tex: 'lectern_book_cover' } };
      const pgF  = { up: { tex: 'lectern_book_page' }, down: { tex: 'lectern_book_page' }, north: { tex: 'lectern_book_page' }, south: { tex: 'lectern_book_page' }, east: { tex: 'lectern_book_page' }, west: { tex: 'lectern_book_page' } };
      const gdF  = { up: { tex: 'gold_block' }, down: { tex: 'gold_block' }, north: { tex: 'gold_block' }, south: { tex: 'gold_block' }, east: { tex: 'gold_block' }, west: { tex: 'gold_block' } };
      const bookRot = { angle: 45, axis: 'y', origin: [8, 17, 8] };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 12 / 16, 1]],
        boxes: [
          {
            from: [0, 0, 0], to: [16, 12, 16],
            faces: {
              up:    { tex: 'enchanting_table_top', uv: [0, 0, 16, 16] },
              down:  { tex: 'enchanting_table_bottom', uv: [0, 0, 16, 16] },
              north: { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
              south: { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
              east:  { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
              west:  { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
            },
          },
          { from: [7.5, 16.4, 4.5], to: [8.5, 17.1, 11.5], elemRot: bookRot, faces: covF },
          { from: [3.2, 16.7, 4.5], to: [7.7, 17.2, 11.5], elemRot: bookRot, faces: covF },
          { from: [8.3, 16.7, 4.5], to: [12.8, 17.2, 11.5], elemRot: bookRot, faces: covF },
          { from: [3.5, 16.5, 4.7], to: [12.5, 16.75, 11.3], elemRot: bookRot, faces: gdF },
          { from: [3.8, 17.2, 5.0], to: [7.7, 17.9, 11.0], elemRot: bookRot, faces: pgF },
          { from: [8.3, 17.2, 5.0], to: [12.2, 17.9, 11.0], elemRot: bookRot, faces: pgF },
        ],
      };
    }

    // 4r. Grindstone (wheel + stone legs + dark oak arms -> Pass 1 Chunk Atlas!)
    if (shape === 'grindstone' || blockId === 'grindstone') {
      const woodF = { up: { tex: 'dark_oak_planks' }, down: { tex: 'dark_oak_planks' }, north: { tex: 'dark_oak_planks' }, south: { tex: 'dark_oak_planks' }, east: { tex: 'dark_oak_planks' }, west: { tex: 'dark_oak_planks' } };
      const stoneF = { up: { tex: 'stone' }, down: { tex: 'stone' }, north: { tex: 'stone' }, south: { tex: 'stone' }, east: { tex: 'stone' }, west: { tex: 'stone' } };
      const face = props.face || 'floor';
      const rotX = face === 'ceiling' ? Math.PI : (face === 'wall' ? Math.PI / 2 : 0);
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotX,
        rotY,
        isFullCube: false,
        pickBoxes: [[2 / 16, 0, 2 / 16, 14 / 16, 1, 14 / 16]],
        boxes: [
          {
            from: [4, 4, 2], to: [12, 16, 14],
            faces: {
              up:    { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
              down:  { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
              north: { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
              south: { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
              east:  { tex: 'grindstone_side',  uv: [0, 0, 12, 12] },
              west:  { tex: 'grindstone_side',  uv: [0, 0, 12, 12] },
            },
          },
          { from: [2, 0, 6],  to: [4, 7, 10],   faces: stoneF },
          { from: [12, 0, 6], to: [14, 7, 10],  faces: stoneF },
          { from: [2, 7, 6],  to: [4, 12, 10],  faces: woodF },
          { from: [12, 7, 6], to: [14, 12, 10], faces: woodF },
        ],
      };
    }

    // 4s. Stonecutter (9px base Pass 1 + spinning saw blade Pass 2 Cutout!)
    if (shape === 'stonecutter' || blockId === 'stonecutter') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 9 / 16, 1]],
        boxes: [
          {
            from: [0, 0, 0], to: [16, 9, 16],
            faces: {
              up:    { tex: 'stonecutter_top', uv: [0, 0, 16, 16] },
              down:  { tex: 'stonecutter_bottom', uv: [0, 0, 16, 16] },
              north: { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
              south: { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
              east:  { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
              west:  { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
            },
          },
          {
            from: [1, 9, 8], to: [15, 16, 8],
            pass: isXrayTrans ? 3 : 2,
            doubleSide: true,
            castShadow: false,
            faces: { north: { tex: 'stonecutter_saw', uv: [1, 9, 15, 16] } },
          },
        ],
      };
    }

    // 4t. Campfire & Soul Campfire (4 crossed logs Pass 1 + optional flame cross Pass 2!)
    if (shape === 'camp' || blockId === 'campfire' || blockId === 'soul_campfire') {
      const isSoul = blockId.includes('soul');
      const isLit = props.lit !== 'false' && b.lit !== false;
      const logTex = isLit ? (isSoul ? 'soul_campfire_log_lit' : 'campfire_log_lit') : 'campfire_log';
      const xLogFaces = {
        up:    { tex: logTex, uv: [0, 0, 16, 4] },
        down:  { tex: 'campfire_log', uv: [0, 0, 16, 4] },
        north: { tex: logTex, uv: [0, 0, 16, 4] },
        south: { tex: logTex, uv: [0, 0, 16, 4] },
        east:  { tex: 'campfire_log', uv: [0, 4, 4, 8] },
        west:  { tex: 'campfire_log', uv: [0, 4, 4, 8] },
      };
      const zLogFaces = {
        up:    { tex: logTex, uv: [0, 0, 16, 4], rot: 90 },
        down:  { tex: 'campfire_log', uv: [0, 0, 16, 4], rot: 90 },
        east:  { tex: logTex, uv: [0, 0, 16, 4] },
        west:  { tex: logTex, uv: [0, 0, 16, 4] },
        north: { tex: 'campfire_log', uv: [0, 4, 4, 8] },
        south: { tex: 'campfire_log', uv: [0, 4, 4, 8] },
      };
      const boxes = [
        { from: [0, 0, 1],  to: [16, 4, 5],  faces: xLogFaces },
        { from: [0, 0, 11], to: [16, 4, 15], faces: xLogFaces },
        { from: [1, 3, 0],  to: [5, 7, 16],  faces: zLogFaces },
        { from: [11, 3, 0], to: [15, 7, 16], faces: zLogFaces },
      ];
      if (isLit) {
        const fTex = isSoul ? 'soul_campfire_fire' : 'campfire_fire';
        const fPass = isXrayTrans ? 3 : 2;
        const fEm = isSoul ? 0x22d3ee : 0xff7b1c;
        boxes.push(
          { from: [2, 3, 8], to: [14, 15.5, 8], pass: fPass, doubleSide: true, castShadow: false, emHex: fEm, emInt: 0.7, elemRot: { angle: 45, axis: 'y', origin: [8, 9, 8] }, faces: { north: { tex: fTex, uv: [0, 0, 16, 16] } } },
          { from: [2, 3, 8], to: [14, 15.5, 8], pass: fPass, doubleSide: true, castShadow: false, emHex: fEm, emInt: 0.7, elemRot: { angle: -45, axis: 'y', origin: [8, 9, 8] }, faces: { north: { tex: fTex, uv: [0, 0, 16, 16] } } },
        );
      }
      // Track 2.4: Campfire & Soul Campfire Cooking Food Quads (up to 4 flat 5x5px quads at y=7.2px on 4 corner quadrants, Pass 2 DoubleSide!)
      const foodItems = [];
      const beItems = b.block_entity?.Items;
      const invRec = this._invByPos ? this._invByPos.get(posKey(bx, by, bz)) : null;
      const propCook = b.cooking_slots || props.cooking_slots;
      if (Array.isArray(beItems) && beItems.length) {
        for (let i = 0; i < beItems.length && foodItems.length < 4; i++) {
          const it = beItems[i];
          const id = typeof it === 'string' ? it : (it?.id || it?.item || '');
          if (id) foodItems.push(String(id).toLowerCase().replace(/^minecraft:/, ''));
        }
      } else if (invRec && Array.isArray(invRec.slots) && invRec.slots.length) {
        for (let i = 0; i < invRec.slots.length && foodItems.length < 4; i++) {
          const st = invRec.slots[i];
          if (st?.item && Number(st.count ?? 1) > 0) foodItems.push(String(st.item).toLowerCase().replace(/^minecraft:/, ''));
        }
      } else if (propCook !== undefined && propCook !== null && propCook !== '') {
        const numCnt = typeof propCook === 'number' ? propCook : (/^\d+$/.test(String(propCook).trim()) ? Number(propCook) : NaN);
        if (Number.isFinite(numCnt) && numCnt > 0) {
          const defaults = ['beef', 'porkchop', 'chicken', 'mutton'];
          for (let i = 0; i < Math.min(4, Math.floor(numCnt)); i++) foodItems.push(defaults[i]);
        } else {
          let arr = Array.isArray(propCook) ? propCook : null;
          if (!arr && typeof propCook === 'string') {
            const s = propCook.trim();
            if (s.startsWith('[')) { try { arr = JSON.parse(s); } catch {} }
            else arr = s.split(',').map((x) => x.trim()).filter(Boolean);
          }
          if (Array.isArray(arr)) {
            for (let i = 0; i < arr.length && foodItems.length < 4; i++) {
              const it = arr[i];
              const id = typeof it === 'string' ? it : (it?.item || it?.id || '');
              const clean = String(id).toLowerCase().replace(/^minecraft:/, '').trim();
              if (clean && !/^\d+$/.test(clean)) foodItems.push(clean);
            }
          }
        }
      }
      if (foodItems.length) {
        const foodPass = isXrayTrans ? 3 : 2;
        const corners = [[1.5, 1.5], [9.5, 1.5], [1.5, 9.5], [9.5, 9.5]];
        for (let fi = 0; fi < foodItems.length && fi < 4; fi++) {
          const [fx0, fz0] = corners[fi];
          const fItem = foodItems[fi];
          const fTex = fItem.startsWith('item_') ? fItem : `item_${fItem}`;
          boxes.push({
            from: [fx0, 7.2, fz0],
            to: [fx0 + 5, 7.2, fz0 + 5],
            pass: foodPass,
            doubleSide: true,
            castShadow: false,
            faces: { up: { tex: fTex, uv: [0, 0, 16, 16] } },
          });
        }
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY: FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 7 / 16, 1]],
        boxes,
      };
    }

    // 4u. Cake & Candle Cakes (`cake`, `candle_cake`, `*_candle_cake` -> Pass 1 Chunk Atlas! W19-GL1: -6 DC on #98!)
    if (blockId === 'cake' || blockId === 'candle_cake' || blockId.endsWith('_candle_cake')) {
      const isCandleCake = blockId !== 'cake';
      const bites = isCandleCake ? 0 : Math.max(0, Math.min(6, Number(props.bites ?? 0)));
      const x1 = 1 + bites * 2;
      const boxes = [{
        from: [x1, 0, 1], to: [15, 8, 15],
        faces: {
          up:    { tex: 'cake_top', uv: [x1, 1, 15, 15] },
          down:  { tex: 'cake_bottom', uv: [x1, 1, 15, 15] },
          north: { tex: 'cake_side', uv: [1, 8, 16 - x1, 16] },
          south: { tex: 'cake_side', uv: [x1, 8, 15, 16] },
          east:  { tex: 'cake_side', uv: [1, 8, 15, 16] },
          west:  { tex: bites > 0 ? 'cake_inner' : 'cake_side', uv: [1, 8, 15, 16] },
        },
      }];
      if (isCandleCake) {
        const cTex = blockId === 'candle_cake' ? 'candle' : `${blockId.slice(0, -'_candle_cake'.length)}_candle`;
        const lit = props.lit === 'true' || props.lit === true || !!b.lit;
        const allFace = (tex) => ({ up: { tex }, down: { tex }, north: { tex }, south: { tex }, east: { tex }, west: { tex } });
        boxes.push({
          from: [7, 8, 7], to: [9, 14, 9],
          faces: {
            up:    { tex: cTex, uv: [0, 6, 2, 8] },
            down:  { tex: cTex, uv: [0, 14, 2, 16] },
            north: { tex: cTex, uv: [0, 8, 2, 14] },
            south: { tex: cTex, uv: [0, 8, 2, 14] },
            east:  { tex: cTex, uv: [0, 8, 2, 14] },
            west:  { tex: cTex, uv: [0, 8, 2, 14] },
          },
        });
        boxes.push({
          from: [7.75, 14, 7.75], to: [8.25, 15.2, 8.25],
          castShadow: false,
          faces: allFace('black_concrete'),
        });
        if (lit) {
          boxes.push({
            from: [7.5, 15.2, 7.5], to: [8.5, 17.0, 8.5],
            castShadow: false,
            emHex: 0xff8c1a,
            emInt: 0.95,
            faces: allFace('yellow_concrete'),
          });
        }
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[x1 / 16, 0, 1 / 16, 15 / 16, isCandleCake ? 15 / 16 : 8 / 16, 15 / 16]],
        boxes,
      };
    }

    // 4u2. Candles (1..4 wax sticks + wicks + optional glowing flames -> Pass 1 Chunk Atlas!)
    if (shape === 'candle') {
      const cnt = Math.max(1, Math.min(4, Number(props.candles ?? 1)));
      const lit = props.lit === 'true' || !!b.lit;
      const cTex = faces[0] || blockId;
      const layouts = {
        1: [[7, 7, 6]],
        2: [[5, 7, 6], [9, 6, 5]],
        3: [[5, 6, 5], [9, 6, 6], [7, 9, 3]],
        4: [[5, 5, 5], [9, 5, 6], [5, 9, 3], [9, 9, 5]],
      };
      const allFace = (tex) => ({ up: { tex }, down: { tex }, north: { tex }, south: { tex }, east: { tex }, west: { tex } });
      const wickF = allFace('black_concrete');
      const flameF = allFace('yellow_concrete');
      const boxes = [];
      for (const [cx, cz, ch] of layouts[cnt]) {
        boxes.push({
          from: [cx, 0, cz], to: [cx + 2, ch, cz + 2],
          faces: {
            up:    { tex: cTex, uv: [0, 6, 2, 8] },
            down:  { tex: cTex, uv: [0, 14, 2, 16] },
            north: { tex: cTex, uv: [0, 14 - ch, 2, 14] },
            south: { tex: cTex, uv: [0, 14 - ch, 2, 14] },
            east:  { tex: cTex, uv: [0, 14 - ch, 2, 14] },
            west:  { tex: cTex, uv: [0, 14 - ch, 2, 14] },
          },
        });
        boxes.push({ from: [cx + 0.75, ch, cz + 0.75], to: [cx + 1.25, ch + 1.2, cz + 1.25], castShadow: false, faces: wickF });
        if (lit) {
          boxes.push({ from: [cx + 0.5, ch + 1.2, cz + 0.5], to: [cx + 1.5, ch + 3.0, cz + 1.5], castShadow: false, emHex: 0xff8c1a, emInt: 0.95, faces: flameF });
        }
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[4 / 16, 0, 4 / 16, 12 / 16, 8 / 16, 12 / 16]],
        boxes,
      };
    }

    // 4v. Dragon Egg (4 stepped tiers merged into Pass 1 Chunk Atlas!)
    if (blockId === 'dragon_egg') {
      const df = {
        up: { tex: 'dragon_egg' }, down: { tex: 'dragon_egg' },
        north: { tex: 'dragon_egg' }, south: { tex: 'dragon_egg' },
        east: { tex: 'dragon_egg' }, west: { tex: 'dragon_egg' },
      };
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[1 / 16, 0, 1 / 16, 15 / 16, 1, 15 / 16]],
        boxes: [
          { from: [2, 0, 2],  to: [14, 3, 14],  faces: df },
          { from: [1, 3, 1],  to: [15, 9, 15],  faces: df },
          { from: [2, 9, 2],  to: [14, 13, 14], faces: df },
          { from: [4, 13, 4], to: [12, 16, 12], faces: df },
        ],
      };
    }

    // 4w. Java 26.1 Copper Golem Statue (4 oxidation stages x 4 Mojang poses: standing/sitting/running/star -> Pass 1 Chunk Atlas!)
    const cgStatueM = /^(?:waxed_)?(?:(exposed|weathered|oxidized)_)?copper_golem_statue$/.exec(blockId);
    if (cgStatueM) {
      const stage = cgStatueM[1];
      const baseTex = stage ? `${stage}_copper` : 'copper_block';
      const trimTex = stage ? `${stage}_cut_copper` : 'cut_copper';
      const allBase = {
        up: { tex: baseTex }, down: { tex: baseTex },
        north: { tex: baseTex }, south: { tex: baseTex },
        east: { tex: baseTex }, west: { tex: baseTex },
      };
      const allTrim = {
        up: { tex: trimTex }, down: { tex: trimTex },
        north: { tex: trimTex }, south: { tex: trimTex },
        east: { tex: trimTex }, west: { tex: trimTex },
      };
      const pose = String(props.copper_golem_pose || props.pose || b.pose || 'standing').toLowerCase();
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'south'] ?? Math.PI;
      const boxes = [];
      if (pose === 'sitting') {
        // Seated pose: legs stretched forward, crouched torso, arms resting on knees
        boxes.push(
          { from: [5, 0, 3], to: [7.5, 2.5, 9], faces: allBase },
          { from: [8.5, 0, 3], to: [11, 2.5, 9], faces: allBase },
          { from: [5, 2.2, 6], to: [11, 7.2, 10.2], faces: allBase },
          { from: [3.2, 3.2, 5.2], to: [5, 7.2, 7.5], faces: allTrim, elemRot: { angle: -35, axis: 'x', origin: [4.1, 6.8, 7.0] } },
          { from: [11, 3.2, 5.2], to: [12.8, 7.2, 7.5], faces: allTrim, elemRot: { angle: -35, axis: 'x', origin: [11.9, 6.8, 7.0] } },
          { from: [4.5, 7.2, 5.2], to: [11.5, 11.6, 10.8], faces: allBase },
          { from: [7.2, 7.6, 4.0], to: [8.8, 9.6, 5.4], faces: allTrim },
          { from: [7.4, 11.6, 7.4], to: [8.6, 13.8, 8.6], faces: allTrim },
          { from: [6.5, 13.8, 6.5], to: [9.5, 15.8, 9.5], faces: allTrim },
        );
      } else {
        const legRotL = pose === 'running'
          ? { angle: 28, axis: 'x', origin: [6.2, 4.2, 8] }
          : (pose === 'star' ? { angle: -14, axis: 'z', origin: [6.2, 4.2, 8] } : null);
        const legRotR = pose === 'running'
          ? { angle: -28, axis: 'x', origin: [9.8, 4.2, 8] }
          : (pose === 'star' ? { angle: 14, axis: 'z', origin: [9.8, 4.2, 8] } : null);
        const armRotL = pose === 'star'
          ? { angle: -132, axis: 'z', origin: [4.5, 8.5, 8] }
          : (pose === 'running' ? { angle: -32, axis: 'x', origin: [4.1, 8.6, 8] } : null);
        const armRotR = pose === 'star'
          ? { angle: 132, axis: 'z', origin: [11.5, 8.5, 8] }
          : (pose === 'running' ? { angle: 32, axis: 'x', origin: [11.9, 8.6, 8] } : null);
        boxes.push(
          { from: [5.0, 0, 6.6], to: [7.4, 4.2, 9.4], faces: allBase, ...(legRotL ? { elemRot: legRotL } : {}) },
          { from: [8.6, 0, 6.6], to: [11.0, 4.2, 9.4], faces: allBase, ...(legRotR ? { elemRot: legRotR } : {}) },
          { from: [5.0, 4.0, 6.0], to: [11.0, 9.2, 10.0], faces: allBase },
          { from: [3.2, 4.2, 6.8], to: [5.0, 9.0, 9.2], faces: allTrim, ...(armRotL ? { elemRot: armRotL } : {}) },
          { from: [11.0, 4.2, 6.8], to: [12.8, 9.0, 9.2], faces: allTrim, ...(armRotR ? { elemRot: armRotR } : {}) },
          { from: [4.6, 9.2, 5.2], to: [11.4, 13.4, 10.8], faces: allBase },
          { from: [7.2, 9.5, 4.0], to: [8.8, 11.4, 5.3], faces: allTrim },
          { from: [7.4, 13.4, 7.4], to: [8.6, 14.8, 8.6], faces: allTrim },
          { from: [6.6, 14.8, 6.6], to: [9.4, 16.0, 9.4], faces: allTrim },
        );
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        rotY,
        isFullCube: false,
        pickBoxes: [[3 / 16, 0, 4 / 16, 13 / 16, 1, 12 / 16]],
        boxes,
      };
    }

    // 5. Sub-voxel Slabs (top/bottom; double falls through to full cube below)
    if (shape === 'slab' && props.type !== 'double') {
      const y0 = props.type === 'top' ? 8 : 0;
      const y1 = y0 + 8;
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[0, y0 / 16, 0, 1, y1 / 16, 1]],
        boxes: [{
          from: [0, y0, 0],
          to: [16, y1, 16],
          faces: {
            east: { tex: faces[0] }, west: { tex: faces[1] },
            up: { tex: faces[2] }, down: { tex: faces[3] },
            south: { tex: faces[4] }, north: { tex: faces[5] },
          },
        }],
      });
    }

    // 5b. W17-GL3: Plain Signs (*_sign, *_wall_sign, *_hanging_sign without text) -> Pass 1 Opaque Chunk Atlas!
    if ((shape === 'sign' || blockId.endsWith('_sign')) && !blockId.endsWith('_banner')) {
      const hasSideText = (d) => {
        if (!d) return false;
        if (typeof d === 'string') return d.trim().length > 0;
        const msgs = Array.isArray(d) ? d : (Array.isArray(d.messages) ? d.messages : []);
        return msgs.some((m) => String(m || '').replace(/^"|"$/g, '').trim().length > 0);
      };
      const hasSignText = hasSideText(b.sign_text) || hasSideText(b.text) || hasSideText(b.front_text) || hasSideText(b.back_text)
        || hasSideText(b.block_entity?.front_text) || hasSideText(b.block_entity?.back_text);
      if (!hasSignText) {
        const isWall = blockId.includes('wall_');
        const isHanging = blockId.includes('hanging_sign');
        const wTex = (faces[0] && faces[0] !== blockId) ? faces[0] : `${blockId.replace(/_wall_hanging_sign$|_hanging_sign$|_wall_sign$|_sign$/, '')}_planks`;
        const wFaces = {
          up: { tex: wTex }, down: { tex: wTex },
          north: { tex: wTex }, south: { tex: wTex },
          east: { tex: wTex }, west: { tex: wTex },
        };
        const boxes = [];
        if (isHanging) {
          const chainFaces = {
            up: { tex: 'iron_block' }, down: { tex: 'iron_block' },
            north: { tex: 'iron_block' }, south: { tex: 'iron_block' },
            east: { tex: 'iron_block' }, west: { tex: 'iron_block' },
          };
          boxes.push({ from: [1, 0, 7], to: [15, 10, 9], faces: wFaces });
          if (isWall) {
            boxes.push(
              { from: [0, 14, 6], to: [16, 16, 10], faces: wFaces },
              { from: [2.5, 10, 7.4], to: [3.7, 14, 8.6], faces: chainFaces },
              { from: [12.3, 10, 7.4], to: [13.5, 14, 8.6], faces: chainFaces },
            );
          } else if (props.attached === 'true') {
            boxes.push(
              { from: [5.2, 10, 7.4], to: [6.4, 16, 8.6], elemRot: { angle: -24, axis: 'z', origin: [8, 16, 8] }, faces: chainFaces },
              { from: [9.6, 10, 7.4], to: [10.8, 16, 8.6], elemRot: { angle: 24, axis: 'z', origin: [8, 16, 8] }, faces: chainFaces },
            );
          } else {
            boxes.push(
              { from: [2.5, 10, 7.4], to: [3.7, 16, 8.6], faces: chainFaces },
              { from: [12.3, 10, 7.4], to: [13.5, 16, 8.6], faces: chainFaces },
            );
          }
        } else if (isWall) {
          boxes.push({ from: [1, 4.5, 14], to: [15, 11.5, 15.8], faces: wFaces });
        } else {
          boxes.push(
            { from: [7.1, 0, 7.1], to: [8.9, 9, 8.9], faces: wFaces },
            { from: [1, 9, 7.2], to: [15, 16, 8.8], faces: wFaces },
          );
        }
        let rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
        if (!isWall && props.rotation !== undefined) {
          rotY = Math.PI - ((Number(props.rotation) || 0) * Math.PI) / 8;
        }
        return withWl({
          kind: 'boxes',
          pass: isXrayTrans ? 3 : 1,
          opKey,
          emHex: 0, emInt: 0,
          doubleSide: false,
          castShadow: true,
          rotY,
          isFullCube: false,
          pickBoxes: [isWall ? rotateLocalBoxY([1, 4.5, 14], [15, 11.5, 16], rotY) : [1 / 16, 0, 6 / 16, 15 / 16, 1, 10 / 16]],
          boxes,
        });
      }
      return null;
    }

    // 5c. W18-V10: Custom-Patterned & Plain Banners (*_banner, *_wall_banner) -> Pass 1 Chunk Atlas (0 extra DC)!
    if (blockId.endsWith('_banner')) {
      const isWall = blockId.includes('wall_');
      const col = blockId.replace(/_wall_banner$/, '').replace(/_banner$/, '');
      const rawPats = Array.isArray(b.block_entity?.patterns)
        ? b.block_entity.patterns
        : (Array.isArray(b.patterns) ? b.patterns : []);
      const effectivePats = (b.ominous || props.ominous === 'true') && !rawPats.length
        ? [{ pattern: 'border', color: 'gray' }, { pattern: 'ominous', color: 'black' }]
        : rawPats;
      const clothTex = effectivePats.length > 0
        ? this._getBannerAtlasTileKey(col, effectivePats)
        : `${col}_wool`;
      if (clothTex && this.chunkAtlas?.getTile(clothTex)) {
        const oakFaces = {
          up: { tex: 'oak_planks' }, down: { tex: 'oak_planks' },
          north: { tex: 'oak_planks' }, south: { tex: 'oak_planks' },
          east: { tex: 'oak_planks' }, west: { tex: 'oak_planks' },
        };
        const cFaces = {
          up: { tex: clothTex, uv: [0, 0, 16, 2] },
          down: { tex: clothTex, uv: [0, 14, 16, 16] },
          north: { tex: clothTex, uv: [0, 0, 16, 16] },
          south: { tex: clothTex, uv: [0, 0, 16, 16] },
          east: { tex: clothTex, uv: [0, 0, 2, 16] },
          west: { tex: clothTex, uv: [14, 0, 16, 16] },
        };
        const boxes = isWall
          ? [
              { from: [1, 12.5, 13.5], to: [15, 14.5, 15.5], faces: oakFaces },
              { from: [1.5, 0, 14], to: [14.5, 13.5, 15], faces: cFaces },
            ]
          : [
              { from: [7.2, 0, 7.2], to: [8.8, 16, 8.8], faces: oakFaces },
              { from: [1, 14, 7.2], to: [15, 15.6, 8.8], faces: oakFaces },
              { from: [1.5, 2, 8.8], to: [14.5, 14.8, 9.8], faces: cFaces },
            ];
        let rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
        if (!isWall && props.rotation !== undefined) {
          rotY = Math.PI - ((Number(props.rotation) || 0) * Math.PI) / 8;
        }
        return {
          kind: 'boxes',
          pass: isXrayTrans ? 3 : 1,
          opKey,
          emHex: 0, emInt: 0,
          doubleSide: false,
          castShadow: true,
          rotY,
          isFullCube: false,
          pickBoxes: [isWall ? rotateLocalBoxY([1, 0, 13.5], [15, 14.5, 15.5], rotY) : [1.5 / 16, 0, 7 / 16, 14.5 / 16, 1, 10 / 16]],
          boxes,
        };
      }
      return null;
    }

    // 6a. W17-GL3: Flat Cutout Decals (glow_lichen, sculk_vein, resin_clump, lily_pad, frogspawn -> Pass 2 Cutout!)
    if (
      blockId === 'glow_lichen' || blockId === 'sculk_vein' || blockId === 'resin_clump' ||
      blockId === 'lily_pad' || blockId === 'frogspawn'
    ) {
      const isMultiFace = blockId === 'glow_lichen' || blockId === 'sculk_vein' || blockId === 'resin_clump';
      const dTex = blockId;
      const boxes = [];
      if (isMultiFace) {
        if (props.north === 'true') boxes.push({ from: [0, 0, 0.4], to: [16, 16, 0.4], faces: { south: { tex: dTex, uv: [0, 0, 16, 16] } } });
        if (props.south === 'true') boxes.push({ from: [0, 0, 15.6], to: [16, 16, 15.6], faces: { north: { tex: dTex, uv: [0, 0, 16, 16] } } });
        if (props.west === 'true')  boxes.push({ from: [0.4, 0, 0], to: [0.4, 16, 16], faces: { east: { tex: dTex, uv: [0, 0, 16, 16] } } });
        if (props.east === 'true')  boxes.push({ from: [15.6, 0, 0], to: [15.6, 16, 16], faces: { west: { tex: dTex, uv: [0, 0, 16, 16] } } });
        if (props.up === 'true')    boxes.push({ from: [0, 15.6, 0], to: [16, 15.6, 16], faces: { down: { tex: dTex, uv: [0, 0, 16, 16] } } });
        if (props.down === 'true')  boxes.push({ from: [0, 0.4, 0], to: [16, 0.4, 16], faces: { up: { tex: dTex, uv: [0, 0, 16, 16] } } });
      }
      if (boxes.length === 0) {
        boxes.push({ from: [0, 0.25, 0], to: [16, 0.25, 16], faces: { up: { tex: dTex, uv: [0, 0, 16, 16] } } });
      }
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, 2 / 16, 1]],
        boxes,
      });
    }

    // 6. Sub-voxel Carpets (incl. W19-V6 Pale Moss Carpet 1.21.4 north/south/east/west low/tall side drapes!) & Snow Layers
    if (shape === 'carpet' || shape === 'snow_layer' || blockId === 'pale_moss_carpet') {
      const hPx = shape === 'snow_layer'
        ? Math.max(1, Math.min(8, Number(props.layers ?? 1))) * 2
        : 1;
      const boxes = [];
      const hasBottom = blockId !== 'pale_moss_carpet' || props.bottom !== 'false';
      if (hasBottom) {
        boxes.push({
          from: [0, 0, 0],
          to: [16, hPx, 16],
          faces: {
            east: { tex: faces[0] }, west: { tex: faces[1] },
            up: { tex: faces[2] }, down: { tex: faces[3] },
            south: { tex: faces[4] }, north: { tex: faces[5] },
          },
        });
      }
      if (blockId === 'pale_moss_carpet') {
        const drapePass = isXrayTrans ? 3 : 2;
        const sideDefs = [
          ['north', [0, 0, 0.3], [16, 16, 0.3], 'south'],
          ['south', [0, 0, 15.7], [16, 16, 15.7], 'north'],
          ['east',  [15.7, 0, 0], [15.7, 16, 16], 'west'],
          ['west',  [0.3, 0, 0], [0.3, 16, 16], 'east'],
        ];
        for (const [dir, dFrom, dTo, fName] of sideDefs) {
          const sv = String(props[dir] ?? b[dir] ?? 'none').toLowerCase();
          if (sv === 'low' || sv === 'tall') {
            const dTex = sv === 'tall' ? 'pale_moss_carpet_side_tall' : 'pale_moss_carpet_side_small';
            boxes.push({
              from: dFrom,
              to: dTo,
              pass: drapePass,
              doubleSide: true,
              castShadow: false,
              faces: { [fName]: { tex: dTex, uv: [0, 0, 16, 16] } },
            });
          }
        }
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: hPx >= 4,
        isFullCube: false,
        pickBoxes: [[0, 0, 0, 1, blockId === 'pale_moss_carpet' && boxes.length > 1 ? 0.5 : hPx / 16, 1]],
        boxes,
      };
    }

    // 7. Static Stairs (recomputes neighbor corner joins dynamically in _flushDirtyChunks!)
    if (shape === 'stairs') {
      const facing = b.facing || props.facing || 'east';
      const half = props.half || 'bottom';
      const rotY = DIR_YAW[facing] ?? 0;
      const by0 = half === 'top' ? 8 : 0, by1 = half === 'top' ? 16 : 8;
      const sy0 = half === 'top' ? 0 : 8, sy1 = half === 'top' ? 8 : 16;
      return withWl({
        kind: 'stairs',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        faces,
        facing,
        half,
        rotY,
        explicitShape: props.shape || null,
        pickBoxes: [
          [0, by0 / 16, 0, 1, by1 / 16, 1],
          rotateLocalBoxY([8, sy0, 0], [16, sy1, 16], rotY),
        ],
      });
    }

    // 8. Glass Panes, Stained Glass Panes & Iron Bars (neighbor-connected in _flushDirtyChunks!)
    if (shape === 'pane') {
      const isStained = blockId.includes('stained_glass');
      const isGlassPane = blockId === 'glass_pane' || blockId.endsWith('_stained_glass_pane');
      const topTex = isGlassPane ? `${blockId}_top` : faces[2];
      return withWl({
        kind: 'pane',
        pass: (isStained || isXrayTrans) ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: !isStained,
        isFullCube: false,
        blockId,
        faces,
        topTex,
        props,
        pickBoxes: [[7 / 16, 0, 7 / 16, 9 / 16, 1, 9 / 16]],
      });
    }

    // 9. Ladder -> Pass 2 Cutout
    if (blockId === 'ladder') {
      const rotY = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: true,
        castShadow: false,
        rotY,
        isFullCube: false,
        pickBoxes: [rotateLocalBoxY([0, 0, 14], [16, 16, 16], rotY)],
        boxes: [{
          from: [0, 0, 15.2],
          to: [16, 16, 15.2],
          faces: { north: { tex: 'ladder', uv: [0, 0, 16, 16] } },
        }],
      });
    }

    // 10. Vine -> Pass 2 Cutout (neighbor-dependent)
    if (blockId === 'vine') {
      return {
        kind: 'vine',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        props,
        facing: b.facing || props.facing || null,
        pickBoxes: [[0, 0, 14 / 16, 1, 1, 1]],
      };
    }

    // 11. Scaffolding -> Pass 2 Cutout
    if (blockId === 'scaffolding') {
      const postFaces = {
        up: { tex: 'scaffolding_top' }, down: { tex: 'scaffolding_top' },
        north: { tex: 'scaffolding_side' }, south: { tex: 'scaffolding_side' },
        east: { tex: 'scaffolding_side' }, west: { tex: 'scaffolding_side' },
      };
      const postY0 = props.bottom === 'true' ? 2 : 0;
      const boxes = [
        { from: [0, postY0, 0], to: [2, 14, 2], faces: postFaces },
        { from: [14, postY0, 0], to: [16, 14, 2], faces: postFaces },
        { from: [0, postY0, 14], to: [2, 14, 16], faces: postFaces },
        { from: [14, postY0, 14], to: [16, 14, 16], faces: postFaces },
        {
          from: [0, 14, 0], to: [16, 16, 16],
          faces: {
            up: { tex: 'scaffolding_top', uv: [0, 0, 16, 16] },
            down: { tex: 'scaffolding_top', uv: [0, 0, 16, 16] },
            north: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
            south: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
            east: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
            west: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
          },
        },
      ];
      if (props.bottom === 'true') {
        boxes.push({
          from: [0, 0, 0], to: [16, 2, 16],
          faces: {
            up: { tex: 'scaffolding_bottom', uv: [0, 0, 16, 16] },
            down: { tex: 'scaffolding_bottom', uv: [0, 0, 16, 16] },
            north: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
            south: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
            east: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
            west: { tex: 'scaffolding_side', uv: [0, 0, 16, 2] },
          },
        });
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: true,
        boxes,
      };
    }

    // 11b. W18-V9: Bamboo Stalk (age 0..1) + Leaves (none/small/large), Bamboo Sapling, Torchflower Crop (age 0..1), & Pitcher Crop (age 0..4, half)!
    if (blockId === 'bamboo') {
      const bAge = Math.max(0, Math.min(1, Math.round(Number(props.age ?? b.age ?? 0) || 0)));
      const leaves = String(props.leaves ?? b.leaves ?? 'none').toLowerCase();
      const sMin = bAge >= 1 ? 6.5 : 7.0;
      const sMax = bAge >= 1 ? 9.5 : 9.0;
      const stalkFaces = {
        up:    { tex: 'bamboo_stalk', uv: [13, 0, 16, 3] },
        down:  { tex: 'bamboo_stalk', uv: [13, 0, 16, 3] },
        north: { tex: 'bamboo_stalk', uv: [0, 0, 3, 16] },
        south: { tex: 'bamboo_stalk', uv: [0, 0, 3, 16] },
        east:  { tex: 'bamboo_stalk', uv: [3, 0, 6, 16] },
        west:  { tex: 'bamboo_stalk', uv: [3, 0, 6, 16] },
      };
      const boxes = [{ from: [sMin, 0, sMin], to: [sMax, 16, sMax], pass: isXrayTrans ? 3 : 1, faces: stalkFaces }];
      if (leaves === 'small' || leaves === 'large') {
        const lTex = leaves === 'large' ? 'bamboo_large_leaves' : 'bamboo_small_leaves';
        const lPass = isXrayTrans ? 3 : 2;
        boxes.push(
          { from: [0, 0, 8], to: [16, 16, 8], pass: lPass, doubleSide: true, castShadow: false, elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: lTex, uv: [0, 0, 16, 16] } } },
          { from: [0, 0, 8], to: [16, 16, 8], pass: lPass, doubleSide: true, castShadow: false, elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: lTex, uv: [0, 0, 16, 16] } } },
        );
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 1,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: false,
        castShadow: true,
        isFullCube: false,
        pickBoxes: [[sMin / 16, 0, sMin / 16, sMax / 16, 1, sMax / 16]],
        boxes,
      };
    }
    if (blockId === 'bamboo_sapling' || blockId === 'torchflower_crop' || blockId === 'pitcher_crop') {
      const rawAge = props.age !== undefined ? Number(props.age) : (b.age !== undefined ? Number(b.age) : 0);
      let cTex = 'bamboo_stage0';
      if (blockId === 'torchflower_crop') {
        const st = Number.isFinite(rawAge) ? Math.max(0, Math.min(1, Math.round(rawAge))) : 0;
        cTex = `torchflower_crop_stage${st}`;
      } else if (blockId === 'pitcher_crop') {
        const st = Number.isFinite(rawAge) ? Math.max(0, Math.min(4, Math.round(rawAge))) : 0;
        const isUpper = String(props.half || b.half || 'lower').toLowerCase() === 'upper';
        if (isUpper) {
          cTex = st >= 4 ? 'pitcher_crop_top_stage_4' : 'pitcher_crop_top_stage_3';
        } else {
          cTex = st <= 0 ? 'pitcher_crop_bottom' : `pitcher_crop_bottom_stage_${st}`;
        }
      }
      return {
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0, emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[0.15, 0, 0.15, 0.85, 1, 0.85]],
        boxes: [
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: cTex, uv: [0, 0, 16, 16] } } },
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: cTex, uv: [0, 0, 16, 16] } } },
        ],
      };
    }

    // 12. Cross Plants / Flowers / Saplings / Grass / Kelp / Seagrass / Eyeblossom / Pale Hanging Moss -> Pass 2 Cutout
    if (blockId === 'pale_hanging_moss') {
      return {
        kind: 'pale_moss',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: 0,
        emInt: 0,
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        explicitTip: props.tip === 'true',
        pickBoxes: [[0.15, 0, 0.15, 0.85, 1, 0.85]],
      };
    }
    if (shape === 'cross' || blockId === 'cobweb' || blockId === 'kelp' || blockId === 'kelp_plant' || blockId === 'seagrass' || blockId === 'tall_seagrass' || blockId === 'cave_vines' || blockId === 'cave_vines_plant') {
      let plantTex = blockId === 'tall_seagrass'
        ? (props.half === 'upper' ? 'tall_seagrass_top' : 'tall_seagrass_bottom')
        : (blockId === 'kelp' || blockId === 'kelp_plant' || blockId === 'seagrass' || blockId === 'cave_vines' || blockId === 'cave_vines_plant' ? blockId : faces[0]);
      const hasBerries = (blockId === 'cave_vines' || blockId === 'cave_vines_plant') && (props.berries === 'true' || props.berries === true || !!b.berries);
      if (hasBerries) {
        plantTex = `${blockId}_lit`;
      } else if (props.half === 'upper' && plantTex.includes('_bottom')) {
        plantTex = plantTex.replace('_bottom', '_top');
      }
      // Track 2.5: Exact Minecraft crop _stage{age} textures with safe clamping (zero 404s!)
      const rawAge = props.age !== undefined ? Number(props.age) : (b.age !== undefined ? Number(b.age) : NaN);
      if (blockId === 'wheat') {
        const st = Number.isFinite(rawAge) ? Math.max(0, Math.min(7, Math.round(rawAge))) : 7;
        plantTex = `wheat_stage${st}`;
      } else if (blockId === 'carrots' || blockId === 'potatoes') {
        let st = 3;
        if (Number.isFinite(rawAge)) {
          const a = Math.max(0, Math.min(7, Math.round(rawAge)));
          st = a <= 1 ? 0 : (a <= 3 ? 1 : (a <= 6 ? 2 : 3));
        }
        plantTex = `${blockId}_stage${st}`;
      } else if (blockId === 'beetroots' || blockId === 'sweet_berry_bush') {
        const st = Number.isFinite(rawAge) ? Math.max(0, Math.min(3, Math.round(rawAge))) : 3;
        plantTex = `${blockId}_stage${st}`;
      } else if (blockId === 'nether_wart') {
        const st = Number.isFinite(rawAge) ? Math.max(0, Math.min(2, Math.round(rawAge))) : 2;
        plantTex = `nether_wart_stage${st}`;
      }
      const isOpenEye = blockId === 'open_eyeblossom';
      return withWl({
        kind: 'boxes',
        pass: isXrayTrans ? 3 : 2,
        opKey,
        emHex: hasBerries ? 0xf59e0b : (isOpenEye ? 0xff8c1a : 0),
        emInt: hasBerries ? 0.42 : (isOpenEye ? 0.65 : 0),
        doubleSide: true,
        castShadow: false,
        isFullCube: false,
        pickBoxes: [[0.15, 0, 0.15, 0.85, 1, 0.85]],
        boxes: [
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: plantTex, uv: [0, 0, 16, 16] } } },
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: plantTex, uv: [0, 0, 16, 16] } } },
        ],
      });
    }

    // 13. Full Cubes (Opaque, Emissive, Cutout clear glass/leaves/grates/spawner, Translucent stained glass/ice/slime/honey!)
    if (shape !== 'cube' && !(shape === 'slab' && props.type === 'double')) return null;
    if (FULL_OCCLUDER_EXCLUDE.has(blockId) && !isFullCubeTranslucent(blockId)) return null;

    let rotX = 0, rotY = 0, rotZ = 0;
    const axisVal = b.axis || props.axis;
    if (axisVal === 'x') rotZ = Math.PI / 2;
    else if (axisVal === 'z') rotX = Math.PI / 2;
    else if ((b.facing || props.facing) && (b.facing || props.facing) in FACING_NORTH_YAW) {
      rotY = FACING_NORTH_YAW[b.facing || props.facing] || 0;
    }

    const isTranslucentCube =
      blockId === 'tinted_glass' || blockId.includes('stained_glass') ||
      blockId === 'ice' || blockId === 'frosted_ice' ||
      blockId === 'slime_block' || blockId === 'honey_block';
    const isClearGlass = blockId === 'glass';
    const isCutoutCube =
      isClearGlass || (
        !isTranslucentCube && (
          !!cat?.tr || blockId.endsWith('_leaves') || blockId.endsWith('_grate') ||
          blockId === 'spawner' || blockId === 'trial_spawner' || blockId === 'vault' || blockId === 'mangrove_roots'
        )
      );

    let pass = 1;
    if (isTranslucentCube || isXrayTrans) pass = 3;
    else if (isCutoutCube) pass = 2;

    const isEmissive =
      blockId === 'glowstone' || blockId === 'sea_lantern' || blockId === 'shroomlight' ||
      blockId === 'jack_o_lantern' || blockId === 'magma_block' || blockId.includes('froglight');
    let emHex = isEmissive ? 0xffddaa : 0;
    let emInt = isEmissive ? 0.22 : 0;
    let cubeFaces = faces;

    // Wave 11 & Wave 14 Block Visuals: Respawn Anchor, Creaking Heart, Sculk Catalyst (bloom), Trial Spawner, & Vault
    if (blockId === 'respawn_anchor') {
      const charges = Math.max(0, Math.min(4, Number(props.charges ?? b.signal ?? 0)));
      const sideT = `respawn_anchor_side${charges}`;
      const topT = charges > 0 ? 'respawn_anchor_top' : 'respawn_anchor_top_off';
      cubeFaces = [sideT, sideT, topT, 'respawn_anchor_bottom', sideT, sideT];
      if (charges > 0) {
        emHex = 0x3b1366;
        emInt = 0.04 + charges * 0.015;
      }
    } else if (blockId === 'creaking_heart') {
      const chState = String(props.creaking_heart_state || b.creaking_heart_state || (b.active === true || props.active === 'true' ? 'awake' : 'uprooted')).toLowerCase();
      if (chState === 'awake' || chState === 'active') {
        cubeFaces = ['creaking_heart_awake', 'creaking_heart_awake', 'creaking_heart_top_awake', 'creaking_heart_top_awake', 'creaking_heart_awake', 'creaking_heart_awake'];
        emHex = 0xff7b1c;
        emInt = 0.65;
      } else if (chState === 'dormant') {
        cubeFaces = ['creaking_heart_dormant', 'creaking_heart_dormant', 'creaking_heart_top_dormant', 'creaking_heart_top_dormant', 'creaking_heart_dormant', 'creaking_heart_dormant'];
      } else {
        cubeFaces = ['creaking_heart', 'creaking_heart', 'creaking_heart_top', 'creaking_heart_top', 'creaking_heart', 'creaking_heart'];
      }
    } else if (blockId === 'sculk_catalyst' && (!!b.bloom || props.bloom === 'true')) {
      cubeFaces = ['sculk_catalyst_side_bloom', 'sculk_catalyst_side_bloom', 'sculk_catalyst_top_bloom', 'sculk_catalyst_bottom', 'sculk_catalyst_side_bloom', 'sculk_catalyst_side_bloom'];
      emHex = 0x0ea5e9;
      emInt = 0.26;
    } else if (blockId === 'trial_spawner') {
      const ts = this._resolveTrialSpawnerAppearance(b, props);
      cubeFaces = ts.faces;
      emHex = ts.emHex;
      emInt = ts.emInt;
    } else if (blockId === 'frosted_ice') {
      const fAge = Math.max(0, Math.min(3, Number(props.age ?? b.age ?? 0)));
      const fTex = `frosted_ice_${fAge}`;
      cubeFaces = [fTex, fTex, fTex, fTex, fTex, fTex];
    } else if (blockId === 'suspicious_sand' || blockId === 'suspicious_gravel') {
      const d = Math.max(0, Math.min(3, Number(props.dusted ?? b.dusted ?? 0)));
      const sTex = `${blockId}_${d}`;
      cubeFaces = [sTex, sTex, sTex, sTex, sTex, sTex];
    } else if (blockId === 'chorus_flower') {
      const cfAge = Number(props.age ?? b.age ?? 0);
      if (cfAge >= 5) {
        cubeFaces = ['chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead'];
      }
    } else if (blockId === 'vault') {
      const vs = this._resolveVaultAppearance(b, props);
      cubeFaces = vs.faces;
      emHex = vs.emHex;
      emInt = vs.emInt;
    } else if (blockId === 'spawner') {
      emHex = 0xff7b1c;
      emInt = 0.14;
    }

    const selfCullId = (isTranslucentCube || isClearGlass) ? blockId : null;
    const useAO = !isTranslucentCube && !isClearGlass;
    const castShadow = !isTranslucentCube && !isClearGlass;

    let innerCore = null;
    if (blockId === 'slime_block' || blockId === 'honey_block') {
      const isSlime = blockId === 'slime_block';
      const cMin = isSlime ? 3 : 1;
      const cMax = isSlime ? 13 : 15;
      const cUv = [cMin, cMin, cMax, cMax];
      innerCore = {
        pass: isXrayTrans ? 3 : 1,
        from: [cMin, cMin, cMin],
        to: [cMax, cMax, cMax],
        faces: isSlime
          ? {
              east: { tex: 'slime_block', uv: cUv }, west: { tex: 'slime_block', uv: cUv },
              up: { tex: 'slime_block', uv: cUv }, down: { tex: 'slime_block', uv: cUv },
              south: { tex: 'slime_block', uv: cUv }, north: { tex: 'slime_block', uv: cUv },
            }
          : {
              east: { tex: 'honey_block_side', uv: cUv }, west: { tex: 'honey_block_side', uv: cUv },
              up: { tex: 'honey_block_top', uv: cUv }, down: { tex: 'honey_block_bottom', uv: cUv },
              south: { tex: 'honey_block_side', uv: cUv }, north: { tex: 'honey_block_side', uv: cUv },
            },
      };
    }

    return {
      kind: 'cube',
      pass,
      opKey,
      faceKeys: cubeFaces,
      rotX,
      rotY,
      rotZ,
      emHex,
      emInt,
      selfCullId,
      skipOpaque: true,
      useAO,
      castShadow,
      innerCore,
      ...(blockId === 'spawner' ? {
        spawnerMob: {
          mobKey: String(b.spawn_mob || props.spawn_mob || b.mob || props.mob || b.block_entity?.SpawnData?.entity?.id || b.block_entity?.mob || 'zombie').toLowerCase().replace(/^minecraft:/, ''),
          colorHex: 0x4d7c3f,
        },
      } : {}),
      isFullCube: true,
    };
  }

  _resolveTrialSpawnerAppearance(b, props) {
    const st = String(props?.trial_spawner_state || b?.trial_spawner_state || 'active');
    const ominous = !!b?.ominous || props?.ominous === 'true';
    const isEject = st === 'ejecting_reward';
    const isInactive = st === 'inactive' || st === 'cooldown';
    const side = isInactive
      ? (ominous ? 'trial_spawner_side_inactive_ominous' : 'trial_spawner_side_inactive')
      : (ominous ? 'trial_spawner_side_active_ominous' : 'trial_spawner_side_active');
    const top = isEject
      ? (ominous ? 'trial_spawner_top_ejecting_reward_ominous' : 'trial_spawner_top_ejecting_reward')
      : isInactive
        ? (ominous ? 'trial_spawner_top_inactive_ominous' : 'trial_spawner_top_inactive')
        : (ominous ? 'trial_spawner_top_active_ominous' : 'trial_spawner_top_active');
    const activeGlow = !isInactive;
    return {
      faces: [side, side, top, 'trial_spawner_bottom', side, side],
      emHex: activeGlow ? (ominous ? 0x22d3ee : 0xf59e0b) : 0,
      emInt: activeGlow ? (isEject ? 0.36 : 0.24) : 0,
    };
  }

  _resolveVaultAppearance(b, props) {
    const st = String(props?.vault_state || b?.vault_state || 'active');
    const ominous = !!b?.ominous || props?.ominous === 'true';
    const isEject = st === 'ejecting';
    const isUnlock = st === 'unlocking';
    const isOff = st === 'inactive';
    const front = isEject
      ? (ominous ? 'vault_front_ejecting_ominous' : 'vault_front_ejecting')
      : isOff
        ? (ominous ? 'vault_front_off_ominous' : 'vault_front_off')
        : (ominous ? 'vault_front_on_ominous' : 'vault_front_on');
    const side = isOff
      ? (ominous ? 'vault_side_off_ominous' : 'vault_side_off')
      : (ominous ? 'vault_side_on_ominous' : 'vault_side_on');
    const top = (isEject || isUnlock)
      ? (ominous ? 'vault_top_ejecting_ominous' : 'vault_top_ejecting')
      : (ominous ? 'vault_top_ominous' : 'vault_top');
    const bottom = ominous ? 'vault_bottom_ominous' : 'vault_bottom';
    const activeGlow = !isOff;
    return {
      faces: [side, side, top, bottom, side, front],
      emHex: activeGlow ? (ominous ? 0x22d3ee : 0xf59e0b) : 0,
      emInt: activeGlow ? (isUnlock ? 0.48 : (isEject ? 0.36 : 0.22)) : 0,
    };
  }

  _resolveDynamicBoxesForSpec(entry) {
    const spec = entry.staticSpec;
    const bx = entry.x, by = entry.y, bz = entry.z;
    const posLookup = this._posLookup;
    if (spec.kind === 'stairs') {
      const { faces, facing, half, rotY, explicitShape } = spec;
      const isTop = half === 'top';
      const sFaces = {
        east: { tex: faces[0] }, west: { tex: faces[1] },
        up: { tex: faces[2] }, down: { tex: faces[3] },
        south: { tex: faces[4] }, north: { tex: faces[5] },
      };
      let sShape = explicitShape || 'straight';
      if (!explicitShape && posLookup && DIR_VEC[facing]) {
        const leftOf = { north: 'west', east: 'north', south: 'east', west: 'south' };
        const rightOf = { north: 'east', east: 'south', south: 'west', west: 'north' };
        const getStairAt = (nx, ny, nz) => {
          if (nx < this.xray.minX || nx > this.xray.maxX || ny < this.xray.minY || ny > this.xray.maxY || nz < this.xray.minZ || nz > this.xray.maxZ) return null;
          const nb = posLookup.get(posKey(nx, ny, nz));
          if (!nb) return null;
          const ncat = getCatalogEntry(nb.type);
          if (ncat?.shape !== 'stairs') return null;
          return { facing: nb.facing || nb.props?.facing || 'east', half: nb.props?.half || 'bottom' };
        };
        const dv = DIR_VEC[facing];
        const lDir = leftOf[facing];
        const rDir = rightOf[facing];
        const lv = DIR_VEC[lDir];
        const rv = DIR_VEC[rDir];
        const behind = getStairAt(bx + dv[0], by, bz + dv[2]);
        if (behind && behind.half === half) {
          if (behind.facing === lDir) {
            const sideR = getStairAt(bx + rv[0], by, bz + rv[2]);
            if (!sideR || sideR.facing !== facing || sideR.half !== half) sShape = 'outer_left';
          } else if (behind.facing === rDir) {
            const sideL = getStairAt(bx + lv[0], by, bz + lv[2]);
            if (!sideL || sideL.facing !== facing || sideL.half !== half) sShape = 'outer_right';
          }
        }
        if (sShape === 'straight') {
          const front = getStairAt(bx - dv[0], by, bz - dv[2]);
          if (front && front.half === half) {
            if (front.facing === lDir) {
              const sideL = getStairAt(bx + lv[0], by, bz + lv[2]);
              if (!sideL || sideL.facing !== facing || sideL.half !== half) sShape = 'inner_left';
            } else if (front.facing === rDir) {
              const sideR = getStairAt(bx + rv[0], by, bz + rv[2]);
              if (!sideR || sideR.facing !== facing || sideR.half !== half) sShape = 'inner_right';
            }
          }
        }
      }
      const by0 = isTop ? 8 : 0, by1 = isTop ? 16 : 8;
      const sy0 = isTop ? 0 : 8, sy1 = isTop ? 8 : 16;
      const boxes = [{ from: [0, by0, 0], to: [16, by1, 16], faces: sFaces }];
      const pickBoxes = [[0, by0 / 16, 0, 1, by1 / 16, 1]];
      if (sShape === 'outer_left') {
        boxes.push({ from: [8, sy0, 0], to: [16, sy1, 8], faces: sFaces });
        pickBoxes.push(rotateLocalBoxY([8, sy0, 0], [16, sy1, 8], rotY));
      } else if (sShape === 'outer_right') {
        boxes.push({ from: [8, sy0, 8], to: [16, sy1, 16], faces: sFaces });
        pickBoxes.push(rotateLocalBoxY([8, sy0, 8], [16, sy1, 16], rotY));
      } else if (sShape === 'inner_left') {
        boxes.push({ from: [8, sy0, 0], to: [16, sy1, 16], faces: sFaces });
        boxes.push({ from: [0, sy0, 0], to: [8, sy1, 8], faces: sFaces });
        pickBoxes.push(rotateLocalBoxY([8, sy0, 0], [16, sy1, 16], rotY));
        pickBoxes.push(rotateLocalBoxY([0, sy0, 0], [8, sy1, 8], rotY));
      } else if (sShape === 'inner_right') {
        boxes.push({ from: [8, sy0, 0], to: [16, sy1, 16], faces: sFaces });
        boxes.push({ from: [0, sy0, 8], to: [8, sy1, 16], faces: sFaces });
        pickBoxes.push(rotateLocalBoxY([8, sy0, 0], [16, sy1, 16], rotY));
        pickBoxes.push(rotateLocalBoxY([0, sy0, 8], [8, sy1, 16], rotY));
      } else {
        boxes.push({ from: [8, sy0, 0], to: [16, sy1, 16], faces: sFaces });
        pickBoxes.push(rotateLocalBoxY([8, sy0, 0], [16, sy1, 16], rotY));
      }
      entry.pickBoxes = pickBoxes;
      return { boxes, rotY };
    }

    if (spec.kind === 'pane') {
      const { faces, topTex, props } = spec;
      const paneConn = (dirName, dx, dz) => {
        if (props[dirName] === 'true') return true;
        if (props[dirName] === 'false') return false;
        const nb = posLookup.get(posKey(bx + dx, by, bz + dz));
        return !!(nb && (getCatalogEntry(nb.type)?.shape === 'pane' || this._isSolidAt(bx + dx, by, bz + dz)));
      };
      const cE = paneConn('east', 1, 0);
      const cW = paneConn('west', -1, 0);
      const cS = paneConn('south', 0, 1);
      const cN = paneConn('north', 0, -1);
      const makePaneFaces = (omit) => {
        const pf = {
          east: { tex: faces[0] }, west: { tex: faces[1] },
          up: { tex: topTex }, down: { tex: topTex },
          south: { tex: faces[4] }, north: { tex: faces[5] },
        };
        for (let i = 0; i < omit.length; i++) delete pf[omit[i]];
        return pf;
      };
      const centerOmit = [];
      if (cE) centerOmit.push('east');
      if (cW) centerOmit.push('west');
      if (cS) centerOmit.push('south');
      if (cN) centerOmit.push('north');
      const boxes = [{ from: [7, 0, 7], to: [9, 16, 9], faces: makePaneFaces(centerOmit) }];
      if (cE) boxes.push({ from: [9, 0, 7], to: [16, 16, 9], faces: makePaneFaces(['west']) });
      if (cW) boxes.push({ from: [0, 0, 7], to: [7, 16, 9], faces: makePaneFaces(['east']) });
      if (cS) boxes.push({ from: [7, 0, 9], to: [9, 16, 16], faces: makePaneFaces(['north']) });
      if (cN) boxes.push({ from: [7, 0, 0], to: [9, 16, 7], faces: makePaneFaces(['south']) });
      const pickBoxes = [];
      pickBoxes.push([cW ? 0 : 7 / 16, 0, 7 / 16, cE ? 1 : 9 / 16, 1, 9 / 16]);
      if (cN || cS) pickBoxes.push([7 / 16, 0, cN ? 0 : 7 / 16, 9 / 16, 1, cS ? 1 : 9 / 16]);
      entry.pickBoxes = pickBoxes;
      return { boxes, rotY: 0 };
    }

    if (spec.kind === 'vine') {
      const { props, facing } = spec;
      const boxes = [];
      const pickBoxes = [];
      if (props.south === 'true') { boxes.push({ from: [0, 0, 15.2], to: [16, 16, 15.2], faces: { north: { tex: 'vine', uv: [0, 0, 16, 16] } } }); pickBoxes.push([0, 0, 14 / 16, 1, 1, 1]); }
      if (props.north === 'true') { boxes.push({ from: [0, 0, 0.8], to: [16, 16, 0.8], faces: { south: { tex: 'vine', uv: [0, 0, 16, 16] } } }); pickBoxes.push([0, 0, 0, 1, 1, 2 / 16]); }
      if (props.east === 'true') { boxes.push({ from: [15.2, 0, 0], to: [15.2, 16, 16], faces: { west: { tex: 'vine', uv: [0, 0, 16, 16] } } }); pickBoxes.push([14 / 16, 0, 0, 1, 1, 1]); }
      if (props.west === 'true') { boxes.push({ from: [0.8, 0, 0], to: [0.8, 16, 16], faces: { east: { tex: 'vine', uv: [0, 0, 16, 16] } } }); pickBoxes.push([0, 0, 0, 2 / 16, 1, 1]); }
      if (props.up === 'true') { boxes.push({ from: [0, 15.2, 0], to: [16, 15.2, 16], faces: { down: { tex: 'vine', uv: [0, 0, 16, 16] } } }); pickBoxes.push([0, 14 / 16, 0, 1, 1, 1]); }
      let rotY = 0;
      if (!boxes.length) {
        let f = facing;
        if (!f) {
          if (this._isSolidAt(bx, by, bz + 1)) f = 'north';
          else if (this._isSolidAt(bx, by, bz - 1)) f = 'south';
          else if (this._isSolidAt(bx + 1, by, bz)) f = 'west';
          else if (this._isSolidAt(bx - 1, by, bz)) f = 'east';
          else f = 'north';
        }
        rotY = FACING_NORTH_YAW[f] ?? 0;
        boxes.push({ from: [0, 0, 15.2], to: [16, 16, 15.2], faces: { north: { tex: 'vine', uv: [0, 0, 16, 16] } } });
        pickBoxes.push(rotateLocalBoxY([0, 0, 14], [16, 16, 16], rotY));
      }
      entry.pickBoxes = pickBoxes;
      return { boxes, rotY };
    }

    if (spec.kind === 'fence') {
      const { faces, props } = spec;
      const fFaces = {
        east: { tex: faces[0] }, west: { tex: faces[1] },
        up: { tex: faces[2] }, down: { tex: faces[3] },
        south: { tex: faces[4] }, north: { tex: faces[5] },
      };
      const fenceConn = (dirName, dx, dz) => {
        if (props[dirName] === 'true') return true;
        if (props[dirName] === 'false') return false;
        const nb = posLookup.get(posKey(bx + dx, by, bz + dz));
        if (!nb) return false;
        const ncat = getCatalogEntry(nb.type);
        return ncat?.shape === 'fence' || ncat?.shape === 'gate' || nb.type === 'oak_fence_gate' || nb.type.endsWith('_fence_gate') || this._isSolidAt(bx + dx, by, bz + dz);
      };
      const cE = fenceConn('east', 1, 0);
      const cW = fenceConn('west', -1, 0);
      const cS = fenceConn('south', 0, 1);
      const cN = fenceConn('north', 0, -1);
      const boxes = [{ from: [6, 0, 6], to: [10, 16, 10], faces: fFaces }];
      const addBar = (from, to, omit) => {
        const bf = { ...fFaces };
        delete bf[omit];
        boxes.push({ from, to, faces: bf });
      };
      if (cE) { addBar([10, 6, 7], [16, 9, 9], 'west'); addBar([10, 12, 7], [16, 15, 9], 'west'); }
      if (cW) { addBar([0, 6, 7], [6, 9, 9], 'east'); addBar([0, 12, 7], [6, 15, 9], 'east'); }
      if (cS) { addBar([7, 6, 10], [9, 9, 16], 'north'); addBar([7, 12, 10], [9, 15, 16], 'north'); }
      if (cN) { addBar([7, 6, 0], [9, 9, 6], 'south'); addBar([7, 12, 0], [9, 15, 6], 'south'); }
      const pickBoxes = [[cW ? 0 : 6 / 16, 0, 6 / 16, cE ? 1 : 10 / 16, 1, 10 / 16]];
      if (cN || cS) pickBoxes.push([6 / 16, 0, cN ? 0 : 6 / 16, 10 / 16, 1, cS ? 1 : 10 / 16]);
      entry.pickBoxes = pickBoxes;
      return { boxes, rotX: 0, rotY: 0, rotZ: 0 };
    }

    if (spec.kind === 'wall') {
      const { faces, props } = spec;
      const wFaces = {
        east: { tex: faces[0] }, west: { tex: faces[1] },
        up: { tex: faces[2] }, down: { tex: faces[3] },
        south: { tex: faces[4] }, north: { tex: faces[5] },
      };
      const aboveNb = posLookup.get(posKey(bx, by + 1, bz));
      const aboveWallOrSolid = !!(aboveNb && (getCatalogEntry(aboveNb.type)?.shape === 'wall' || this._isSolidAt(bx, by + 1, bz)));
      const wallConn = (dirName, dx, dz) => {
        if (props[dirName] === 'none') return null;
        if (props[dirName] === 'tall') return 'tall';
        if (props[dirName] === 'low') return 'low';
        const nb = posLookup.get(posKey(bx + dx, by, bz + dz));
        if (nb && (getCatalogEntry(nb.type)?.shape === 'wall' || getCatalogEntry(nb.type)?.shape === 'gate' || nb.type === 'oak_fence_gate' || nb.type.endsWith('_fence_gate') || this._isSolidAt(bx + dx, by, bz + dz))) {
          return aboveWallOrSolid ? 'tall' : 'low';
        }
        return null;
      };
      const connE = wallConn('east', 1, 0);
      const connW = wallConn('west', -1, 0);
      const connS = wallConn('south', 0, 1);
      const connN = wallConn('north', 0, -1);
      const straightEW = !!connE && !!connW && !connN && !connS;
      const straightNS = !!connN && !!connS && !connE && !connW;
      const hidePost = props.up === 'false' || (props.up !== 'true' && (straightEW || straightNS) && !aboveNb);
      if (hidePost) {
        const isTall = straightEW ? (connE === 'tall' && connW === 'tall') : (connN === 'tall' && connS === 'tall');
        const hPx = isTall ? 16 : 14;
        const boxes = straightEW
          ? [{ from: [0, 0, 5], to: [16, hPx, 11], faces: wFaces }]
          : [{ from: [5, 0, 0], to: [11, hPx, 16], faces: wFaces }];
        entry.pickBoxes = straightEW ? [[0, 0, 5 / 16, 1, hPx / 16, 11 / 16]] : [[5 / 16, 0, 0, 11 / 16, hPx / 16, 1]];
        return { boxes, rotX: 0, rotY: 0, rotZ: 0 };
      }
      const boxes = [{ from: [4, 0, 4], to: [12, 16, 12], faces: wFaces }];
      if (connE) boxes.push({ from: [12, 0, 5], to: [16, connE === 'tall' ? 16 : 14, 11], faces: wFaces });
      if (connW) boxes.push({ from: [0, 0, 5], to: [4, connW === 'tall' ? 16 : 14, 11], faces: wFaces });
      if (connS) boxes.push({ from: [5, 0, 12], to: [11, connS === 'tall' ? 16 : 14, 16], faces: wFaces });
      if (connN) boxes.push({ from: [5, 0, 0], to: [11, connN === 'tall' ? 16 : 14, 4], faces: wFaces });
      const pickBoxes = [[connW ? 0 : 4 / 16, 0, 4 / 16, connE ? 1 : 12 / 16, 1, 12 / 16]];
      if (connN || connS) pickBoxes.push([4 / 16, 0, connN ? 0 : 4 / 16, 12 / 16, 1, connS ? 1 : 12 / 16]);
      entry.pickBoxes = pickBoxes;
      return { boxes, rotX: 0, rotY: 0, rotZ: 0 };
    }

    if (spec.kind === 'chest') {
      const { effectiveCk, cf, rotY, explicitChestType } = spec;
      const pfx = effectiveCk === 'ender_chest'
        ? 'ender_chest'
        : (effectiveCk === 'trapped_chest' ? 'trapped_chest' : (effectiveCk === 'copper_chest' ? 'copper_chest' : 'chest'));
      let chestType = explicitChestType || 'single';
      if (effectiveCk !== 'ender_chest' && chestType === 'single' && posLookup) {
        const cwMap = { north: [1, 0], south: [-1, 0], east: [0, 1], west: [0, -1] };
        const [cdx, cdz] = cwMap[cf] || [-1, 0];
        const isMatch = (nx, nz) => {
          const nb = posLookup.get(posKey(nx, by, nz));
          if (!nb) return false;
          const rawNck = nb.type === 'container' ? (nb.kind || 'barrel') : nb.type;
          const nck = (rawNck === 'chest' && getMcId(nb) === 'trapped_chest') ? 'trapped_chest' : rawNck;
          if (nck !== effectiveCk) return false;
          return (nb.facing || nb.props?.facing || 'south') === cf;
        };
        if (isMatch(bx + cdx, bz + cdz)) chestType = 'left';
        else if (isMatch(bx - cdx, bz - cdz)) chestType = 'right';
      }
      const x0 = chestType === 'right' ? 0 : 1;
      const x1 = chestType === 'left' ? 16 : 15;
      const isDblLeft = chestType === 'left';
      const isDblRight = chestType === 'right';
      const bodyFaces = {
        north: { tex: isDblLeft ? `${pfx}_front_open_left` : (isDblRight ? `${pfx}_front_open_right` : `${pfx}_front`), uv: [0, 0, 16, 16] },
        south: { tex: isDblLeft ? `${pfx}_side_open_right` : (isDblRight ? `${pfx}_side_open_left` : `${pfx}_side`), uv: [0, 0, 16, 16] },
        east:  { tex: `${pfx}_side`, uv: [0, 0, 16, 16] },
        west:  { tex: `${pfx}_side`, uv: [0, 0, 16, 16] },
        up:    { tex: isDblLeft ? `${pfx}_top_open_right` : (isDblRight ? `${pfx}_top_open_left` : `${pfx}_top`), uv: [0, 0, 16, 16] },
        down:  { tex: isDblLeft ? `${pfx}_bottom_open_right` : (isDblRight ? `${pfx}_bottom_open_left` : `${pfx}_bottom`), uv: [0, 0, 16, 16] },
      };
      if (isDblLeft) delete bodyFaces.east;
      if (isDblRight) delete bodyFaces.west;
      const lx0 = isDblLeft ? 15 : (isDblRight ? 0 : 7);
      const lx1 = isDblLeft ? 16 : (isDblRight ? 1 : 9);
      const latchFaces = {
        north: { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
        east:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
        west:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
        up:    { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
        down:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
      };
      if (isDblLeft) delete latchFaces.east;
      if (isDblRight) delete latchFaces.west;
      entry.pickBoxes = [rotateLocalBoxY([x0, 0, 1], [x1, 14, 15], rotY)];
      return {
        boxes: [
          { from: [x0, 0, 1], to: [x1, 14, 15], faces: bodyFaces },
          { from: [lx0, 7, 0], to: [lx1, 11, 1], faces: latchFaces },
        ],
        rotX: 0, rotY, rotZ: 0,
      };
    }

    if (spec.kind === 'pale_moss') {
      const below = posLookup ? posLookup.get(posKey(bx, by - 1, bz)) : null;
      const isTip = spec.explicitTip || !below || below.type !== 'pale_hanging_moss';
      const mossTex = isTip ? 'pale_hanging_moss_tip' : 'pale_hanging_moss';
      return {
        boxes: [
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: mossTex, uv: [0, 0, 16, 16] } } },
          { from: [0, 0, 8], to: [16, 16, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 8, 8] }, faces: { north: { tex: mossTex, uv: [0, 0, 16, 16] } } },
        ],
        rotX: 0, rotY: 0, rotZ: 0,
      };
    }

    if (spec.kind === 'chorus_plant') {
      const props = spec.props || {};
      const chConn = (dirName, dx, dy, dz) => {
        if (props[dirName] === 'true') return true;
        if (props[dirName] === 'false') return false;
        const nb = posLookup ? posLookup.get(posKey(bx + dx, by + dy, bz + dz)) : null;
        if (!nb) return false;
        const nt = getMcId(nb) || nb.type;
        return nt === 'chorus_plant' || nt === 'chorus_flower' || (dirName === 'down' && nt === 'end_stone');
      };
      const cU = chConn('up', 0, 1, 0);
      const cD = chConn('down', 0, -1, 0);
      const cN = chConn('north', 0, 0, -1);
      const cS = chConn('south', 0, 0, 1);
      const cE = chConn('east', 1, 0, 0);
      const cW = chConn('west', -1, 0, 0);
      const makeCf = (omit) => {
        const cf = {
          up: { tex: 'chorus_plant' }, down: { tex: 'chorus_plant' },
          north: { tex: 'chorus_plant' }, south: { tex: 'chorus_plant' },
          east: { tex: 'chorus_plant' }, west: { tex: 'chorus_plant' },
        };
        for (let i = 0; i < omit.length; i++) delete cf[omit[i]];
        return cf;
      };
      const centerOmit = [];
      if (cU) centerOmit.push('up');
      if (cD) centerOmit.push('down');
      if (cN) centerOmit.push('north');
      if (cS) centerOmit.push('south');
      if (cE) centerOmit.push('east');
      if (cW) centerOmit.push('west');
      const boxes = [{ from: [4, 4, 4], to: [12, 12, 12], faces: makeCf(centerOmit) }];
      if (cU) boxes.push({ from: [4, 12, 4], to: [12, 16, 12], faces: makeCf(['down']) });
      if (cD) boxes.push({ from: [4, 0, 4],  to: [12, 4, 12],  faces: makeCf(['up']) });
      if (cN) boxes.push({ from: [4, 4, 0],  to: [12, 12, 4],  faces: makeCf(['south']) });
      if (cS) boxes.push({ from: [4, 4, 12], to: [12, 12, 16], faces: makeCf(['north']) });
      if (cE) boxes.push({ from: [12, 4, 4], to: [16, 12, 12], faces: makeCf(['west']) });
      if (cW) boxes.push({ from: [0, 4, 4],  to: [4, 12, 12],  faces: makeCf(['east']) });
      entry.pickBoxes = [[cW ? 0 : 4 / 16, cD ? 0 : 4 / 16, cN ? 0 : 4 / 16, cE ? 1 : 12 / 16, cU ? 1 : 12 / 16, cS ? 1 : 12 / 16]];
      return { boxes, rotX: 0, rotY: 0, rotZ: 0 };
    }

    return { boxes: spec.boxes || [], rotX: spec.rotX || 0, rotY: spec.rotY || 0, rotZ: spec.rotZ || 0 };
  }

  _flushDirtyChunks() {
    if (!this._dirtyChunks.size) return false;
    let flushed = false;
    const su = [-1, 1, 1, -1];
    const sv = [-1, -1, 1, 1];
    const cornerUV = [[0, 0], [1, 0], [1, 1], [0, 1]];
    const wnArr = [0, 0, 0];
    const wuArr = [0, 0, 0];
    const wvArr = [0, 0, 0];
    const cornerPos = [[0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]];
    const cornerAO = [0, 0, 0, 0];
    const ATLAS_EPS = 0.0004;
    const tmpEmCol = new THREE.Color();
    const tmpTintCol = new THREE.Color();

    const getBucket = (buckets, pass, texKey, emHex, emInt, opKey, doubleSide, castShadow) => {
      const emIntKey = Math.round(emInt * 1000);
      // W16-GL1: Unify Pass 2 cutout FrontSide & DoubleSide into 1 DoubleSide cutout draw call per chunk!
      const effDoubleSide = pass === 2 ? true : !!doubleSide;
      const tile = this.chunkAtlas ? this.chunkAtlas.getTile(texKey) : null;
      // W18-GL3: Unify emissive & non-emissive Pass 1 / Pass 2 chunkAtlas buckets via per-vertex `aEmissive`!
      const useVEm = !!(tile && (pass === 1 || pass === 2));
      const bKey = useVEm
        ? `A|${pass}|VEM|${opKey}|${effDoubleSide ? 1 : 0}`
        : (tile
          ? `A|${pass}|${emHex}|${emIntKey}|${opKey}|${effDoubleSide ? 1 : 0}`
          : `T|${pass}|${texKey}|${emHex}|${emIntKey}|${opKey}|${effDoubleSide ? 1 : 0}`);
      let bkt = buckets.get(bKey);
      if (!bkt) {
        bkt = {
          pass,
          useAtlas: !!tile,
          useVertexEmissive: useVEm,
          texKey: tile ? null : texKey,
          emHex: useVEm ? 0 : emHex,
          emInt: useVEm ? 0 : emInt,
          opKey,
          doubleSide: effDoubleSide,
          castShadow: !!castShadow,
          pos: [], norm: [], uv: [], col: [],
          em: useVEm ? [] : null,
        };
        buckets.set(bKey, bkt);
      } else if (castShadow) {
        bkt.castShadow = true;
      }
      return { bkt, tile };
    };

    const emitMojangBox = (buckets, bx, by, bz, box, blockRotX, blockRotY, blockRotZ, pass, opKey, emHex, emInt, doubleSide, castShadow) => {
      const [x1, y1, z1] = box.from;
      const [x2, y2, z2] = box.to;
      const cx = (x1 + x2) / 32 - 0.5;
      const cy = (y1 + y2) / 32 - 0.5;
      const cz = (z1 + z2) / 32 - 0.5;
      const hx = (x2 - x1) / 32;
      const hy = (y2 - y1) / 32;
      const hz = (z2 - z1) / 32;

      const boxPass = box.pass !== undefined ? box.pass : pass;
      const boxEmHex = box.emHex !== undefined ? box.emHex : emHex;
      const boxEmInt = box.emInt !== undefined ? box.emInt : emInt;
      const boxDouble = box.doubleSide !== undefined ? box.doubleSide : doubleSide;
      const boxCast = box.castShadow !== undefined ? box.castShadow : castShadow;
      let tr = 1, tg = 1, tb = 1;
      if (box.tint !== undefined && box.tint !== null) {
        tmpTintCol.setHex(box.tint);
        tr = tmpTintCol.r; tg = tmpTintCol.g; tb = tmpTintCol.b;
      }

      const elemRot = box.elemRot || null;
      let hasElemRot = false;
      if (elemRot && elemRot.angle) {
        hasElemRot = true;
        const rad = (elemRot.angle * Math.PI) / 180;
        if (elemRot.axis === 'x') _mcAxis.set(1, 0, 0);
        else if (elemRot.axis === 'z') _mcAxis.set(0, 0, 1);
        else _mcAxis.set(0, 1, 0);
        _mcRotMat.makeRotationAxis(_mcAxis, rad);
        const o = elemRot.origin || [8, 8, 8];
        _mcOrigin.set(o[0] / 16 - 0.5, o[1] / 16 - 0.5, o[2] / 16 - 0.5);
      }
      const hasXZRot = blockRotX !== 0 || blockRotZ !== 0;
      const hasYOnlyRot = !hasXZRot && blockRotY !== 0;
      if (hasXZRot) {
        _aoEuler.set(blockRotX, blockRotY, blockRotZ, 'XYZ');
        _aoQuat.setFromEuler(_aoEuler);
      }
      const cosY = hasYOnlyRot ? Math.cos(blockRotY) : 1;
      const sinY = hasYOnlyRot ? Math.sin(blockRotY) : 0;
      const wxOff = bx + 0.5, wyOff = by + 0.5, wzOff = bz + 0.5;

      for (const [faceName, def] of Object.entries(box.faces || {})) {
        if (!def || !def.tex) continue;
        const f = FACE_BY_NAME[faceName];
        if (!f) continue;

        const uv = def.uv || defaultMcFaceUV(faceName, box.from, box.to);
        const steps = ((((def.rot || 0) / 90) | 0) % 4 + 4) % 4;
        const [u1, v1, u2, v2] = uv;
        const baseUV = [
          [u1 / 16, 1 - v2 / 16],
          [u2 / 16, 1 - v2 / 16],
          [u2 / 16, 1 - v1 / 16],
          [u1 / 16, 1 - v1 / 16],
        ];

        _mcTmpN.set(f.n[0], f.n[1], f.n[2]);
        if (hasElemRot) _mcTmpN.transformDirection(_mcRotMat);
        if (hasXZRot) {
          _mcTmpN.applyQuaternion(_aoQuat);
        } else if (hasYOnlyRot) {
          const nx0 = _mcTmpN.x, nz0 = _mcTmpN.z;
          _mcTmpN.x = nx0 * cosY + nz0 * sinY;
          _mcTmpN.z = -nx0 * sinY + nz0 * cosY;
        }
        const shade = worldNormalShade([Math.round(_mcTmpN.x), Math.round(_mcTmpN.y), Math.round(_mcTmpN.z)]);

        for (let c = 0; c < 4; c++) {
          const pu = su[c];
          const pv = sv[c];
          _mcTmpP.set(
            cx + f.n[0] * hx + pu * f.u[0] * hx + pv * f.v[0] * hx,
            cy + f.n[1] * hy + pu * f.u[1] * hy + pv * f.v[1] * hy,
            cz + f.n[2] * hz + pu * f.u[2] * hz + pv * f.v[2] * hz,
          );
          if (hasElemRot) _mcTmpP.sub(_mcOrigin).applyMatrix4(_mcRotMat).add(_mcOrigin);
          if (hasXZRot) {
            _mcTmpP.applyQuaternion(_aoQuat);
          } else if (hasYOnlyRot) {
            const px0 = _mcTmpP.x, pz0 = _mcTmpP.z;
            _mcTmpP.x = px0 * cosY + pz0 * sinY;
            _mcTmpP.z = -px0 * sinY + pz0 * cosY;
          }
          cornerPos[c][0] = wxOff + _mcTmpP.x;
          cornerPos[c][1] = wyOff + _mcTmpP.y;
          cornerPos[c][2] = wzOff + _mcTmpP.z;
        }

        const fPass = def.pass !== undefined ? def.pass : boxPass;
        const fEmHex = def.emHex !== undefined ? def.emHex : boxEmHex;
        const fEmInt = def.emInt !== undefined ? def.emInt : boxEmInt;
        const fDouble = def.doubleSide !== undefined ? def.doubleSide : boxDouble;
        const { bkt, tile } = getBucket(buckets, fPass, def.tex, fEmHex, fEmInt, opKey, fDouble, boxCast);
        let er = 0, eg = 0, eb = 0;
        if (bkt.useVertexEmissive && fEmHex && fEmInt > 0) {
          tmpEmCol.setHex(fEmHex);
          er = tmpEmCol.r * fEmInt; eg = tmpEmCol.g * fEmInt; eb = tmpEmCol.b * fEmInt;
        }
        const cr = shade * tr, cg = shade * tg, cb = shade * tb;
        for (const idx of [0, 1, 2, 0, 2, 3]) {
          const cp = cornerPos[idx];
          bkt.pos.push(cp[0], cp[1], cp[2]);
          bkt.norm.push(_mcTmpN.x, _mcTmpN.y, _mcTmpN.z);
          const buv = baseUV[(idx + steps) & 3];
          if (tile) {
            const mu = Math.max(tile.u0 + ATLAS_EPS, Math.min(tile.u1 - ATLAS_EPS, tile.u0 + buv[0] * tile.span));
            const mv = Math.max(tile.v0 + ATLAS_EPS, Math.min(tile.v1 - ATLAS_EPS, tile.v0 + buv[1] * tile.span));
            bkt.uv.push(mu, mv);
          } else {
            bkt.uv.push(buv[0], buv[1]);
          }
          bkt.col.push(cr, cg, cb);
          if (bkt.em) bkt.em.push(er, eg, eb);
        }
      }
    };

    for (const ck of this._dirtyChunks) {
      const chunk = this._chunks.get(ck);
      if (!chunk) continue;
      if (!chunk.keys.size) {
        if (chunk.group) {
          this.worldGroup.remove(chunk.group);
          this._disposeObject(chunk.group);
          chunk.group = null;
        }
        this._chunks.delete(ck);
        flushed = true;
        continue;
      }

      const dirtyMask = chunk.group ? (chunk.dirtyPasses || 14) : 14;
      chunk.dirtyPasses = 0;

      // Pass-selective chunk rebuild: dispose ONLY meshes belonging to dirty passes!
      if (!chunk.group) {
        const grp = new THREE.Group();
        grp.userData.isStaticChunk = true;
        chunk.group = grp;
        chunk.passMeshes = { 1: [], 2: [], 3: [] };
        this.worldGroup.add(grp);
      } else {
        if (!chunk.passMeshes) chunk.passMeshes = { 1: [], 2: [], 3: [] };
        for (const pNum of [1, 2, 3]) {
          if ((dirtyMask & (1 << pNum)) === 0) continue;
          const oldList = chunk.passMeshes[pNum];
          for (let mi = 0; mi < oldList.length; mi++) {
            chunk.group.remove(oldList[mi]);
            this._disposeObject(oldList[mi]);
          }
          oldList.length = 0;
        }
      }

      const buckets = new Map();
      for (const key of chunk.keys) {
        const entry = this._blockMeshes.get(key);
        if (!entry || !entry.batched || !entry.staticSpec) continue;
        const spec = entry.staticSpec;
        if ((this._specPassMask(spec) & dirtyMask) === 0) continue;
        const bx = entry.x, by = entry.y, bz = entry.z;

        if (spec.animTex) {
          this._animatedChunkTiles.add(spec.animTex);
        }

        // W16-GL1: Chunk-Batched 4-Corner Averaged Sloped Fluids (`water` Pass 3 DoubleSide, `lava` Pass 1 FrontSide)!
        if (spec.kind === 'fluid') {
          if ((dirtyMask & (1 << spec.pass)) === 0) continue;
          const isLava = !!spec.isLava;
          const b = entry.block;
          const props = b.props || {};
          const lvl = Math.max(0, Math.min(15, Number(b.level ?? props.level ?? 0)));
          const posLookup = this._posLookup;
          const getSameFluidAt = (x, y, z) => {
            if (!posLookup || y < this.xray.minY || y > this.xray.maxY) return null;
            const nb = posLookup.get(posKey(x, y, z));
            if (!nb) return null;
            const match = isLava
              ? nb.type === 'lava'
              : (nb.type === 'water' || nb.type === 'bubble_column' || nb.waterlogged === true || nb.props?.waterlogged === 'true');
            return match ? nb : null;
          };
          const cellFluidHeight = (nb) => {
            if (!nb) return 0;
            if (nb.type === 'bubble_column') return 1.0;
            if (nb.type !== 'water' && nb.type !== 'lava') return 8 / 9;
            const nl = Math.max(0, Math.min(15, Number(nb.level ?? nb.props?.level ?? 0)));
            if (nl >= 8) return 1.0;
            return Math.max(1 / 9, (8 - nl) / 9);
          };
          const isBubble = !!spec.isBubble;
          const aboveSame = !!getSameFluidAt(bx, by + 1, bz);
          const isFullCol = isBubble || aboveSame || lvl >= 8;
          const cornerHeight = (cx, cz) => {
            let sum = 0, weight = 0;
            for (let dx = -1; dx <= 0; dx++) {
              for (let dz = -1; dz <= 0; dz++) {
                const nx = cx + dx, nz = cz + dz;
                if (getSameFluidAt(nx, by + 1, nz)) return 1.0;
                const nb = getSameFluidAt(nx, by, nz);
                if (nb) {
                  const nh = cellFluidHeight(nb);
                  if (nh >= 0.88) { sum += nh * 10; weight += 10; }
                  else { sum += nh; weight += 1; }
                } else if (!this._isSolidAt(nx, by, nz)) {
                  weight += 1;
                }
              }
            }
            return weight > 0 ? Math.max(0.08, Math.min(1.0, sum / weight)) : cellFluidHeight(b);
          };
          const hNW = isFullCol ? 1.0 : cornerHeight(bx, bz);
          const hNE = isFullCol ? 1.0 : cornerHeight(bx + 1, bz);
          const hSW = isFullCol ? 1.0 : cornerHeight(bx, bz + 1);
          const hSE = isFullCol ? 1.0 : cornerHeight(bx + 1, bz + 1);
          entry.pickBoxes = [[0, 0, 0, 1, Math.max(0.15, hNW, hNE, hSW, hSE), 1]];

          const { bkt, tile } = getBucket(buckets, spec.pass, spec.animTex, spec.emHex, spec.emInt, spec.opKey, spec.doubleSide, false);
          let flEr = 0, flEg = 0, flEb = 0;
          if (bkt.useVertexEmissive && spec.emHex && spec.emInt > 0) {
            tmpEmCol.setHex(spec.emHex);
            flEr = tmpEmCol.r * spec.emInt; flEg = tmpEmCol.g * spec.emInt; flEb = tmpEmCol.b * spec.emInt;
          }
          const pushFluidQuad = (p0, p1, p2, p3, nx, ny, nz, u0, v0, u1, v1, shade) => {
            const pts = [p0, p1, p2, p0, p2, p3];
            const tcs = [[u0, v0], [u1, v0], [u1, v1], [u0, v0], [u1, v1], [u0, v1]];
            for (let i = 0; i < 6; i++) {
              bkt.pos.push(bx + 0.5 + pts[i][0], by + 0.5 + pts[i][1], bz + 0.5 + pts[i][2]);
              bkt.norm.push(nx, ny, nz);
              const u = tcs[i][0], v = tcs[i][1];
              if (tile) {
                bkt.uv.push(
                  Math.max(tile.u0 + ATLAS_EPS, Math.min(tile.u1 - ATLAS_EPS, tile.u0 + u * tile.span)),
                  Math.max(tile.v0 + ATLAS_EPS, Math.min(tile.v1 - ATLAS_EPS, tile.v0 + v * tile.span)),
                );
              } else {
                bkt.uv.push(u, v);
              }
              bkt.col.push(shade, shade, shade);
              if (bkt.em) bkt.em.push(flEr, flEg, flEb);
            }
          };

          const y0 = -0.5;
          const yNW = hNW - 0.5, yNE = hNE - 0.5, ySW = hSW - 0.5, ySE = hSE - 0.5;
          if (!aboveSame && !(isFullCol && this._isFullOpaqueAt(bx, by + 1, bz))) {
            const e1x = 1, e1y = yNE - yNW, e1z = 0;
            const e2x = 0, e2y = ySW - yNW, e2z = 1;
            let nnx = e2y * e1z - e2z * e1y;
            let nny = e2z * e1x - e2x * e1z;
            let nnz = e2x * e1y - e2y * e1x;
            const nLen = Math.hypot(nnx, nny, nnz) || 1;
            nnx /= nLen; nny /= nLen; nnz /= nLen;
            pushFluidQuad([-0.5, yNW, -0.5], [-0.5, ySW, 0.5], [0.5, ySE, 0.5], [0.5, yNE, -0.5], nnx, nny, nnz, 0, 0, 1, 1, 1.0);
          }
          if (!getSameFluidAt(bx, by - 1, bz) && !this._isFullOpaqueAt(bx, by - 1, bz)) {
            pushFluidQuad([-0.5, y0, 0.5], [-0.5, y0, -0.5], [0.5, y0, -0.5], [0.5, y0, 0.5], 0, -1, 0, 0, 0, 1, 1, 0.78);
          }
          const sideSpecs = [
            [0, -1,  0.5, -0.5, hNE, -0.5, -0.5, hNW,  0, -1, 0.92],
            [0,  1, -0.5,  0.5, hSW,  0.5,  0.5, hSE,  0,  1, 0.92],
            [1,  0,  0.5,  0.5, hSE,  0.5, -0.5, hNE,  1,  0, 0.86],
            [-1, 0, -0.5, -0.5, hNW, -0.5,  0.5, hSW, -1,  0, 0.86],
          ];
          for (let si = 0; si < 4; si++) {
            const [sdx, sdz, xA, zA, hA, xB, zB, hB, snx, snz, shade] = sideSpecs[si];
            const nx = bx + sdx, nz = bz + sdz;
            if (this._isFullOpaqueAt(nx, by, nz)) continue;
            const nb = getSameFluidAt(nx, by, nz);
            let yBot = 0;
            if (nb) {
              const nbFull = !!getSameFluidAt(nx, by + 1, nz) || nb.type === 'bubble_column' || Number(nb.level ?? nb.props?.level ?? 0) >= 8;
              const nbH = nbFull ? 1.0 : cellFluidHeight(nb);
              if (Math.max(hA, hB) <= nbH + 0.005) continue;
              yBot = Math.min(nbH, Math.min(hA, hB));
            }
            const yb = yBot - 0.5;
            const yTopA = Math.max(yBot, hA) - 0.5;
            const yTopB = Math.max(yBot, hB) - 0.5;
            pushFluidQuad([xA, yb, zA], [xB, yb, zB], [xB, yTopB, zB], [xA, yTopA, zA], snx, 0, snz, 0, 1 - yBot, 1, 1 - Math.max(hA, hB), shade);
          }
          continue;
        }

        if (spec.kind !== 'cube') {
          const resolved = this._resolveDynamicBoxesForSpec(entry);
          const boxes = resolved.boxes;
          const bRotX = resolved.rotX || 0;
          const bRotY = resolved.rotY || 0;
          const bRotZ = resolved.rotZ || 0;
          for (let bi = 0; bi < boxes.length; bi++) {
            const bxPass = boxes[bi].pass !== undefined ? boxes[bi].pass : spec.pass;
            if ((dirtyMask & (1 << bxPass)) === 0) continue;
            emitMojangBox(buckets, bx, by, bz, boxes[bi], bRotX, bRotY, bRotZ, spec.pass, spec.opKey, spec.emHex, spec.emInt, spec.doubleSide, spec.castShadow);
          }
          // W15-GL2: Emit inner Pass 3 translucent water box for waterlogged chunk-batched blocks!
          if (spec.waterlogged && (dirtyMask & (1 << 3)) !== 0) {
            const isWlAt = (wx, wy, wz) => {
              if (wx < this.xray.minX || wx > this.xray.maxX || wy < this.xray.minY || wy > this.xray.maxY || wz < this.xray.minZ || wz > this.xray.maxZ) return false;
              const nb = this._posLookup.get(posKey(wx, wy, wz));
              return !!(nb && (nb.type === 'water' || nb.type === 'bubble_column' || nb.waterlogged === true || nb.props?.waterlogged === 'true'));
            };
            const aboveW = isWlAt(bx, by + 1, bz);
            const wFaces = {};
            if (!aboveW && !this._isFullOpaqueAt(bx, by + 1, bz)) wFaces.up = { tex: 'water' };
            if (!isWlAt(bx, by - 1, bz) && !this._isFullOpaqueAt(bx, by - 1, bz)) wFaces.down = { tex: 'water' };
            if (!isWlAt(bx, by, bz - 1) && !this._isFullOpaqueAt(bx, by, bz - 1)) wFaces.north = { tex: 'water' };
            if (!isWlAt(bx, by, bz + 1) && !this._isFullOpaqueAt(bx, by, bz + 1)) wFaces.south = { tex: 'water' };
            if (!isWlAt(bx + 1, by, bz) && !this._isFullOpaqueAt(bx + 1, by, bz)) wFaces.east = { tex: 'water' };
            if (!isWlAt(bx - 1, by, bz) && !this._isFullOpaqueAt(bx - 1, by, bz)) wFaces.west = { tex: 'water' };
            if (Object.keys(wFaces).length) {
              this._animatedChunkTiles.add('water');
              emitMojangBox(
                buckets, bx, by, bz,
                { from: [0.08, 0.08, 0.08], to: [15.92, aboveW ? 15.92 : 13.92, 15.92], pass: 3, castShadow: false, faces: wFaces },
                0, 0, 0, 3, spec.opKey, 0, 0, false, false,
              );
            }
          }
          continue;
        }

        // Slime / Honey opaque inner core (emitted into Pass 1 when opaque, Pass 3 during X-Ray)
        if (spec.innerCore && (dirtyMask & (1 << spec.innerCore.pass)) !== 0) {
          emitMojangBox(
            buckets, bx, by, bz, spec.innerCore, 0, 0, 0,
            spec.innerCore.pass, spec.opKey, 0, 0, false, false,
          );
        }

        const { faceKeys, faceEmissive, rotX, rotY, rotZ, pass, opKey, emHex, emInt, selfCullId, skipOpaque, useAO, castShadow } = spec;
        if ((dirtyMask & (1 << pass)) === 0) continue;
        const cx = bx + 0.5, cy = by + 0.5, cz = bz + 0.5;
        const hasRot = rotX !== 0 || rotY !== 0 || rotZ !== 0;
        if (hasRot) {
          _aoEuler.set(rotX, rotY, rotZ, 'XYZ');
          _aoQuat.setFromEuler(_aoEuler);
        }

        for (let fi = 0; fi < 6; fi++) {
          const f = CUBE_FACES[fi];
          let wn, wu, wv;
          if (hasRot) {
            _aoVec.set(f.n[0], f.n[1], f.n[2]).applyQuaternion(_aoQuat);
            wnArr[0] = Math.round(_aoVec.x); wnArr[1] = Math.round(_aoVec.y); wnArr[2] = Math.round(_aoVec.z);
            wn = wnArr;
          } else {
            wn = f.n;
          }

          const nx = bx + wn[0], ny = by + wn[1], nz = bz + wn[2];
          if (skipOpaque && this._isFullOpaqueAt(nx, ny, nz)) continue;
          if (selfCullId) {
            const nb = (ny >= this.xray.minY && ny <= this.xray.maxY) ? this._posLookup.get(posKey(nx, ny, nz)) : null;
            if (nb && normSelfCullType(nb.type) === selfCullId && quantizeOpacity(this._effectiveBlockOpacity(nb)) === opKey) {
              continue;
            }
          }

          if (hasRot) {
            _aoVec.set(f.u[0], f.u[1], f.u[2]).applyQuaternion(_aoQuat);
            wuArr[0] = Math.round(_aoVec.x); wuArr[1] = Math.round(_aoVec.y); wuArr[2] = Math.round(_aoVec.z);
            _aoVec.set(f.v[0], f.v[1], f.v[2]).applyQuaternion(_aoQuat);
            wvArr[0] = Math.round(_aoVec.x); wvArr[1] = Math.round(_aoVec.y); wvArr[2] = Math.round(_aoVec.z);
            wu = wuArr;
            wv = wvArr;
          } else {
            wu = f.u;
            wv = f.v;
          }

          const faceShade = worldNormalShade(wn);
          for (let c = 0; c < 4; c++) {
            const pu = su[c];
            const pv = sv[c];
            cornerPos[c][0] = cx + 0.5 * (wn[0] + pu * wu[0] + pv * wv[0]);
            cornerPos[c][1] = cy + 0.5 * (wn[1] + pu * wu[1] + pv * wv[1]);
            cornerPos[c][2] = cz + 0.5 * (wn[2] + pu * wu[2] + pv * wv[2]);

            if (useAO) {
              const s1 = this._isSolidAt(nx + pu * wu[0], ny + pu * wu[1], nz + pu * wu[2]) ? 1 : 0;
              const s2 = this._isSolidAt(nx + pv * wv[0], ny + pv * wv[1], nz + pv * wv[2]) ? 1 : 0;
              const cr = (s1 && s2)
                ? 1
                : (this._isSolidAt(
                    nx + pu * wu[0] + pv * wv[0],
                    ny + pu * wu[1] + pv * wv[1],
                    nz + pu * wu[2] + pv * wv[2]
                  ) ? 1 : 0);
              const occ = (s1 && s2) ? 3 : (s1 + s2 + cr);
              cornerAO[c] = AO_CURVE[occ] * faceShade;
            } else {
              cornerAO[c] = faceShade;
            }
          }

          const texKey = faceKeys[f.matIdx];
          const fe = faceEmissive ? faceEmissive[f.matIdx] : null;
          const fEmHex = fe ? fe.emHex : emHex;
          const fEmInt = fe ? fe.emInt : emInt;
          const { bkt, tile } = getBucket(buckets, pass, texKey, fEmHex, fEmInt, opKey, false, castShadow);
          let cEr = 0, cEg = 0, cEb = 0;
          if (bkt.useVertexEmissive && fEmHex && fEmInt > 0) {
            tmpEmCol.setHex(fEmHex);
            cEr = tmpEmCol.r * fEmInt; cEg = tmpEmCol.g * fEmInt; cEb = tmpEmCol.b * fEmInt;
          }

          const tris = (cornerAO[0] + cornerAO[2] > cornerAO[1] + cornerAO[3])
            ? [0, 1, 2, 0, 2, 3]
            : [1, 2, 3, 1, 3, 0];

          for (let ti = 0; ti < 6; ti++) {
            const idx = tris[ti];
            const cp = cornerPos[idx];
            bkt.pos.push(cp[0], cp[1], cp[2]);
            bkt.norm.push(wn[0], wn[1], wn[2]);
            const cuv = cornerUV[idx];
            if (tile) {
              const mu = cuv[0] === 0 ? (tile.u0 + ATLAS_EPS) : (tile.u1 - ATLAS_EPS);
              const mv = cuv[1] === 0 ? (tile.v0 + ATLAS_EPS) : (tile.v1 - ATLAS_EPS);
              bkt.uv.push(mu, mv);
            } else {
              bkt.uv.push(cuv[0], cuv[1]);
            }
            const shade = cornerAO[idx];
            bkt.col.push(shade, shade, shade);
            if (bkt.em) bkt.em.push(cEr, cEg, cEb);
          }
        }
      }

      if (buckets.size > 0) {
        for (const bkt of buckets.values()) {
          if (!bkt.pos.length) continue;
          if ((dirtyMask & (1 << bkt.pass)) === 0) continue;
          const geo = new THREE.BufferGeometry();
          geo.setAttribute('position', new THREE.Float32BufferAttribute(bkt.pos, 3));
          geo.setAttribute('normal', new THREE.Float32BufferAttribute(bkt.norm, 3));
          geo.setAttribute('uv', new THREE.Float32BufferAttribute(bkt.uv, 2));
          geo.setAttribute('color', new THREE.Float32BufferAttribute(bkt.col, 3));
          if (bkt.useVertexEmissive && bkt.em) {
            geo.setAttribute('aEmissive', new THREE.Float32BufferAttribute(bkt.em, 3));
          }
          geo.computeBoundingBox();
          geo.computeBoundingSphere();
          geo.userData.disposeGeo = true;

          const qOp = bkt.opKey / 1000;
          const side = bkt.doubleSide ? THREE.DoubleSide : THREE.FrontSide;
          let mat;
          if (bkt.useAtlas) {
            mat = this._makeAtlasMat(bkt.pass, qOp, {
              emissive: bkt.emHex,
              emissiveIntensity: bkt.emInt,
              side,
              useVertexEmissive: !!bkt.useVertexEmissive,
            });
          } else if (bkt.pass === 2) {
            mat = this._makeStdMat(bkt.texKey, qOp, {
              vertexColors: true,
              emissive: bkt.emHex,
              emissiveIntensity: bkt.emInt,
              cutout: true,
              transparent: false,
              depthWrite: true,
              side,
            });
          } else if (bkt.pass === 3) {
            mat = this._makeStdMat(bkt.texKey, qOp, {
              vertexColors: true,
              emissive: bkt.emHex,
              emissiveIntensity: bkt.emInt,
              transparent: true,
              depthWrite: false,
              side,
            });
          } else {
            mat = this._makeStdMat(bkt.texKey, qOp, {
              vertexColors: true,
              emissive: bkt.emHex,
              emissiveIntensity: bkt.emInt,
              transparent: false,
              depthWrite: true,
              side,
            });
          }
          const mesh = new THREE.Mesh(geo, mat);
          mesh.castShadow = bkt.pass !== 3 && bkt.castShadow && qOp > 0.4;
          mesh.receiveShadow = bkt.pass !== 3;
          mesh.renderOrder = bkt.pass === 3 ? 2 : 0;
          chunk.group.add(mesh);
          (chunk.passMeshes[bkt.pass] || (chunk.passMeshes[bkt.pass] = [])).push(mesh);
        }
      }
      if (chunk.group && chunk.group.children.length === 0) {
        this.worldGroup.remove(chunk.group);
        chunk.group = null;
        chunk.passMeshes = { 1: [], 2: [], 3: [] };
      }
      flushed = true;
    }

    this._dirtyChunks.clear();
    return flushed;
  }

  _removeBlockEntry(key, prev) {
    if (prev.node) {
      this._b36Nodes.delete(prev.node);
      this._animatedBlockNodes.delete(prev.node);
      this.worldGroup.remove(prev.node);
      this._disposeObject(prev.node);
      this._markBoundsDirtyIfEdge(prev.x, prev.y, prev.z);
    } else if (prev.batched) {
      const chunk = this._chunks.get(prev.chunkKey);
      if (chunk) {
        chunk.keys.delete(key);
        this._markChunkDirty(prev.chunkKey, this._specPassMask(prev.staticSpec));
      }
      this._markBoundsDirtyIfEdge(prev.x, prev.y, prev.z);
    } else if (prev.instanced) {
      const map = this._rsPoolEntries.get(prev.rsPoolKey);
      if (map) map.delete(key);
      this._dirtyRsPools.add(prev.rsPoolKey);
      this._markBoundsDirtyIfEdge(prev.x, prev.y, prev.z);
    }
    if (prev.labelSprite) this.labelGroup.remove(prev.labelSprite);
    if (this._lockedHopperCoords.delete(key)) this._lockedHopperDirty = true;
    if (this._activeNoteBlocks.delete(key)) this._notePoolDirty = true;
    if (this._activeSculkSensors.delete(key)) this._sculkPoolDirty = true;
    if (this._activeSpawners.delete(key)) this._spawnerPoolDirty = true;
    if (this._activeBubbleColumns.delete(key)) this._bubblePoolDirty = true;
    this._blockMeshes.delete(key);
  }

  _rebuildGlobalNoteQuadPool() {
    this._notePoolDirty = false;
    const count = this._activeNoteBlocks.size;
    if (count === 0) {
      if (this._globalNoteQuadPool) {
        this.worldGroup.remove(this._globalNoteQuadPool);
        this._disposeObject(this._globalNoteQuadPool);
        this._globalNoteQuadPool = null;
      }
      return;
    }
    const cap = Math.max(4, nextPow2(count));
    let im = this._globalNoteQuadPool;
    if (!im || im.userData._capacity < count || (im.userData._capacity > 32 && count * 4 < im.userData._capacity)) {
      if (im) {
        this.worldGroup.remove(im);
        this._disposeObject(im);
      }
      const mat = new THREE.MeshBasicMaterial({
        map: this._getNoteSpriteTex(),
        transparent: true,
        opacity: 0.92,
        alphaTest: 0.1,
        depthWrite: false,
        side: THREE.DoubleSide,
      });
      im = new THREE.InstancedMesh(this.geoFirePlane, mat, cap);
      im.userData._capacity = cap;
      im.frustumCulled = false;
      im.renderOrder = 5;
      im.castShadow = false;
      im.receiveShadow = false;
      this.worldGroup.add(im);
      this._globalNoteQuadPool = im;
    }
    im.count = count;
    const c = new THREE.Color();
    let i = 0;
    for (const rec of this._activeNoteBlocks.values()) {
      c.setHex(rec.colorHex ?? 0x38bdf8);
      im.setColorAt(i++, c);
    }
    if (im.instanceColor) im.instanceColor.needsUpdate = true;
    this._updateGlobalNoteQuadPool(performance.now() * 0.0022);
  }

  _updateGlobalNoteQuadPool(t) {
    const im = this._globalNoteQuadPool;
    if (!im || this._activeNoteBlocks.size === 0) return;
    const pos = this._tmpVec3;
    const sc = this._tmpVec3b;
    const q = this._tmpQuat.copy(this.camera.quaternion);
    const m4 = this._tmpMat4;
    let i = 0;
    for (const rec of this._activeNoteBlocks.values()) {
      const cyc = (t * 0.65 + rec.phase) % 1;
      const fade = cyc < 0.72 ? 1.0 : Math.max(0.08, 1.0 - (cyc - 0.72) / 0.28);
      pos.set(rec.x + 0.5, rec.y + rec.baseY + 0.18 + cyc * 0.52, rec.z + 0.5);
      sc.setScalar(rec.scale * fade);
      m4.compose(pos, q, sc);
      im.setMatrixAt(i++, m4);
    }
    im.instanceMatrix.needsUpdate = true;
  }

  _rebuildGlobalSculkTendrilPool() {
    this._sculkPoolDirty = false;
    const sensorCount = this._activeSculkSensors.size;
    if (sensorCount === 0) {
      if (this._globalSculkTendrilPool) {
        this.worldGroup.remove(this._globalSculkTendrilPool);
        this._disposeObject(this._globalSculkTendrilPool);
        this._globalSculkTendrilPool = null;
      }
      return;
    }
    const instCount = sensorCount * 4;
    const cap = Math.max(8, nextPow2(instCount));
    let im = this._globalSculkTendrilPool;
    if (!im || im.userData._capacity < instCount || (im.userData._capacity > 64 && instCount * 4 < im.userData._capacity)) {
      if (im) {
        this.worldGroup.remove(im);
        this._disposeObject(im);
      }
      if (!this._sculkTendrilGeo) {
        this._sculkTendrilGeo = buildMcElementGeometry([4, 8, 8], [12, 16, 8], {
          north: { tex: 'sculk_sensor_tendril_active', uv: [4, 8, 12, 16] },
        }).geo;
      }
      const tMat = this._makeStdMat('sculk_sensor_tendril_active', 1.0, {
        cutout: true, side: THREE.DoubleSide, vertexColors: true,
        emissive: 0x22d3ee, emissiveIntensity: 0.45,
      });
      im = new THREE.InstancedMesh(this._sculkTendrilGeo, tMat, cap);
      im.userData._capacity = cap;
      im.castShadow = false;
      im.receiveShadow = false;
      im.frustumCulled = false;
      this.worldGroup.add(im);
      this._globalSculkTendrilPool = im;
    }
    im.count = instCount;
    this._updateGlobalSculkTendrilPool(performance.now() * 0.0022);
  }

  _updateGlobalSculkTendrilPool(t) {
    const im = this._globalSculkTendrilPool;
    if (!im || this._activeSculkSensors.size === 0) return;
    const tendrilSpecs = [
      { ox: 3, oz: 3, angle: 45 },
      { ox: 13, oz: 3, angle: -45 },
      { ox: 13, oz: 13, angle: 45 },
      { ox: 3, oz: 13, angle: -45 },
    ];
    const tPos = this._tmpVec3;
    const tSc = this._tmpVec3b.set(1, 1, 1);
    const tQ = this._tmpQuat;
    const tE = this._tmpEuler;
    const tM = this._tmpMat4;
    let idx = 0;
    for (const rec of this._activeSculkSensors.values()) {
      const cosY = Math.cos(rec.rotY);
      const sinY = Math.sin(rec.rotY);
      const bx = rec.x + 0.5, by = rec.y + 0.5, bz = rec.z + 0.5;
      for (let ti = 0; ti < 4; ti++) {
        const ts = tendrilSpecs[ti];
        const lx = ts.ox / 16 - 0.5;
        const lz = ts.oz / 16 - 0.5;
        const wx = bx + lx * cosY + lz * sinY;
        const wz = bz - lx * sinY + lz * cosY;
        tPos.set(wx, by, wz);
        tE.set(0, rec.rotY + (ts.angle * Math.PI) / 180, Math.sin(t * 9.0 + ti * 1.5) * 0.24, 'YXZ');
        tQ.setFromEuler(tE);
        tM.compose(tPos, tQ, tSc);
        im.setMatrixAt(idx++, tM);
      }
    }
    im.instanceMatrix.needsUpdate = true;
  }

  _getSpawnerMiniMobGeo(mobKey) {
    const k = String(mobKey || 'zombie').toLowerCase().replace(/^minecraft:/, '');
    if (k === 'spider' || k === 'cave_spider') {
      return {
        colorHex: k === 'cave_spider' ? 0x1e3a4c : 0x3b2f2f,
        geo: this._mergeUnitBoxesGeo([
          { w: 0.16, h: 0.14, d: 0.16, x: 0, y: 0.02, z: 0.12 },
          { w: 0.22, h: 0.16, d: 0.24, x: 0, y: 0.04, z: -0.10 },
          { w: 0.44, h: 0.04, d: 0.04, x: 0, y: -0.02, z: 0.08 },
          { w: 0.44, h: 0.04, d: 0.04, x: 0, y: -0.02, z: -0.02 },
          { w: 0.44, h: 0.04, d: 0.04, x: 0, y: -0.02, z: -0.12 },
        ], { cacheKey: 'spawner_mini_spider' }),
      };
    }
    if (k === 'skeleton' || k === 'stray' || k === 'bogged' || k === 'wither_skeleton') {
      return {
        colorHex: k === 'wither_skeleton' ? 0x27272a : (k === 'bogged' ? 0x5c7c54 : 0xd4d4d8),
        geo: this._mergeUnitBoxesGeo([
          { w: 0.15, h: 0.15, d: 0.15, x: 0, y: 0.18, z: 0 },
          { w: 0.14, h: 0.20, d: 0.08, x: 0, y: 0.00, z: 0 },
          { w: 0.04, h: 0.22, d: 0.04, x: -0.04, y: -0.21, z: 0 },
          { w: 0.04, h: 0.22, d: 0.04, x: 0.04, y: -0.21, z: 0 },
          { w: 0.04, h: 0.04, d: 0.18, x: -0.10, y: 0.06, z: 0.08 },
          { w: 0.04, h: 0.04, d: 0.18, x: 0.10, y: 0.06, z: 0.08 },
        ], { cacheKey: 'spawner_mini_skeleton' }),
      };
    }
    if (k === 'blaze' || k === 'breeze') {
      return {
        colorHex: k === 'breeze' ? 0x818cf8 : 0xf59e0b,
        geo: this._mergeUnitBoxesGeo([
          { w: 0.16, h: 0.16, d: 0.16, x: 0, y: 0.16, z: 0 },
          { w: 0.06, h: 0.28, d: 0.06, x: 0, y: -0.06, z: 0 },
          { w: 0.04, h: 0.20, d: 0.04, x: 0.14, y: -0.04, z: 0 },
          { w: 0.04, h: 0.20, d: 0.04, x: -0.14, y: -0.04, z: 0 },
          { w: 0.04, h: 0.20, d: 0.04, x: 0, y: -0.08, z: 0.14 },
          { w: 0.04, h: 0.20, d: 0.04, x: 0, y: -0.08, z: -0.14 },
        ], { cacheKey: 'spawner_mini_blaze' }),
      };
    }
    if (k === 'slime' || k === 'magma_cube') {
      return {
        colorHex: k === 'magma_cube' ? 0xb45309 : 0x65a30d,
        geo: this._mergeUnitBoxesGeo([
          { w: 0.26, h: 0.26, d: 0.26, x: 0, y: -0.02, z: 0 },
        ], { cacheKey: 'spawner_mini_slime' }),
      };
    }
    if (k === 'creeper') {
      return {
        colorHex: 0x3b8c3b,
        geo: this._mergeUnitBoxesGeo([
          { w: 0.16, h: 0.16, d: 0.16, x: 0, y: 0.16, z: 0 },
          { w: 0.14, h: 0.24, d: 0.10, x: 0, y: -0.03, z: 0 },
          { w: 0.06, h: 0.12, d: 0.06, x: -0.05, y: -0.20, z: 0.05 },
          { w: 0.06, h: 0.12, d: 0.06, x: 0.05, y: -0.20, z: 0.05 },
          { w: 0.06, h: 0.12, d: 0.06, x: -0.05, y: -0.20, z: -0.05 },
          { w: 0.06, h: 0.12, d: 0.06, x: 0.05, y: -0.20, z: -0.05 },
        ], { cacheKey: 'spawner_mini_creeper' }),
      };
    }
    if (k === 'silverfish' || k === 'endermite') {
      return {
        colorHex: k === 'endermite' ? 0x581c87 : 0x71717a,
        geo: this._mergeUnitBoxesGeo([
          { w: 0.14, h: 0.09, d: 0.14, x: 0, y: -0.04, z: 0.10 },
          { w: 0.12, h: 0.08, d: 0.14, x: 0, y: -0.04, z: -0.02 },
          { w: 0.08, h: 0.06, d: 0.12, x: 0, y: -0.05, z: -0.14 },
        ], { cacheKey: 'spawner_mini_silverfish' }),
      };
    }
    if (k === 'pig' || k === 'cow' || k === 'sheep' || k === 'goat') {
      return {
        colorHex: k === 'pig' ? 0xf4a6b4 : (k === 'cow' ? 0x6b4c35 : 0xe5e7eb),
        geo: this._mergeUnitBoxesGeo([
          { w: 0.20, h: 0.16, d: 0.28, x: 0, y: 0.02, z: -0.02 },
          { w: 0.14, h: 0.14, d: 0.14, x: 0, y: 0.10, z: 0.16 },
          { w: 0.05, h: 0.14, d: 0.05, x: -0.07, y: -0.12, z: 0.08 },
          { w: 0.05, h: 0.14, d: 0.05, x: 0.07, y: -0.12, z: 0.08 },
          { w: 0.05, h: 0.14, d: 0.05, x: -0.07, y: -0.12, z: -0.10 },
          { w: 0.05, h: 0.14, d: 0.05, x: 0.07, y: -0.12, z: -0.10 },
        ], { cacheKey: 'spawner_mini_quadruped' }),
      };
    }
    return {
      colorHex: k === 'husk' ? 0xb49664 : (k === 'drowned' ? 0x2dd4bf : 0x4d7c3f),
      geo: this._mergeUnitBoxesGeo([
        { w: 0.16, h: 0.16, d: 0.16, x: 0, y: 0.16, z: 0 },
        { w: 0.16, h: 0.22, d: 0.10, x: 0, y: -0.02, z: 0 },
        { w: 0.06, h: 0.20, d: 0.06, x: -0.05, y: -0.22, z: 0 },
        { w: 0.06, h: 0.20, d: 0.06, x: 0.05, y: -0.22, z: 0 },
        { w: 0.06, h: 0.06, d: 0.18, x: -0.11, y: 0.04, z: 0.08 },
        { w: 0.06, h: 0.06, d: 0.18, x: 0.11, y: 0.04, z: 0.08 },
      ], { cacheKey: 'spawner_mini_mob' }),
    };
  }

  _rebuildGlobalSpawnerMobPool() {
    this._spawnerPoolDirty = false;
    for (const im of this._spawnerMobPools.values()) {
      this.worldGroup.remove(im);
      this._disposeObject(im);
    }
    this._spawnerMobPools.clear();
    if (this._globalSpawnerMobPool) {
      this.worldGroup.remove(this._globalSpawnerMobPool);
      this._disposeObject(this._globalSpawnerMobPool);
      this._globalSpawnerMobPool = null;
    }
    const count = this._activeSpawners.size;
    if (count === 0) return;

    const byMob = new Map();
    for (const rec of this._activeSpawners.values()) {
      const mk = rec.mobKey || 'zombie';
      let arr = byMob.get(mk);
      if (!arr) { arr = []; byMob.set(mk, arr); }
      arr.push(rec);
    }
    for (const [mk, list] of byMob.entries()) {
      const { geo, colorHex } = this._getSpawnerMiniMobGeo(mk);
      const mat = this._makeColorMat(colorHex, { emissive: 0xff7b1c, emissiveIntensity: 0.24 });
      const cap = Math.max(4, nextPow2(list.length));
      const im = new THREE.InstancedMesh(geo, mat, cap);
      im.count = list.length;
      im.userData._capacity = cap;
      im.userData._spawnerList = list;
      im.castShadow = false;
      im.receiveShadow = false;
      im.frustumCulled = false;
      this.worldGroup.add(im);
      this._spawnerMobPools.set(mk, im);
      if (!this._globalSpawnerMobPool) this._globalSpawnerMobPool = im;
    }
    this._updateGlobalSpawnerMobPool(performance.now() * 0.0022);
  }

  _updateGlobalSpawnerMobPool(t) {
    if (this._spawnerMobPools.size === 0) return;
    const pos = this._tmpVec3;
    const sc = this._tmpVec3b.set(1, 1, 1);
    const q = this._tmpQuat;
    const e = this._tmpEuler;
    const m4 = this._tmpMat4;
    for (const im of this._spawnerMobPools.values()) {
      const list = im.userData._spawnerList || [];
      for (let i = 0; i < list.length; i++) {
        const rec = list[i];
        pos.set(rec.x + 0.5, rec.y + 0.5 + Math.sin(t * 2.0 + rec.phase) * 0.04, rec.z + 0.5);
        e.set(0, t * 2.6 + rec.phase, 0, 'YXZ');
        q.setFromEuler(e);
        m4.compose(pos, q, sc);
        im.setMatrixAt(i, m4);
      }
      im.instanceMatrix.needsUpdate = true;
    }
  }

  _rebuildGlobalBubbleColumnPool() {
    this._bubblePoolDirty = false;
    const count = this._activeBubbleColumns.size;
    if (count === 0) {
      if (this._globalBubbleColumnPool) {
        this.worldGroup.remove(this._globalBubbleColumnPool);
        this._disposeObject(this._globalBubbleColumnPool);
        this._globalBubbleColumnPool = null;
      }
      return;
    }
    const instCount = count * 4;
    const cap = Math.max(16, nextPow2(instCount));
    let im = this._globalBubbleColumnPool;
    if (!im || im.userData._capacity < instCount || (im.userData._capacity > 64 && instCount * 4 < im.userData._capacity)) {
      if (im) {
        this.worldGroup.remove(im);
        this._disposeObject(im);
      }
      const mat = new THREE.MeshBasicMaterial({
        color: 0xffffff,
        transparent: true,
        opacity: 0.78,
        depthWrite: false,
      });
      im = new THREE.InstancedMesh(this.geoCube, mat, cap);
      im.userData._capacity = cap;
      im.castShadow = false;
      im.receiveShadow = false;
      im.renderOrder = 3;
      im.frustumCulled = false;
      this.worldGroup.add(im);
      this._globalBubbleColumnPool = im;
    }
    im.count = instCount;
    const cUp1 = new THREE.Color(0x7dd3fc);
    const cUp2 = new THREE.Color(0xe0f2fe);
    const cDown1 = new THREE.Color(0x0f766e);
    const cDown2 = new THREE.Color(0x14b8a6);
    let idx = 0;
    for (const rec of this._activeBubbleColumns.values()) {
      for (let bi = 0; bi < 4; bi++) {
        im.setColorAt(idx++, rec.drag ? (bi & 1 ? cDown2 : cDown1) : (bi & 1 ? cUp2 : cUp1));
      }
    }
    if (im.instanceColor) im.instanceColor.needsUpdate = true;
    this._updateGlobalBubbleColumnPool(performance.now() * 0.0022);
  }

  _updateGlobalBubbleColumnPool(t) {
    const im = this._globalBubbleColumnPool;
    if (!im || this._activeBubbleColumns.size === 0) return;
    const pos = this._tmpVec3;
    const sc = this._tmpVec3b;
    const q = this._tmpQuat.identity();
    const m4 = this._tmpMat4;
    let idx = 0;
    for (const rec of this._activeBubbleColumns.values()) {
      const bx = rec.x + 0.5, by = rec.y, bz = rec.z + 0.5;
      for (let bi = 0; bi < 4; bi++) {
        const ph = (rec.phase + bi * 0.25) % 1;
        if (rec.drag) {
          // Downward Magma whirlpool vortex!
          const frac = ((t * 0.52 + ph) % 1 + 1) % 1;
          const y = by + 1.0 - frac;
          const ang = t * 5.2 + bi * 1.57 + frac * 6.28;
          const rad = 0.08 + (1 - frac) * 0.24;
          const sz = 0.075 + (1 - frac) * 0.04;
          pos.set(bx + Math.cos(ang) * rad, y, bz + Math.sin(ang) * rad);
          sc.set(sz, sz * 1.25, sz);
        } else {
          // Upward Soul Sand bright-cyan rising bubbles!
          const frac = ((t * 0.45 + ph) % 1 + 1) % 1;
          const y = by + frac;
          const ang = rec.phase * 6.28 + bi * 1.57 + Math.sin(t * 2.5 + bi) * 0.35;
          const rad = 0.14 + (bi % 2) * 0.14;
          const sz = 0.08 + Math.sin(frac * Math.PI) * 0.05;
          pos.set(bx + Math.cos(ang) * rad, y, bz + Math.sin(ang) * rad);
          sc.set(sz, sz, sz);
        }
        m4.compose(pos, q, sc);
        im.setMatrixAt(idx++, m4);
      }
    }
    im.instanceMatrix.needsUpdate = true;
  }

  _rebuildLockedHopperRings() {
    this._lockedHopperDirty = false;
    if (this._lockedHopperRingsMesh) {
      this.labelGroup.remove(this._lockedHopperRingsMesh);
      this._lockedHopperRingsMesh.geometry.dispose();
      this._lockedHopperRingsMesh = null;
    }
    const count = this._lockedHopperCoords.size;
    if (count === 0) return;
    const srcPos = this.geoHopperLockEdges.attributes.position.array;
    const perRing = srcPos.length;
    const out = new Float32Array(count * perRing);
    let off = 0;
    for (const [x, y, z] of this._lockedHopperCoords.values()) {
      const ox = x + 0.5, oy = y + 0.8125, oz = z + 0.5;
      for (let i = 0; i < perRing; i += 3) {
        out[off + i] = srcPos[i] + ox;
        out[off + i + 1] = srcPos[i + 1] + oy;
        out[off + i + 2] = srcPos[i + 2] + oz;
      }
      off += perRing;
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(out, 3));
    const lines = new THREE.LineSegments(geo, this._hopperLockMat);
    lines.frustumCulled = false;
    this.labelGroup.add(lines);
    this._lockedHopperRingsMesh = lines;
  }

  _markNeighborhoodDirty(x, y, z) {
    const neighborDirty = this._neighborDirty;
    for (let dx = -1; dx <= 1; dx++) {
      for (let dy = -1; dy <= 1; dy++) {
        for (let dz = -1; dz <= 1; dz++) {
          if (dx === 0 && dy === 0 && dz === 0) continue;
          neighborDirty.add(posKey(x + dx, y + dy, z + dz));
        }
      }
    }
  }

  _rebuildDirtyKeys(toRebuild) {
    let rebuiltAny = false;
    let shadowChanged = false;
    const posLookup = this._posLookup;
    const visibleBlocks = this._visibleBlocks;
    for (const key of toRebuild) {
      const info = visibleBlocks.get(key);
      if (!info) continue;
      const prev = this._blockMeshes.get(key);
      const hadNode = !!(prev && (prev.node || prev.batched));
      const sameType = !!(prev && prev.type === info.b.type);
      if (prev) {
        if (prev.node) {
          this._b36Nodes.delete(prev.node);
          this._animatedBlockNodes.delete(prev.node);
          this.worldGroup.remove(prev.node);
          this._disposeObject(prev.node);
        } else if (prev.batched) {
          const ch = this._chunks.get(prev.chunkKey);
          if (ch) {
            ch.keys.delete(key);
            this._markChunkDirty(prev.chunkKey, this._specPassMask(prev.staticSpec));
          }
        } else if (prev.instanced) {
          const map = this._rsPoolEntries.get(prev.rsPoolKey);
          if (map) map.delete(key);
          this._dirtyRsPools.add(prev.rsPoolKey);
        }
        if (prev.labelSprite) this.labelGroup.remove(prev.labelSprite);
        if (this._lockedHopperCoords.delete(key)) this._lockedHopperDirty = true;
        if (this._activeNoteBlocks.delete(key)) this._notePoolDirty = true;
        if (this._activeSculkSensors.delete(key)) this._sculkPoolDirty = true;
        if (this._activeSpawners.delete(key)) this._spawnerPoolDirty = true;
        if (this._activeBubbleColumns.delete(key)) this._bubblePoolDirty = true;
        this._blockMeshes.delete(key);
      }

      const rsSpec = this._getInstancedRedstoneSpec(info.b, info.op, info.x, info.y, info.z);
      if (rsSpec) {
        this._expandWorldBounds(info.x, info.y, info.z);
        const labelSprite = this._buildBlockLabelSprite(info.b, info.x, info.y, info.z);
        if (labelSprite) this.labelGroup.add(labelSprite);
        const entry = {
          node: null,
          batched: false,
          instanced: true,
          rsPoolKey: rsSpec.poolKey,
          rsMatrix: rsSpec.matrix,
          block: info.b,
          pickBoxes: rsSpec.pickBoxes,
          sig: info.sig,
          type: info.b.type,
          isOccluder: info.isOccluder,
          isFullOpaque: info.isFullOpaque,
          isFullCube: info.isFullCube,
          neighborDependent: !!rsSpec.neighborDependent,
          dustShowDot: rsSpec.showDot || false,
          dustArmMask: rsSpec.armMask || 0,
          dustClimbMask: rsSpec.climbMask || 0,
          dustPower: rsSpec.power || 0,
          labelSprite,
          x: info.x,
          y: info.y,
          z: info.z,
        };
        let map = this._rsPoolEntries.get(rsSpec.poolKey);
        if (!map) { map = new Map(); this._rsPoolEntries.set(rsSpec.poolKey, map); }
        map.set(key, entry);
        this._dirtyRsPools.add(rsSpec.poolKey);
        this._blockMeshes.set(key, entry);
        rebuiltAny = true;
        if (info.b.type !== 'torch' && info.b.type !== 'dust') shadowChanged = true;
        continue;
      }

      const staticSpec = this._getStaticCubeSpec(info.b, info.op, info.x, info.y, info.z);
      if (staticSpec) {
        const ck = chunkKeyOf(info.x, info.y, info.z);
        let chunk = this._chunks.get(ck);
        if (!chunk) {
          chunk = { group: null, keys: new Set(), dirtyPasses: 14, passMeshes: { 1: [], 2: [], 3: [] } };
          this._chunks.set(ck, chunk);
        }
        chunk.keys.add(key);
        this._markChunkDirty(ck, this._specPassMask(staticSpec));
        this._expandWorldBounds(info.x, info.y, info.z);

        if (staticSpec.hasHopperLockRing && info.b.locked) {
          this._lockedHopperCoords.set(key, [info.x, info.y, info.z]);
          this._lockedHopperDirty = true;
        }
        const labelSprite = this._buildBlockLabelSprite(info.b, info.x, info.y, info.z);
        if (labelSprite) this.labelGroup.add(labelSprite);
        if (staticSpec.floatingNote) {
          this._activeNoteBlocks.set(key, {
            x: info.x, y: info.y, z: info.z,
            colorHex: staticSpec.floatingNote.colorHex,
            baseY: staticSpec.floatingNote.baseY,
            scale: staticSpec.floatingNote.scale,
            phase: ((info.x * 0.37 + info.z * 0.61) % 1 + 1) % 1,
          });
          this._notePoolDirty = true;
        }
        if (staticSpec.activeSculkTendrils) {
          this._activeSculkSensors.set(key, {
            x: info.x, y: info.y, z: info.z,
            rotY: staticSpec.activeSculkTendrils.rotY || 0,
          });
          this._sculkPoolDirty = true;
        }
        if (staticSpec.spawnerMob) {
          this._activeSpawners.set(key, {
            x: info.x, y: info.y, z: info.z,
            mobKey: staticSpec.spawnerMob.mobKey || 'zombie',
            phase: ((info.x * 0.43 + info.z * 0.71) % 6.28),
          });
          this._spawnerPoolDirty = true;
        }
        if (staticSpec.bubbleColumn) {
          this._activeBubbleColumns.set(key, {
            x: info.x, y: info.y, z: info.z,
            drag: !!staticSpec.bubbleColumn.drag,
            phase: (((info.x * 0.37 + info.y * 0.19 + info.z * 0.61) % 1) + 1) % 1,
          });
          this._bubblePoolDirty = true;
        }

        this._blockMeshes.set(key, {
          node: null,
          batched: true,
          chunkKey: ck,
          block: info.b,
          staticSpec,
          pickBoxes: staticSpec.pickBoxes || null,
          sig: info.sig,
          type: info.b.type,
          isOccluder: info.isOccluder,
          isFullOpaque: info.isFullOpaque,
          isFullCube: staticSpec.isFullCube !== false,
          neighborDependent: true,
          labelSprite,
          x: info.x,
          y: info.y,
          z: info.z,
        });
        rebuiltAny = true;
        shadowChanged = true;
        continue;
      }

      this._usedNeighbor = false;
      const node = this._buildBlockMesh(info.b, posLookup, this._boundIsSolidAt, info.op, this._boundIsFullOpaqueAt);
      const neighborDependent = this._usedNeighbor;
      if (!node) {
        if (hadNode) {
          this._markBoundsDirtyIfEdge(info.x, info.y, info.z);
          if (!NON_SHADOW_TYPES.has(info.b.type)) shadowChanged = true;
        }
        // Keep lightweight tombstone for buried cubes so removing a neighbor uncovers them immediately
        if (neighborDependent) {
          this._blockMeshes.set(key, {
            node: null,
            batched: false,
            sig: info.sig,
            type: info.b.type,
            isOccluder: info.isOccluder,
            isFullOpaque: info.isFullOpaque,
            isFullCube: info.isFullCube,
            neighborDependent: true,
            labelSprite: null,
            x: info.x,
            y: info.y,
            z: info.z,
          });
        }
        rebuiltAny = true;
        continue;
      }

      node.position.set(info.x + 0.5, info.y + 0.5, info.z + 0.5);
      node.userData.block = info.b;
      if (node.userData?.b36Mover) this._b36Nodes.add(node);
      if (node.userData?.animated || (node.userData?.sculkTendrils && node.userData.sculkLit)) {
        this._animatedBlockNodes.add(node);
      }
      this.worldGroup.add(node);
      this._expandWorldBounds(info.x, info.y, info.z);

      const labelSprite = this._buildBlockLabelSprite(info.b, info.x, info.y, info.z);
      if (labelSprite) this.labelGroup.add(labelSprite);

      this._blockMeshes.set(key, {
        node,
        batched: false,
        sig: info.sig,
        type: info.b.type,
        isOccluder: info.isOccluder,
        isFullOpaque: info.isFullOpaque,
        isFullCube: info.isFullCube,
        neighborDependent,
        labelSprite,
        x: info.x,
        y: info.y,
        z: info.z,
      });
      rebuiltAny = true;
      if (!(sameType && NON_SHADOW_GLOW_TYPES.has(info.b.type)) && !NON_SHADOW_TYPES.has(info.b.type)) {
        shadowChanged = true;
      }
    }
    if (this._flushDirtyChunks()) {
      rebuiltAny = true;
      shadowChanged = true;
    }
    if (this._flushDirtyRedstonePools()) {
      rebuiltAny = true;
    }
    if (this._notePoolDirty) {
      this._rebuildGlobalNoteQuadPool();
      rebuiltAny = true;
    }
    if (this._sculkPoolDirty) {
      this._rebuildGlobalSculkTendrilPool();
      rebuiltAny = true;
    }
    if (this._spawnerPoolDirty) {
      this._rebuildGlobalSpawnerMobPool();
      rebuiltAny = true;
    }
    if (this._bubblePoolDirty) {
      this._rebuildGlobalBubbleColumnPool();
      rebuiltAny = true;
    }
    if (this._lockedHopperDirty) {
      this._rebuildLockedHopperRings();
      rebuiltAny = true;
    }
    return { rebuiltAny, shadowChanged };
  }

  _getMinecartOrientation(ent) {
    const [ex, ey, ez] = ent.pos || [0, 0, 0];
    let shape = ent.axis || 'east_west';
    if (!shape.startsWith('ascending_') && this._posLookup) {
      const bx = Math.floor(ex), by = Math.floor(ey), bz = Math.floor(ez);
      const rb = this._posLookup.get(posKey(bx, by, bz)) || this._posLookup.get(posKey(bx, by - 1, bz));
      if (rb && (rb.type === 'rail' || rb.type?.endsWith('_rail'))) {
        const rs = rb.props?.shape || rb.axis;
        if (rs) shape = rs;
      }
    }
    const fracY = ey - Math.floor(ey);
    const slopeLift = fracY < 0.2 ? 0.35 : 0;
    if (shape === 'ascending_east') return { yaw: Math.PI / 2, pitch: -Math.PI / 4, yLift: slopeLift };
    if (shape === 'ascending_west') return { yaw: Math.PI / 2, pitch: Math.PI / 4, yLift: slopeLift };
    if (shape === 'ascending_south') return { yaw: 0, pitch: -Math.PI / 4, yLift: slopeLift };
    if (shape === 'ascending_north') return { yaw: 0, pitch: Math.PI / 4, yLift: slopeLift };
    if (shape === 'north_south') return { yaw: 0, pitch: 0, yLift: 0 };
    if (shape === 'north_east' || shape === 'south_west') return { yaw: Math.PI / 4, pitch: 0, yLift: 0 };
    if (shape === 'north_west' || shape === 'south_east') return { yaw: -Math.PI / 4, pitch: 0, yLift: 0 };
    return { yaw: Math.PI / 2, pitch: 0, yLift: 0 };
  }

  _isAnimatedEntityGroup(grp) {
    const ud = grp?.userData;
    if (!ud) return false;
    const hasAnimShulkerLid = !!(ud.shulkerLid && ud.shulkerLid.userData?.explicitPeek === undefined);
    return !!(ud.isDroppedItem || ud.breezeRings || ud.breezePooled || ud.blazeTiers || ud.ghastTentacles || ud.wardenGlow || hasAnimShulkerLid || ud.shulkerBullet || ud.striderShiver || ud.beeWings || ud.allayWings || ud.vexWings || ud.phantomWings || ud.endCrystal || ud.endCrystalPooled || ud.windCharge || ud.curingShake || ud.guardianBeam || ud.crystalBeam || ud.evokerFangs || ud.areaEffectCloud);
  }

  _disposeBreezeRingPool() {
    if (this._globalBreezeRingPool) {
      this.entityGroup.remove(this._globalBreezeRingPool);
      this._disposeObject(this._globalBreezeRingPool);
      this._globalBreezeRingPool = null;
    }
    this._breezeRingEntries = [];
  }

  _rebuildBreezeRingPool() {
    const entries = [];
    for (const [eid, rec] of this._entityMeshes.entries()) {
      const grp = rec.grp;
      if (!grp?.userData?.breezePooled) continue;
      entries.push({
        grp,
        pick: { entity: grp.userData.entity, entityIndex: grp.userData.entityIndex, eid },
      });
    }
    this._breezeRingEntries = entries;
    if (entries.length === 0) {
      this._disposeBreezeRingPool();
      return;
    }
    const instCount = entries.length * 3;
    const cap = Math.max(6, nextPow2(instCount));
    let im = this._globalBreezeRingPool;
    if (!im || im.userData._capacity < instCount || (im.userData._capacity > 32 && instCount * 4 < im.userData._capacity)) {
      if (im) {
        this.entityGroup.remove(im);
        this._disposeObject(im);
      }
      const bwRes = this._getBreezeWindResources();
      if (!this._breezePooledRingGeo) {
        const g = new THREE.CylinderGeometry(0.46, 0.34, 0.34, 4, 1, true);
        g.rotateY(Math.PI / 4);
        g.userData.sharedGeo = true;
        this._breezePooledRingGeo = g;
      }
      im = new THREE.InstancedMesh(this._breezePooledRingGeo, bwRes.windMat, cap);
      im.userData._capacity = cap;
      im.renderOrder = 3;
      im.frustumCulled = false;
      this.entityGroup.add(im);
      this._globalBreezeRingPool = im;
    }
    im.count = instCount;
    const picks = new Array(instCount);
    for (let i = 0; i < entries.length; i++) {
      picks[i * 3] = entries[i].pick;
      picks[i * 3 + 1] = entries[i].pick;
      picks[i * 3 + 2] = entries[i].pick;
    }
    im.userData.entityList = picks;
    this._updateBreezeRingPool(performance.now() * 0.0022);
  }

  _updateBreezeRingPool(t) {
    const im = this._globalBreezeRingPool;
    const entries = this._breezeRingEntries;
    if (!im || !entries.length) return;
    if (this._breezeWindTex) {
      this._breezeWindTex.offset.x = (t * 0.64) % 1;
    }
    const pos = this._tmpVec3;
    const sc = this._tmpVec3b;
    const q = this._tmpQuat;
    const eul = this._tmpEuler;
    const m4 = this._tmpMat4;
    const tierY = [0.98, 0.64, 0.30];
    const tierSc = [1.0, 0.76, 0.48];
    const tierSpd = [1.8, -2.3, 1.8];
    for (let i = 0; i < entries.length; i++) {
      const gp = entries[i].grp.position;
      const gy = entries[i].grp.rotation.y || 0;
      const gs = entries[i].grp.scale.x || 1;
      for (let ri = 0; ri < 3; ri++) {
        pos.set(gp.x, gp.y + tierY[ri] * gs, gp.z);
        eul.set(0, gy + t * tierSpd[ri] + ri * 1.1, 0, 'YXZ');
        q.setFromEuler(eul);
        sc.set(tierSc[ri] * gs, (ri === 2 ? 0.94 : 1.0) * gs, tierSc[ri] * gs);
        m4.compose(pos, q, sc);
        im.setMatrixAt(i * 3 + ri, m4);
      }
    }
    im.instanceMatrix.needsUpdate = true;
  }

  _disposeMobEffectPools() {
    for (const field of ['_globalMobEffectPool', '_globalMobAirBubblePool']) {
      if (this[field]) {
        this.entityGroup.remove(this[field]);
        this._disposeObject(this[field]);
        this[field] = null;
      }
    }
    this._mobEffectEntries = [];
    this._mobAirBubbleEntries = [];
  }

  _rebuildMobEffectPools() {
    const effEntries = [];
    const airEntries = [];
    const ents = this.lastEntities || [];
    for (let i = 0; i < ents.length; i++) {
      const ent = ents[i];
      if (!ent || resolveEntityType(ent) !== 'mob') continue;
      const eid = ent.id !== undefined && ent.id !== null ? String(ent.id) : `__idx_${i}`;
      const rec = this._entityMeshes.get(eid) || this._instancedEntityPrevState.get(eid) || null;
      const colors = [];
      for (let fi = 0; fi < MOB_EFFECT_FIELDS.length; fi++) {
        const [fName, hex] = MOB_EFFECT_FIELDS[fi];
        if (Number(ent[fName] || 0) > 0) colors.push(hex);
      }
      if (Array.isArray(ent.active_effects)) {
        for (const ef of ent.active_effects) {
          const nm = typeof ef === 'string' ? ef : (ef?.id || ef?.effect || ef?.name || '');
          const hex = resolvePotionColorHex(nm, 0x38bdf8);
          if (!colors.includes(hex)) colors.push(hex);
        }
      }
      if (colors.length > 0) {
        const maxOrbs = Math.min(6, colors.length * 2);
        for (let oi = 0; oi < maxOrbs; oi++) {
          effEntries.push({
            ent,
            rec,
            colorHex: colors[oi % colors.length],
            orbIdx: oi,
            orbTotal: maxOrbs,
            phase: ((i * 1.13 + oi * 1.7) % 6.28),
          });
        }
      }
      if (Number(ent.air_lost || 0) > 0) {
        for (let bi = 0; bi < 3; bi++) {
          airEntries.push({
            ent,
            rec,
            bIdx: bi,
            phase: (((i * 0.41 + bi * 0.33) % 1) + 1) % 1,
          });
        }
      }
    }
    this._mobEffectEntries = effEntries;
    this._mobAirBubbleEntries = airEntries;

    if (effEntries.length === 0) {
      if (this._globalMobEffectPool) {
        this.entityGroup.remove(this._globalMobEffectPool);
        this._disposeObject(this._globalMobEffectPool);
        this._globalMobEffectPool = null;
      }
    } else {
      const cap = Math.max(8, nextPow2(effEntries.length));
      let im = this._globalMobEffectPool;
      if (!im || im.userData._capacity < effEntries.length || (im.userData._capacity > 64 && effEntries.length * 4 < im.userData._capacity)) {
        if (im) {
          this.entityGroup.remove(im);
          this._disposeObject(im);
        }
        const mat = new THREE.MeshBasicMaterial({
          color: 0xffffff,
          transparent: true,
          opacity: 0.86,
          depthWrite: false,
        });
        im = new THREE.InstancedMesh(this.geoCube, mat, cap);
        im.userData._capacity = cap;
        im.renderOrder = 4;
        im.frustumCulled = false;
        this.entityGroup.add(im);
        this._globalMobEffectPool = im;
      }
      im.count = effEntries.length;
      const tmpC = new THREE.Color();
      for (let i = 0; i < effEntries.length; i++) {
        tmpC.setHex(effEntries[i].colorHex);
        im.setColorAt(i, tmpC);
      }
      if (im.instanceColor) im.instanceColor.needsUpdate = true;
    }

    if (airEntries.length === 0) {
      if (this._globalMobAirBubblePool) {
        this.entityGroup.remove(this._globalMobAirBubblePool);
        this._disposeObject(this._globalMobAirBubblePool);
        this._globalMobAirBubblePool = null;
      }
    } else {
      const cap = Math.max(8, nextPow2(airEntries.length));
      let im = this._globalMobAirBubblePool;
      if (!im || im.userData._capacity < airEntries.length || (im.userData._capacity > 64 && airEntries.length * 4 < im.userData._capacity)) {
        if (im) {
          this.entityGroup.remove(im);
          this._disposeObject(im);
        }
        const mat = this._makeStdMat('particle_bubble', 1.0, {
          cutout: true,
          side: THREE.DoubleSide,
          emissive: 0x38bdf8,
          emissiveIntensity: 0.35,
          depthWrite: false,
        });
        im = new THREE.InstancedMesh(this.geoFirePlane, mat, cap);
        im.userData._capacity = cap;
        im.renderOrder = 4;
        im.frustumCulled = false;
        this.entityGroup.add(im);
        this._globalMobAirBubblePool = im;
      }
      im.count = airEntries.length;
    }

    if (effEntries.length > 0 || airEntries.length > 0) {
      this._updateMobEffectPools(performance.now() * 0.0022);
    }
  }

  _updateMobEffectPools(t) {
    const pos = this._tmpVec3;
    const sc = this._tmpVec3b;
    const q = this._tmpQuat;
    const eul = this._tmpEuler;
    const m4 = this._tmpMat4;

    if (this._globalMobEffectPool && this._mobEffectEntries.length > 0) {
      const im = this._globalMobEffectPool;
      const list = this._mobEffectEntries;
      for (let i = 0; i < list.length; i++) {
        const it = list[i];
        const p = it.rec?.grp?.position || it.rec?.curPos;
        const bx = p ? p.x : (Number(it.ent.pos?.[0]) || 0);
        const by = p ? p.y : (Number(it.ent.pos?.[1]) || 0);
        const bz = p ? p.z : (Number(it.ent.pos?.[2]) || 0);
        const ang = t * 2.4 + (it.orbIdx / Math.max(1, it.orbTotal)) * Math.PI * 2 + it.phase;
        const rad = 0.48 + Math.sin(t * 1.9 + it.phase) * 0.08;
        const yOff = 0.55 + ((t * 0.35 + it.orbIdx * 0.27) % 1.05);
        pos.set(bx + Math.cos(ang) * rad, by + yOff, bz + Math.sin(ang) * rad);
        eul.set(t * 1.5 + it.phase, ang, 0, 'YXZ');
        q.setFromEuler(eul);
        const sz = 0.11 + Math.sin(t * 3.5 + it.phase) * 0.025;
        sc.set(sz, sz, sz);
        m4.compose(pos, q, sc);
        im.setMatrixAt(i, m4);
      }
      im.instanceMatrix.needsUpdate = true;
    }

    if (this._globalMobAirBubblePool && this._mobAirBubbleEntries.length > 0) {
      const im = this._globalMobAirBubblePool;
      const list = this._mobAirBubbleEntries;
      const camQ = this.camera ? this.camera.quaternion : q.identity();
      for (let i = 0; i < list.length; i++) {
        const it = list[i];
        const p = it.rec?.grp?.position || it.rec?.curPos;
        const bx = p ? p.x : (Number(it.ent.pos?.[0]) || 0);
        const by = p ? p.y : (Number(it.ent.pos?.[1]) || 0);
        const bz = p ? p.z : (Number(it.ent.pos?.[2]) || 0);
        const frac = ((t * 0.55 + it.phase) % 1 + 1) % 1;
        const ang = it.bIdx * 2.09 + t * 1.8;
        pos.set(bx + Math.cos(ang) * 0.26, by + 1.15 + frac * 0.95, bz + Math.sin(ang) * 0.26);
        const sz = 0.18 + Math.sin(frac * Math.PI) * 0.06;
        sc.set(sz, sz, sz);
        m4.compose(pos, camQ, sc);
        im.setMatrixAt(i, m4);
      }
      im.instanceMatrix.needsUpdate = true;
    }
  }

  _disposeEndCrystalPools() {
    for (const field of ['_endCrystalShellInstanced', '_endCrystalCoreInstanced', '_crystalBeamOuterInstanced', '_crystalBeamInnerInstanced']) {
      if (this[field]) {
        this.entityGroup.remove(this[field]);
        this._disposeObject(this[field]);
        this[field] = null;
      }
    }
    this._endCrystalEntries = [];
    this._crystalBeamEntries = [];
  }

  _rebuildEndCrystalPools() {
    const crystals = [];
    const beams = [];
    for (const [eid, rec] of this._entityMeshes.entries()) {
      const grp = rec.grp;
      const meta = grp?.userData?.endCrystalPooled;
      if (!meta) continue;
      const pick = { entity: grp.userData.entity, entityIndex: grp.userData.entityIndex, eid };
      const entry = { grp, baseY: meta.baseY, pick };
      crystals.push(entry);
      if (meta.beamTarget) {
        beams.push({ entry, target: meta.beamTarget, pick });
      }
    }
    this._endCrystalEntries = crystals;
    this._crystalBeamEntries = beams;

    if (crystals.length === 0) {
      this._disposeEndCrystalPools();
      return;
    }

    const ensurePool = (field, count, mat, renderOrder = 0) => {
      let im = this[field];
      const cap = Math.max(4, nextPow2(count));
      if (!im || im.userData._capacity < count || (im.userData._capacity > 32 && count * 4 < im.userData._capacity)) {
        if (im) {
          this.entityGroup.remove(im);
          this._disposeObject(im);
        }
        im = new THREE.InstancedMesh(this.geoCube, mat, cap);
        im.userData._capacity = cap;
        im.frustumCulled = false;
        im.renderOrder = renderOrder;
        this.entityGroup.add(im);
        this[field] = im;
      }
      im.count = count;
      im.visible = count > 0;
      return im;
    };

    const shellMat = this._makeStdMat('end_crystal_glass', 1.0, {
      emissive: 0xd946ef, emissiveIntensity: 0.36,
      transparent: true, opacity: 0.78, depthWrite: false, side: THREE.DoubleSide,
    });
    const coreMat = this._makeStdMat('end_crystal_core', 1.0, {
      emissive: 0xe879f9, emissiveIntensity: 0.88,
    });

    const shellIM = ensurePool('_endCrystalShellInstanced', crystals.length * 2, shellMat, 3);
    const coreIM = ensurePool('_endCrystalCoreInstanced', crystals.length, coreMat, 2);
    const shellPicks = new Array(crystals.length * 2);
    const corePicks = new Array(crystals.length);
    for (let i = 0; i < crystals.length; i++) {
      shellPicks[i * 2] = crystals[i].pick;
      shellPicks[i * 2 + 1] = crystals[i].pick;
      corePicks[i] = crystals[i].pick;
    }
    shellIM.userData.entityList = shellPicks;
    coreIM.userData.entityList = corePicks;

    if (beams.length === 0) {
      if (this._crystalBeamOuterInstanced) this._crystalBeamOuterInstanced.visible = false;
      if (this._crystalBeamInnerInstanced) this._crystalBeamInnerInstanced.visible = false;
    } else {
      if (!this._crystalBeamOuterMat) {
        this._crystalBeamOuterMat = new THREE.MeshBasicMaterial({
          color: 0xf0abfc, transparent: true, opacity: 0.62, depthWrite: false, side: THREE.DoubleSide, forceSinglePass: true,
        });
        this._crystalBeamOuterMat.userData.shared = true;
      }
      if (!this._crystalBeamInnerMat) {
        this._crystalBeamInnerMat = new THREE.MeshBasicMaterial({
          color: 0xffffff, transparent: true, opacity: 0.90, depthWrite: false, side: THREE.DoubleSide, forceSinglePass: true,
        });
        this._crystalBeamInnerMat.userData.shared = true;
      }
      const bOutIM = ensurePool('_crystalBeamOuterInstanced', beams.length, this._crystalBeamOuterMat, 4);
      const bInIM = ensurePool('_crystalBeamInnerInstanced', beams.length, this._crystalBeamInnerMat, 4);
      const beamPicks = beams.map((b) => b.pick);
      bOutIM.userData.entityList = beamPicks;
      bInIM.userData.entityList = beamPicks;
    }

    this._updateEndCrystalPools(performance.now() * 0.0022);
  }

  _updateEndCrystalPools(t) {
    const crystals = this._endCrystalEntries;
    if (!crystals.length || !this._endCrystalShellInstanced || !this._endCrystalCoreInstanced) return;
    const pos = this._tmpVec3;
    const sc = this._tmpVec3b;
    const q = new THREE.Quaternion();
    const eul = new THREE.Euler();
    const m4 = new THREE.Matrix4();
    const bob = Math.sin(t * 2.2) * 0.14;

    for (let i = 0; i < crystals.length; i++) {
      const c = crystals[i];
      const gp = c.grp.position;
      const cy = gp.y + c.baseY + bob;
      pos.set(gp.x, cy, gp.z);

      eul.set(Math.PI / 4 + t * 0.7, t * 1.4, Math.PI / 4);
      q.setFromEuler(eul);
      sc.set(0.68, 0.68, 0.68);
      m4.compose(pos, q, sc);
      this._endCrystalShellInstanced.setMatrixAt(i * 2, m4);

      eul.set(Math.PI / 3, -t * 1.9, t * 0.9);
      q.setFromEuler(eul);
      sc.set(0.54, 0.54, 0.54);
      m4.compose(pos, q, sc);
      this._endCrystalShellInstanced.setMatrixAt(i * 2 + 1, m4);

      eul.set(Math.PI / 4, t * 2.6, 0);
      q.setFromEuler(eul);
      sc.set(0.32, 0.32, 0.32);
      m4.compose(pos, q, sc);
      this._endCrystalCoreInstanced.setMatrixAt(i, m4);
    }
    this._endCrystalShellInstanced.instanceMatrix.needsUpdate = true;
    this._endCrystalCoreInstanced.instanceMatrix.needsUpdate = true;

    const beams = this._crystalBeamEntries;
    if (beams.length && this._crystalBeamOuterInstanced && this._crystalBeamInnerInstanced) {
      const upVec = new THREE.Vector3(0, 1, 0);
      const dir = new THREE.Vector3();
      const orig = new THREE.Vector3();
      const tgt = new THREE.Vector3();
      for (let i = 0; i < beams.length; i++) {
        const b = beams[i];
        const gp = b.entry.grp.position;
        orig.set(gp.x, gp.y + b.entry.baseY + bob, gp.z);
        tgt.set(b.target[0] + 0.5, b.target[1] + 0.5, b.target[2] + 0.5);
        dir.subVectors(tgt, orig);
        const len = Math.max(0.1, dir.length());
        pos.addVectors(orig, tgt).multiplyScalar(0.5);
        q.setFromUnitVectors(upVec, dir.normalize());

        sc.set(0.28, len, 0.28);
        m4.compose(pos, q, sc);
        this._crystalBeamOuterInstanced.setMatrixAt(i, m4);

        sc.set(0.10, len, 0.10);
        m4.compose(pos, q, sc);
        this._crystalBeamInnerInstanced.setMatrixAt(i, m4);
      }
      this._crystalBeamOuterInstanced.instanceMatrix.needsUpdate = true;
      this._crystalBeamInnerInstanced.instanceMatrix.needsUpdate = true;
      if (this._crystalBeamOuterMat) {
        this._crystalBeamOuterMat.opacity = 0.44 + 0.26 * (0.5 + 0.5 * Math.sin(t * 5.0));
      }
    }
  }

  _disposeStaticMobSuperBatch() {
    for (const field of ['_staticMobAtlasMesh', '_staticMobCutoutAtlasMesh', '_staticMobBasicMesh']) {
      if (this[field]) {
        this.entityGroup.remove(this[field]);
        this._disposeObject(this[field]);
        this[field] = null;
      }
    }
  }

  _disposeDynamicMobAtlasBatch() {
    for (const field of ['_dynMobAtlasMesh', '_dynMobCutoutAtlasMesh', '_dynMobBasicMesh']) {
      if (this[field]) {
        this.entityGroup.remove(this[field]);
        this._disposeObject(this[field]);
        this[field] = null;
      }
    }
    this._dynMobBuckets = [];
    this._dynMobFaceEntitySpans = [];
  }

  /**
   * W15-GL1: Cross-Mob Static Entity Atlas Super-Batch.
   * Merges all stationary opaque entityAtlas sub-geometries across ALL idle singleton/small-count mobs
   * into ONE shared `_staticMobAtlasMesh` (+ 1 optional `_staticMobCutoutAtlasMesh` for cutout ribcages
   * + 1 optional `_staticMobBasicMesh` for fullbright static eyes/details), preserving 100% raycast picking via `faceEntitySpans`.
   */
  _rebuildStaticMobSuperBatch() {
    this._disposeStaticMobSuperBatch();
    this._disposeDynamicMobAtlasBatch();
    if (!this.entityAtlas || !this._entityMeshes.size) return;

    // W19-GL3: Unified entityAtlas with per-vertex `aEmissive` eliminates `_staticMobBasicMesh` & `_dynMobBasicMesh`!
    const opaqueMat = this._makeEntityAtlasMat({ useVertexEmissive: true });
    const cutoutMat = this._makeEntityAtlasMat({ cutout: true, side: THREE.DoubleSide, useVertexEmissive: true });

    const buckets = [
      { key: '_staticMobAtlasMesh', mat: opaqueMat, hasUv: true, castShadow: true, receiveShadow: true, items: [], totalVerts: 0 },
      { key: '_staticMobCutoutAtlasMesh', mat: cutoutMat, hasUv: true, castShadow: true, receiveShadow: true, items: [], totalVerts: 0 },
    ];

    const restoreVis = (node) => {
      if (node.userData?._superBatched) {
        node.visible = true;
        node.userData._superBatched = false;
      }
      if (node.userData?._dynBatched) {
        node.visible = true;
        node.userData._dynBatched = false;
      }
      const ch = node.children;
      for (let i = 0; i < ch.length; i++) restoreVis(ch[i]);
    };

    const paused = !this._isPlaying;

    for (const [eid, rec] of this._entityMeshes.entries()) {
      const grp = rec.grp;
      if (!grp) continue;
      // Restore visibility first on any previously static- or dynamic-batched child/descendant
      restoreVis(grp);
      const ent = grp.userData?.entity;
      if (!ent) continue;
      const et = resolveEntityType(ent);
      const isCartEnt = et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart' || et === 'furnace_minecart';
      const isStaticMob = et === 'mob' && !!grp.userData._idleMerged;
      const isStaticMergedEntity = isCartEnt || et === 'end_crystal' || et === 'fishing_bobber' || et === 'arrow' || et === 'spectral_arrow' || et === 'trident' || et === 'firework_rocket' || et === 'boat' || et === 'chest_boat' || et === 'armor_stand' || et === 'small_fireball' || et === 'dragon_fireball' || et === 'evoker_fangs';
      if (!isStaticMob && !isStaticMergedEntity) continue;
      // Exclude entities whose root group itself rotates/shakes every frame!
      if (grp.userData.isDroppedItem || grp.userData.curingShake || grp.userData.striderShiver || grp.userData.shulkerBullet) continue;
      const vel = ent.vel || ent.velocity;
      const speed = Array.isArray(vel) ? Math.hypot(Number(vel[0]) || 0, Number(vel[1]) || 0, Number(vel[2]) || 0) : 0;
      // W19-GL3: On paused GT 0, only promote moving entities to `_dynMobAtlasMesh` if `!paused || speed > 0.25`!
      if (paused) {
        if (speed > 0.25) continue;
      } else {
        if ((rec.horizSpeed || 0) > 0.004 || rec.prevPos.distanceToSquared(rec.curPos) > 1e-8) continue;
        if (speed > 1e-3) continue;
      }

      grp.updateMatrixWorld(true);
      for (let ci = 0; ci < grp.children.length; ci++) {
        const ch = grp.children[ci];
        if (!ch.isMesh || !ch.geometry || ch.geometry.index) continue;
        if (ch.userData?.isGlowingOutline) continue;
        const g = ch.geometry;
        if (!g.attributes?.position || !g.attributes?.normal || !g.attributes?.color) continue;
        for (let bi = 0; bi < buckets.length; bi++) {
          const bkt = buckets[bi];
          if (ch.material === bkt.mat && (!bkt.hasUv || g.attributes.uv)) {
            bkt.items.push({
              mesh: ch,
              geo: g,
              worldMat: ch.matrixWorld.clone(),
              entity: ent,
              entityIndex: grp.userData.entityIndex,
              eid,
            });
            bkt.totalVerts += g.attributes.position.count;
            break;
          }
        }
      }
    }

    const tmpP = this._tmpVec3;
    const tmpN = this._tmpVec3b;
    const normMat = new THREE.Matrix3();

    for (let bi = 0; bi < buckets.length; bi++) {
      const bkt = buckets[bi];
      // Only super-batch when 2+ separate mobs/meshes share this material bucket!
      if (bkt.items.length < 2 || bkt.totalVerts === 0) continue;

      const posArr = new Float32Array(bkt.totalVerts * 3);
      const normArr = new Float32Array(bkt.totalVerts * 3);
      const colArr = new Float32Array(bkt.totalVerts * 3);
      const emArr = new Float32Array(bkt.totalVerts * 3);
      const uvArr = bkt.hasUv ? new Float32Array(bkt.totalVerts * 2) : null;
      const faceEntitySpans = [];
      let vOff = 0;

      for (let ii = 0; ii < bkt.items.length; ii++) {
        const it = bkt.items[ii];
        const g = it.geo;
        const gPos = g.attributes.position.array;
        const gNorm = g.attributes.normal.array;
        const gCol = g.attributes.color.array;
        const gEm = g.attributes.aEmissive ? g.attributes.aEmissive.array : null;
        const gUv = bkt.hasUv ? g.attributes.uv.array : null;
        const vc = g.attributes.position.count;
        const m = it.worldMat;
        normMat.getNormalMatrix(m);
        for (let i = 0; i < vc; i++) {
          const s3 = i * 3;
          const p3 = (vOff + i) * 3;
          tmpP.set(gPos[s3], gPos[s3 + 1], gPos[s3 + 2]).applyMatrix4(m);
          posArr[p3] = tmpP.x;
          posArr[p3 + 1] = tmpP.y;
          posArr[p3 + 2] = tmpP.z;
          tmpN.set(gNorm[s3], gNorm[s3 + 1], gNorm[s3 + 2]).applyMatrix3(normMat).normalize();
          normArr[p3] = tmpN.x;
          normArr[p3 + 1] = tmpN.y;
          normArr[p3 + 2] = tmpN.z;
          colArr[p3] = gCol[s3];
          colArr[p3 + 1] = gCol[s3 + 1];
          colArr[p3 + 2] = gCol[s3 + 2];
          if (gEm) {
            emArr[p3] = gEm[s3];
            emArr[p3 + 1] = gEm[s3 + 1];
            emArr[p3 + 2] = gEm[s3 + 2];
          }
          if (uvArr && gUv) {
            const s2 = i * 2;
            const p2 = (vOff + i) * 2;
            uvArr[p2] = gUv[s2];
            uvArr[p2 + 1] = gUv[s2 + 1];
          }
        }
        vOff += vc;
        faceEntitySpans.push({ triEnd: vOff / 3, entity: it.entity, entityIndex: it.entityIndex, eid: it.eid });
        it.mesh.visible = false;
        it.mesh.userData._superBatched = true;
      }

      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.BufferAttribute(posArr, 3));
      geo.setAttribute('normal', new THREE.BufferAttribute(normArr, 3));
      if (uvArr) geo.setAttribute('uv', new THREE.BufferAttribute(uvArr, 2));
      geo.setAttribute('color', new THREE.BufferAttribute(colArr, 3));
      geo.setAttribute('aEmissive', new THREE.BufferAttribute(emArr, 3));
      geo.computeBoundingBox();
      geo.computeBoundingSphere();
      geo.userData.disposeGeo = true;

      const superMesh = new THREE.Mesh(geo, bkt.mat);
      superMesh.castShadow = bkt.castShadow;
      superMesh.receiveShadow = bkt.receiveShadow;
      superMesh.frustumCulled = false;
      superMesh.userData.faceEntitySpans = faceEntitySpans;
      superMesh.userData.isStaticMobSuperBatch = true;
      this.entityGroup.add(superMesh);
      this[bkt.key] = superMesh;
    }

    // W18-GL1 + W19-GL3: Collapse all remaining moving/animated entityAtlas parts into ONE dynamic mesh per pass!
    this._rebuildDynamicMobAtlasBatch();
  }

  _rebuildDynamicMobAtlasBatch() {
    this._disposeDynamicMobAtlasBatch();
    if (!this.entityAtlas || !this._entityMeshes.size) return;

    const opaqueMat = this._makeEntityAtlasMat({ useVertexEmissive: true });
    const cutoutMat = this._makeEntityAtlasMat({ cutout: true, side: THREE.DoubleSide, useVertexEmissive: true });

    const buckets = [
      { key: '_dynMobAtlasMesh', mat: opaqueMat, hasUv: true, castShadow: true, receiveShadow: true, items: [], totalVerts: 0 },
      { key: '_dynMobCutoutAtlasMesh', mat: cutoutMat, hasUv: true, castShadow: false, receiveShadow: true, items: [], totalVerts: 0 },
    ];

    const collect = (node, grp, ent, entityIndex, eid) => {
      if (node.isMesh && node.visible && !node.userData?._superBatched && !node.userData?._dynBatched && !node.userData?.isGlowingOutline) {
        const g = node.geometry;
        if (g && !g.index && g.attributes?.position && g.attributes?.normal && g.attributes?.color) {
          for (let bi = 0; bi < buckets.length; bi++) {
            const bkt = buckets[bi];
            if (node.material === bkt.mat && (!bkt.hasUv || g.attributes.uv)) {
              bkt.items.push({
                mesh: node,
                grp,
                geo: g,
                entity: ent,
                entityIndex,
                eid,
              });
              bkt.totalVerts += g.attributes.position.count;
              return;
            }
          }
        }
      }
      const ch = node.children;
      for (let i = 0; i < ch.length; i++) collect(ch[i], grp, ent, entityIndex, eid);
    };

    for (const [eid, rec] of this._entityMeshes.entries()) {
      const grp = rec.grp;
      if (!grp || !grp.userData?.entity) continue;
      collect(grp, grp, grp.userData.entity, grp.userData.entityIndex, eid);
    }

    for (let bi = 0; bi < buckets.length; bi++) {
      const bkt = buckets[bi];
      if (bkt.items.length < 2 || bkt.totalVerts === 0) continue;

      const posArr = new Float32Array(bkt.totalVerts * 3);
      const normArr = new Float32Array(bkt.totalVerts * 3);
      const colArr = new Float32Array(bkt.totalVerts * 3);
      const emArr = new Float32Array(bkt.totalVerts * 3);
      const uvArr = bkt.hasUv ? new Float32Array(bkt.totalVerts * 2) : null;
      const faceEntitySpans = [];
      const dynItems = [];
      const uniqueGrps = [];
      const seenGrps = new Set();
      let vOff = 0;

      for (let ii = 0; ii < bkt.items.length; ii++) {
        const it = bkt.items[ii];
        const g = it.geo;
        const gPos = g.attributes.position.array;
        const gNorm = g.attributes.normal.array;
        const gCol = g.attributes.color.array;
        const gEm = g.attributes.aEmissive ? g.attributes.aEmissive.array : null;
        const gUv = bkt.hasUv ? g.attributes.uv.array : null;
        const vc = g.attributes.position.count;

        colArr.set(gCol.subarray(0, vc * 3), vOff * 3);
        if (gEm) emArr.set(gEm.subarray(0, vc * 3), vOff * 3);
        if (uvArr && gUv) uvArr.set(gUv.subarray(0, vc * 2), vOff * 2);

        dynItems.push({ mesh: it.mesh, gPos, gNorm, vc, vOff });
        if (!seenGrps.has(it.grp)) {
          seenGrps.add(it.grp);
          uniqueGrps.push(it.grp);
        }
        vOff += vc;
        faceEntitySpans.push({ triEnd: vOff / 3, entity: it.entity, entityIndex: it.entityIndex, eid: it.eid });
        it.mesh.visible = false;
        it.mesh.userData._dynBatched = true;
      }

      const geo = new THREE.BufferGeometry();
      const posAttr = new THREE.BufferAttribute(posArr, 3);
      posAttr.setUsage(THREE.DynamicDrawUsage);
      const normAttr = new THREE.BufferAttribute(normArr, 3);
      normAttr.setUsage(THREE.DynamicDrawUsage);
      geo.setAttribute('position', posAttr);
      geo.setAttribute('normal', normAttr);
      if (uvArr) geo.setAttribute('uv', new THREE.BufferAttribute(uvArr, 2));
      geo.setAttribute('color', new THREE.BufferAttribute(colArr, 3));
      geo.setAttribute('aEmissive', new THREE.BufferAttribute(emArr, 3));
      geo.boundingBox = new THREE.Box3();
      geo.boundingSphere = new THREE.Sphere();
      geo.userData.disposeGeo = true;

      const dynMesh = new THREE.Mesh(geo, bkt.mat);
      dynMesh.castShadow = bkt.castShadow;
      dynMesh.receiveShadow = bkt.receiveShadow;
      dynMesh.frustumCulled = false;
      dynMesh.userData.faceEntitySpans = faceEntitySpans;
      dynMesh.userData.isDynamicMobAtlasBatch = true;
      this.entityGroup.add(dynMesh);
      this[bkt.key] = dynMesh;

      if (bkt.key === '_dynMobAtlasMesh') {
        this._dynMobFaceEntitySpans = faceEntitySpans;
      }
      this._dynMobBuckets.push({
        geo,
        posAttr,
        normAttr,
        posArr,
        normArr,
        dynItems,
        uniqueGrps,
      });
    }

    if (this._dynMobBuckets.length > 0) {
      this._updateDynamicMobAtlasBatch();
    }
  }

  _updateDynamicMobAtlasBatch() {
    const list = this._dynMobBuckets;
    if (!list || !list.length) return;
    const normMat = new THREE.Matrix3();
    for (let bi = 0; bi < list.length; bi++) {
      const b = list[bi];
      const grps = b.uniqueGrps;
      for (let gi = 0; gi < grps.length; gi++) {
        grps[gi].updateMatrixWorld(true);
      }
      const posArr = b.posArr;
      const normArr = b.normArr;
      const items = b.dynItems;
      let minX = Infinity, minY = Infinity, minZ = Infinity;
      let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;

      for (let ii = 0; ii < items.length; ii++) {
        const it = items[ii];
        const e = it.mesh.matrixWorld.elements;
        const m0 = e[0], m1 = e[1], m2 = e[2];
        const m4 = e[4], m5 = e[5], m6 = e[6];
        const m8 = e[8], m9 = e[9], m10 = e[10];
        const m12 = e[12], m13 = e[13], m14 = e[14];
        normMat.getNormalMatrix(it.mesh.matrixWorld);
        const ne = normMat.elements;
        const n0 = ne[0], n1 = ne[1], n2 = ne[2];
        const n3 = ne[3], n4 = ne[4], n5 = ne[5];
        const n6 = ne[6], n7 = ne[7], n8 = ne[8];

        const gPos = it.gPos;
        const gNorm = it.gNorm;
        const vc = it.vc;
        const base3 = it.vOff * 3;

        for (let i = 0; i < vc; i++) {
          const s3 = i * 3;
          const p3 = base3 + s3;
          const vx = gPos[s3], vy = gPos[s3 + 1], vz = gPos[s3 + 2];
          const px = m0 * vx + m4 * vy + m8 * vz + m12;
          const py = m1 * vx + m5 * vy + m9 * vz + m13;
          const pz = m2 * vx + m6 * vy + m10 * vz + m14;
          posArr[p3] = px;
          posArr[p3 + 1] = py;
          posArr[p3 + 2] = pz;
          if (px < minX) minX = px; if (px > maxX) maxX = px;
          if (py < minY) minY = py; if (py > maxY) maxY = py;
          if (pz < minZ) minZ = pz; if (pz > maxZ) maxZ = pz;

          const nx0 = gNorm[s3], ny0 = gNorm[s3 + 1], nz0 = gNorm[s3 + 2];
          let rnx = n0 * nx0 + n3 * ny0 + n6 * nz0;
          let rny = n1 * nx0 + n4 * ny0 + n7 * nz0;
          let rnz = n2 * nx0 + n5 * ny0 + n8 * nz0;
          const nLen = Math.hypot(rnx, rny, rnz) || 1;
          normArr[p3] = rnx / nLen;
          normArr[p3 + 1] = rny / nLen;
          normArr[p3 + 2] = rnz / nLen;
        }
      }

      b.posAttr.needsUpdate = true;
      b.normAttr.needsUpdate = true;
      if (Number.isFinite(minX)) {
        b.geo.boundingBox.min.set(minX, minY, minZ);
        b.geo.boundingBox.max.set(maxX, maxY, maxZ);
        b.geo.boundingBox.getBoundingSphere(b.geo.boundingSphere);
      }
    }
  }

  _disposeInstancedMinecartBatch(batch) {
    if (!batch) return;
    if (batch.hullMesh) {
      this.entityGroup.remove(batch.hullMesh);
      this._disposeObject(batch.hullMesh);
    }
    if (batch.payloadMesh) {
      this.entityGroup.remove(batch.payloadMesh);
      this._disposeObject(batch.payloadMesh);
    }
  }

  _disposeInstancedMobBatch(batch) {
    if (!batch) return;
    for (let i = 0; i < batch.meshes.length; i++) {
      const m = batch.meshes[i].mesh;
      this.entityGroup.remove(m);
      this._disposeObject(m);
    }
  }

  _buildInstancedMobBatch(bucketKey, entries, allStationary = false) {
    const sampleEnt = entries[0].ent;
    const proto = this._buildEntityMesh({
      ...sampleEnt,
      pos: [0, 0, 0],
      vel: [0, 0, 0],
      _forInstancedBatch: true,
      _mergeStaticLimbs: !!allStationary,
    });
    if (!proto) return null;
    if (this._isAnimatedEntityGroup(proto)) {
      this._disposeObject(proto);
      return null;
    }
    const rootScale = proto.scale.clone();
    proto.scale.set(1, 1, 1);
    proto.position.set(0, 0, 0);
    proto.rotation.set(0, 0, 0);
    proto.updateMatrixWorld(true);

    const swingLimbs = proto.userData?.swingLimbs || [];
    const limbPivotToIdx = new Map();
    const limbSpecs = [];
    for (let li = 0; li < swingLimbs.length; li++) {
      const lb = swingLimbs[li];
      limbPivotToIdx.set(lb.pivot, li);
      limbSpecs.push({
        pivotPos: lb.pivot.position.clone(),
        sign: lb.sign,
        amp: lb.amp,
        axis: lb.axis || 'x',
        baseRot: lb.baseRot || 0,
      });
    }

    const partGroups = new Map();
    const invPivot = new THREE.Matrix4();
    proto.traverse((obj) => {
      if (!obj.isMesh || !obj.geometry || !obj.material) return;
      let limbIdx = -1;
      let limbPivot = null;
      let p = obj.parent;
      while (p && p !== proto) {
        if (limbPivotToIdx.has(p)) {
          limbIdx = limbPivotToIdx.get(p);
          limbPivot = p;
          break;
        }
        p = p.parent;
      }
      let localMat;
      if (limbPivot) {
        invPivot.copy(limbPivot.matrixWorld).invert();
        localMat = new THREE.Matrix4().multiplyMatrices(invPivot, obj.matrixWorld);
      } else {
        localMat = obj.matrixWorld.clone();
      }
      const matKey = Array.isArray(obj.material)
        ? obj.material.map((m) => m.uuid).join(',')
        : obj.material.uuid;
      const gKey = `${obj.geometry.uuid}|${matKey}|${obj.castShadow ? 1 : 0}|${obj.receiveShadow ? 1 : 0}|${obj.renderOrder | 0}`;
      let pg = partGroups.get(gKey);
      if (!pg) {
        pg = {
          geo: obj.geometry,
          mat: obj.material,
          castShadow: obj.castShadow,
          receiveShadow: obj.receiveShadow,
          renderOrder: obj.renderOrder | 0,
          parts: [],
        };
        partGroups.set(gKey, pg);
      }
      pg.parts.push({ limbIdx, localMat });
    });

    const meshes = [];
    const n = entries.length;
    const capacity = nextPow2(Math.max(4, n));
    for (const pg of partGroups.values()) {
      const k = pg.parts.length;
      const im = new THREE.InstancedMesh(pg.geo, pg.mat, capacity * k);
      im.count = n * k;
      im.castShadow = pg.castShadow;
      im.receiveShadow = pg.receiveShadow;
      im.renderOrder = pg.renderOrder;
      im.frustumCulled = false;
      const entityList = new Array(capacity * k);
      for (let mi = 0; mi < n; mi++) {
        const meta = { entity: entries[mi].ent, entityIndex: entries[mi].entityIndex, eid: entries[mi].eid };
        for (let pi = 0; pi < k; pi++) {
          entityList[mi * k + pi] = meta;
        }
      }
      im.userData.entityList = entityList;
      this.entityGroup.add(im);
      meshes.push({ mesh: im, parts: pg.parts });
    }
    return { bucketKey, capacity, rootScale, limbSpecs, meshes, entries, allStationary: !!allStationary };
  }

  _writeInstancedMobMatrices(alpha, forceAll = false) {
    let anyMoved = false;
    const pos = this._tmpVec3;
    const quat = this._tmpQuat;
    const euler = this._tmpEuler;
    const limbQ = this._tmpQuat2;
    const unitSc = this._tmpScale;
    const rootMat = this._tmpMat4;
    const partMat = this._tmpMat4b;
    const pivotMat = this._tmpMat4c;
    const pivotRot = this._tmpEuler2;

    for (const batch of this._instancedMobs.values()) {
      let batchDirty = forceAll;
      const list = batch.entries;
      const limbSpecs = batch.limbSpecs;
      if (!forceAll) {
        for (let mi = 0; mi < list.length; mi++) {
          const it = list[mi];
          if (
            it.prevPos.distanceToSquared(it.curPos) > 1e-8 ||
            Math.abs(it.curYaw - it.prevYaw) > 1e-5 ||
            (it.horizSpeed || 0) > 0.004 ||
            Math.abs(it.limbSwing || 0) > 1e-3
          ) {
            batchDirty = true;
            break;
          }
        }
      }
      if (!batchDirty) continue;
      anyMoved = true;

      for (let mi = 0; mi < list.length; mi++) {
        const it = list[mi];
        pos.lerpVectors(it.prevPos, it.curPos, alpha);
        let dYaw = it.curYaw - it.prevYaw;
        while (dYaw > Math.PI) dYaw -= Math.PI * 2;
        while (dYaw < -Math.PI) dYaw += Math.PI * 2;
        const yaw = it.prevYaw + dYaw * alpha;
        euler.set(0, yaw, 0, 'YXZ');
        quat.setFromEuler(euler);
        rootMat.compose(pos, quat, batch.rootScale);

        let swing = 0;
        const spd = it.horizSpeed || 0;
        if (spd > 0.004) {
          const ph = it.prevWalkPhase + (it.walkPhase - it.prevWalkPhase) * alpha;
          swing = Math.sin(ph) * Math.min(1.0, spd * 4.2);
          it.limbSwing = swing;
        } else if (Math.abs(it.limbSwing || 0) > 1e-3) {
          it.limbSwing *= 0.65;
          if (Math.abs(it.limbSwing) < 1e-3) it.limbSwing = 0;
          swing = it.limbSwing;
        }

        for (let gi = 0; gi < batch.meshes.length; gi++) {
          const g = batch.meshes[gi];
          const parts = g.parts;
          const k = parts.length;
          for (let pi = 0; pi < k; pi++) {
            const part = parts[pi];
            if (part.limbIdx >= 0 && limbSpecs[part.limbIdx]) {
              const ls = limbSpecs[part.limbIdx];
              if (ls.axis === 'y') {
                pivotRot.set(0, ls.baseRot + swing * ls.sign * ls.amp, 0, 'XYZ');
              } else {
                pivotRot.set(swing * ls.sign * ls.amp, 0, 0, 'XYZ');
              }
              limbQ.setFromEuler(pivotRot);
              unitSc.set(1, 1, 1);
              pivotMat.compose(ls.pivotPos, limbQ, unitSc);
              partMat.multiplyMatrices(rootMat, pivotMat).multiply(part.localMat);
            } else {
              partMat.multiplyMatrices(rootMat, part.localMat);
            }
            g.mesh.setMatrixAt(mi * k + pi, partMat);
          }
        }
      }
      for (let gi = 0; gi < batch.meshes.length; gi++) {
        batch.meshes[gi].mesh.instanceMatrix.needsUpdate = true;
      }
    }
    return anyMoved;
  }

  _updateEntities(entities) {
    this.lastEntities = entities || [];
    let entitiesChanged = false;
    const activeEntityIds = this._activeEntityIds;
    activeEntityIds.clear();
    let hasSpinning = false;
    const a = this._tickAlpha;

    // Pass 1: Partition minecarts & non-animated mobs into instancing buckets (zero-GC reusable scratch Maps!)
    const cartBuckets = this._cartBuckets;
    const mobBuckets = this._mobBuckets;
    const individualIndices = this._individualEntities;
    cartBuckets.clear();
    mobBuckets.clear();
    individualIndices.length = 0;

    for (let i = 0; i < this.lastEntities.length; i++) {
      const ent = this.lastEntities[i];
      const eid = ent.id !== undefined && ent.id !== null ? String(ent.id) : `__idx_${i}`;
      activeEntityIds.add(eid);
      const et = resolveEntityType(ent);
      const isCart = et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart' || et === 'furnace_minecart';
      if (isCart) {
        const variant = ent.variant || (
          et === 'hopper_minecart' ? 'hopper'
            : et === 'chest_minecart' ? 'chest'
              : et === 'tnt_minecart' ? 'tnt'
                : et === 'furnace_minecart' ? 'furnace'
                  : 'normal'
        );
        const lateTntFuse = variant === 'tnt' && typeof ent.fuse === 'number' && ent.fuse >= 0 && ent.fuse <= 10;
        if (lateTntFuse) {
          individualIndices.push({ i, eid, ent });
          continue;
        }
        const flash = variant === 'tnt' && typeof ent.fuse === 'number' && Math.floor(ent.fuse / 5) % 2 === 0;
        const fuelLit = variant === 'furnace' && (Number(ent.fuel || 0) > 0 || !!ent.lit);
        const cargoTier = getMinecartCargoTier(ent, variant);
        const bKey = `${variant}:${cargoTier}|${flash ? 1 : 0}|${fuelLit ? 1 : 0}`;
        let list = cartBuckets.get(bKey);
        if (!list) { list = []; cartBuckets.set(bKey, list); }
        list.push({ i, eid, ent, variant, flash, fuelLit, cargoTier });
      } else if (
        et === 'mob' &&
        !NON_INSTANCED_ANIM_MOBS.has(String(ent.mob || 'sheep').toLowerCase()) &&
        !(String(ent.mob || '').toLowerCase() === 'strider' && (ent.strider_shivering || ent.cold || ent.shivering))
      ) {
        const mKey = entitySig(ent);
        let list = mobBuckets.get(mKey);
        if (!list) { list = []; mobBuckets.set(mKey, list); }
        list.push({ i, eid, ent });
      } else {
        individualIndices.push({ i, eid, ent });
      }
    }

    const instancedIds = this._instancedIds;
    const activeCartBuckets = this._activeCartBuckets;
    const activeMobBuckets = this._activeMobBuckets;
    instancedIds.clear();
    activeCartBuckets.clear();
    activeMobBuckets.clear();

    const makeTrackEntry = (eid, ent, entityIndex, ex, ny, ez, targetYaw, targetPitch) => {
      const prevInst = this._instancedEntityPrevState.get(eid);
      const prevInd = prevInst ? null : this._entityMeshes.get(eid);
      const prev = prevInst || prevInd;
      if (prevInst && prevInst.prevPos && prevInst.curPos) {
        const dx = ex - prevInst.curPos.x;
        const dy = ny - prevInst.curPos.y;
        const dz = ez - prevInst.curPos.z;
        const distSq = dx * dx + dy * dy + dz * dz;
        if (distSq > 12.25) {
          prevInst.prevPos.set(ex, ny, ez);
          prevInst.curPos.set(ex, ny, ez);
          prevInst.horizSpeed = 0;
          prevInst.prevWalkPhase = 0;
          prevInst.walkPhase = 0;
        } else {
          prevInst.prevPos.copy(prevInst.curPos);
          prevInst.curPos.set(ex, ny, ez);
          const hDist = Math.hypot(dx, dz);
          prevInst.horizSpeed = hDist;
          prevInst.prevWalkPhase = prevInst.walkPhase || 0;
          prevInst.walkPhase = prevInst.prevWalkPhase + hDist * 3.8;
        }
        prevInst.prevYaw = prevInst.curYaw ?? (targetYaw ?? 0);
        prevInst.curYaw = targetYaw !== null ? targetYaw : prevInst.prevYaw;
        prevInst.prevPitch = prevInst.curPitch ?? (targetPitch ?? 0);
        prevInst.curPitch = targetPitch !== null ? targetPitch : prevInst.prevPitch;
        prevInst.ent = ent;
        prevInst.entityIndex = entityIndex;
        return prevInst;
      }
      let prevPos, curPos, prevYaw, curYaw, prevPitch, curPitch, prevWalkPhase, walkPhase, horizSpeed, limbSwing;
      if (prev && prev.curPos) {
        const dx = ex - prev.curPos.x;
        const dy = ny - prev.curPos.y;
        const dz = ez - prev.curPos.z;
        const distSq = dx * dx + dy * dy + dz * dz;
        if (distSq > 12.25) {
          prevPos = new THREE.Vector3(ex, ny, ez);
          curPos = new THREE.Vector3(ex, ny, ez);
          horizSpeed = 0;
          prevWalkPhase = 0;
          walkPhase = 0;
        } else {
          prevPos = prev.curPos.clone();
          curPos = new THREE.Vector3(ex, ny, ez);
          const hDist = Math.hypot(dx, dz);
          horizSpeed = hDist;
          prevWalkPhase = prev.walkPhase || 0;
          walkPhase = prevWalkPhase + hDist * 3.8;
        }
        prevYaw = prev.curYaw ?? (targetYaw ?? 0);
        curYaw = targetYaw !== null ? targetYaw : prevYaw;
        prevPitch = prev.curPitch ?? (targetPitch ?? 0);
        curPitch = targetPitch !== null ? targetPitch : prevPitch;
        limbSwing = prev.limbSwing || 0;
      } else {
        prevPos = new THREE.Vector3(ex, ny, ez);
        curPos = new THREE.Vector3(ex, ny, ez);
        prevYaw = targetYaw ?? 0;
        curYaw = targetYaw ?? 0;
        prevPitch = targetPitch ?? 0;
        curPitch = targetPitch ?? 0;
        prevWalkPhase = 0;
        walkPhase = 0;
        horizSpeed = 0;
        limbSwing = 0;
      }
      const entry = {
        eid, ent, entityIndex,
        prevPos, curPos, prevYaw, curYaw, prevPitch, curPitch,
        prevWalkPhase, walkPhase, horizSpeed, limbSwing,
      };
      this._instancedEntityPrevState.set(eid, entry);
      return entry;
    };

    // Pass 2: Build/update InstancedMesh minecart batches (count >= 2); small stationary batches (<= 6) fold into _staticMobAtlasMesh!
    const hullQ = this._tmpQuat2.setFromAxisAngle(this._tmpVec3b.set(0, 1, 0), Math.PI / 2);
    const scOne = this._tmpScale.set(1, 1, 1);
    for (const [bKey, rawList] of cartBuckets.entries()) {
      if (rawList.length < 2) {
        individualIndices.push({ i: rawList[0].i, eid: rawList[0].eid, ent: rawList[0].ent });
        continue;
      }
      const { variant, flash, fuelLit, cargoTier } = rawList[0];
      let allCartsStationary = !flash && !fuelLit && rawList.length <= 6;
      const entries = new Array(rawList.length);
      for (let k = 0; k < rawList.length; k++) {
        const r = rawList[k];
        const [ex, ey, ez] = r.ent.pos || [0, 0, 0];
        const ori = this._getMinecartOrientation(r.ent);
        const entry = makeTrackEntry(r.eid, r.ent, r.i, ex, ey + ori.yLift, ez, ori.yaw, ori.pitch);
        if (allCartsStationary) {
          const vel = r.ent.vel || r.ent.velocity;
          if (Array.isArray(vel) && ((Number(vel[0]) || 0) ** 2 + (Number(vel[1]) || 0) ** 2 + (Number(vel[2]) || 0) ** 2) > 1e-6) {
            allCartsStationary = false;
          } else if ((entry.horizSpeed || 0) > 0.004 || entry.prevPos.distanceToSquared(entry.curPos) > 1e-8) {
            allCartsStationary = false;
          }
        }
        entries[k] = entry;
      }
      if (allCartsStationary) {
        for (let k = 0; k < rawList.length; k++) {
          individualIndices.push({ i: rawList[k].i, eid: rawList[k].eid, ent: rawList[k].ent });
        }
        continue;
      }
      activeCartBuckets.add(bKey);
      for (let k = 0; k < rawList.length; k++) instancedIds.add(rawList[k].eid);

      let batch = this._instancedMinecarts.get(bKey);
      if (!batch || batch.capacity < entries.length) {
        if (batch) this._disposeInstancedMinecartBatch(batch);
        const capacity = nextPow2(Math.max(entries.length, 4));
        const { geo: hullGeo, mat: hullMat } = this._getMinecartHullResources();
        const hullMesh = new THREE.InstancedMesh(hullGeo, hullMat, capacity);
        hullMesh.castShadow = true;
        hullMesh.receiveShadow = true;
        hullMesh.frustumCulled = false;
        this.entityGroup.add(hullMesh);

        let payloadMesh = null;
        if (variant !== 'normal') {
          const pRes = this._getMinecartPayloadResources(variant, flash, fuelLit, cargoTier);
          if (pRes) {
            payloadMesh = new THREE.InstancedMesh(pRes.geo, pRes.mat, capacity);
            payloadMesh.castShadow = true;
            payloadMesh.receiveShadow = true;
            payloadMesh.frustumCulled = false;
            this.entityGroup.add(payloadMesh);
          }
        }
        batch = { bKey, capacity, hullMesh, payloadMesh, entries };
        this._instancedMinecarts.set(bKey, batch);
        entitiesChanged = true;
      } else {
        batch.entries = entries;
      }

      batch.hullMesh.count = entries.length;
      const entityList = entries.map((it) => ({ entity: it.ent, entityIndex: it.entityIndex, eid: it.eid }));
      batch.hullMesh.userData.entityList = entityList;
      if (batch.payloadMesh) {
        batch.payloadMesh.count = entries.length;
        batch.payloadMesh.userData.entityList = entityList;
      }

      for (let k = 0; k < entries.length; k++) {
        const it = entries[k];
        this._tmpVec3.lerpVectors(it.prevPos, it.curPos, a);
        let dYaw = it.curYaw - it.prevYaw;
        while (dYaw > Math.PI) dYaw -= Math.PI * 2;
        while (dYaw < -Math.PI) dYaw += Math.PI * 2;
        const yaw = it.prevYaw + dYaw * a;
        const pitch = it.prevPitch + (it.curPitch - it.prevPitch) * a;
        this._tmpEuler.set(pitch, yaw, 0, 'YXZ');
        this._tmpQuat.setFromEuler(this._tmpEuler).multiply(hullQ);
        this._tmpMat4.compose(this._tmpVec3, this._tmpQuat, scOne);
        batch.hullMesh.setMatrixAt(k, this._tmpMat4);
        if (batch.payloadMesh) batch.payloadMesh.setMatrixAt(k, this._tmpMat4);
      }
      batch.hullMesh.instanceMatrix.needsUpdate = true;
      if (batch.payloadMesh) batch.payloadMesh.instanceMatrix.needsUpdate = true;
      entitiesChanged = true;
    }

    for (const [bKey, batch] of this._instancedMinecarts.entries()) {
      if (!activeCartBuckets.has(bKey)) {
        this._disposeInstancedMinecartBatch(batch);
        this._instancedMinecarts.delete(bKey);
        entitiesChanged = true;
      }
    }

    // Pass 3: Build/update InstancedMesh batches for identical mobs (count >= 2)
    for (const [mKey, rawList] of mobBuckets.entries()) {
      if (rawList.length < 2) {
        individualIndices.push({ i: rawList[0].i, eid: rawList[0].eid, ent: rawList[0].ent });
        continue;
      }
      const entries = new Array(rawList.length);
      let allStationary = true;
      for (let k = 0; k < rawList.length; k++) {
        const r = rawList[k];
        const [ex, ey, ez] = r.ent.pos || [0, 0, 0];
        let targetYaw = null;
        const vel = r.ent.vel || r.ent.velocity;
        if (Array.isArray(vel) && vel.length >= 3) {
          const vx = Number(vel[0]) || 0;
          const vy = Number(vel[1]) || 0;
          const vz = Number(vel[2]) || 0;
          if (vx * vx + vz * vz > 1e-4) targetYaw = Math.atan2(vx, vz);
          if (vx * vx + vy * vy + vz * vz > 1e-6) allStationary = false;
        }
        const entry = makeTrackEntry(r.eid, r.ent, r.i, ex, ey, ez, targetYaw, 0);
        if ((entry.horizSpeed || 0) > 0.004 || Math.abs(entry.limbSwing || 0) > 1e-3 || entry.prevPos.distanceToSquared(entry.curPos) > 1e-8) {
          allStationary = false;
        }
        entries[k] = entry;
      }

      // W18-GL1: Route small-count identical mobs (<= 16, stationary OR moving) into Pass 4 so stationary mobs fold into
      // ONE shared _staticMobAtlasMesh and moving/animated mobs fold into ONE shared _dynMobAtlasMesh!
      if (rawList.length <= 16) {
        let superBatchEligible = true;
        for (let k = 0; k < rawList.length; k++) {
          const e = rawList[k].ent;
          if (
            Number(e.glowing_ticks || 0) > 0 ||
            !!e.glowing ||
            Number(e.cure_ticks || 0) > 0
          ) {
            superBatchEligible = false;
            break;
          }
        }
        if (superBatchEligible) {
          for (let k = 0; k < rawList.length; k++) {
            individualIndices.push({ i: rawList[k].i, eid: rawList[k].eid, ent: rawList[k].ent });
          }
          continue;
        }
      }

      let batch = this._instancedMobs.get(mKey);
      const canReuse = batch &&
        batch.capacity >= entries.length &&
        !(batch.capacity > 32 && entries.length * 4 < batch.capacity) &&
        (!batch.allStationary || allStationary);
      if (canReuse) {
        batch.entries = entries;
        for (let gi = 0; gi < batch.meshes.length; gi++) {
          const g = batch.meshes[gi];
          const k = g.parts.length;
          g.mesh.count = entries.length * k;
          const eList = g.mesh.userData.entityList;
          for (let mi = 0; mi < entries.length; mi++) {
            const meta = { entity: entries[mi].ent, entityIndex: entries[mi].entityIndex, eid: entries[mi].eid };
            for (let pi = 0; pi < k; pi++) eList[mi * k + pi] = meta;
          }
        }
      } else {
        if (batch) this._disposeInstancedMobBatch(batch);
        batch = this._buildInstancedMobBatch(mKey, entries, allStationary);
        if (!batch) {
          for (let k = 0; k < rawList.length; k++) {
            individualIndices.push({ i: rawList[k].i, eid: rawList[k].eid, ent: rawList[k].ent });
          }
          this._instancedMobs.delete(mKey);
          continue;
        }
        this._instancedMobs.set(mKey, batch);
      }
      activeMobBuckets.add(mKey);
      for (let k = 0; k < rawList.length; k++) instancedIds.add(rawList[k].eid);
      entitiesChanged = true;
    }

    for (const [mKey, batch] of this._instancedMobs.entries()) {
      if (!activeMobBuckets.has(mKey)) {
        this._disposeInstancedMobBatch(batch);
        this._instancedMobs.delete(mKey);
        entitiesChanged = true;
      }
    }
    if (this._instancedMobs.size > 0) {
      this._writeInstancedMobMatrices(a, true);
    }

    // Pass 4: Individual entities (unique/singleton entities + special animated entities)
    for (let idx = 0; idx < individualIndices.length; idx++) {
      const { i, eid, ent } = individualIndices[idx];
      const et = resolveEntityType(ent);
      const isCart = et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart' || et === 'furnace_minecart';
      const sig = entitySig(ent);
      const prev = this._entityMeshes.get(eid);
      // If a stationary idle-merged mob begins walking, promote to articulated swingLimbs seamlessly
      const wasIdleMerged = !!(prev && prev.sig === sig && prev.grp?.userData?._idleMerged);
      let effectiveSig = sig;
      if (wasIdleMerged && prev.curPos && et === 'mob') {
        const [exM, eyM, ezM] = ent.pos || [0, 0, 0];
        const dxM = exM - prev.curPos.x, dyM = eyM - prev.curPos.y, dzM = ezM - prev.curPos.z;
        const hDistM = Math.hypot(dxM, dzM);
        const distSqM = dxM * dxM + dyM * dyM + dzM * dzM;
        if (hDistM > 0.004 && distSqM <= 12.25) {
          ent._moving = true;
          effectiveSig = entitySig(ent);
        }
      }

      if (prev && prev.sig === effectiveSig) {
        const [ex, ey, ez] = ent.pos || [0, 0, 0];
        const cartOri = isCart ? this._getMinecartOrientation(ent) : null;
        const ny = ey + entityYOffset(et) + (cartOri ? cartOri.yLift : 0);
        const grp = prev.grp;
        grp.userData.entity = ent;
        grp.userData.entityIndex = i;
        grp.userData.eid = eid;
        if (grp.userData.wardenGlow) {
          grp.userData.wardenAnger = Number(ent.warden_anger || 0);
        }
        const dx = ex - prev.curPos.x;
        const dy = ny - prev.curPos.y;
        const dz = ez - prev.curPos.z;
        const distSq = dx * dx + dy * dy + dz * dz;
        const entVel = ent.vel || ent.velocity;
        const isZeroVel = !Array.isArray(entVel) || ((Number(entVel[0]) || 0) ** 2 + (Number(entVel[1]) || 0) ** 2 + (Number(entVel[2]) || 0) ** 2) <= 1e-6;
        if (distSq > 12.25 || (a >= 0.999 && distSq > 0.25 && isZeroVel)) {
          prev.prevPos.set(ex, ny, ez);
          prev.curPos.set(ex, ny, ez);
          prev.horizSpeed = 0;
        } else {
          prev.prevPos.copy(prev.curPos);
          prev.curPos.set(ex, ny, ez);
          const hDist = Math.hypot(dx, dz);
          prev.horizSpeed = hDist;
          prev.prevWalkPhase = prev.walkPhase;
          prev.walkPhase += hDist * 3.8;
        }
        if (a >= 0.999) {
          if (grp.position.x !== ex || grp.position.y !== ny || grp.position.z !== ez) {
            grp.position.set(ex, ny, ez);
            entitiesChanged = true;
          }
        } else if (distSq > 1e-8) {
          grp.position.lerpVectors(prev.prevPos, prev.curPos, a);
          entitiesChanged = true;
        }

        let targetYaw = null;
        let targetPitch = null;
        if (isCart && cartOri) {
          targetYaw = cartOri.yaw;
          targetPitch = cartOri.pitch;
        } else if (et === 'armor_stand') {
          targetYaw = -((Number(ent.yaw || 0) * Math.PI) / 180);
        } else if (et === 'mob') {
          const vel = ent.vel || ent.velocity;
          if (Array.isArray(vel) && vel.length >= 3) {
            const vx = Number(vel[0]) || 0;
            const vz = Number(vel[2]) || 0;
            if (vx * vx + vz * vz > 1e-4) {
              targetYaw = Math.atan2(vx, vz);
            }
          }
        }
        if (targetYaw !== null) {
          prev.prevYaw = prev.curYaw;
          prev.curYaw = targetYaw;
          if (Math.abs(grp.rotation.y - targetYaw) > 1e-4) {
            if (a >= 0.999) grp.rotation.y = targetYaw;
            entitiesChanged = true;
          }
        } else {
          prev.prevYaw = prev.curYaw;
        }
        if (targetPitch !== null) {
          prev.prevPitch = prev.curPitch ?? grp.rotation.x;
          prev.curPitch = targetPitch;
          if (Math.abs(grp.rotation.x - targetPitch) > 1e-4) {
            if (a >= 0.999) grp.rotation.x = targetPitch;
            entitiesChanged = true;
          }
        } else if (prev.curPitch !== undefined) {
          prev.prevPitch = prev.curPitch;
        }
        if (this._isAnimatedEntityGroup(grp)) hasSpinning = true;
      } else {
        if (prev) {
          this.entityGroup.remove(prev.grp);
          this._disposeObject(prev.grp);
          this._entityMeshes.delete(eid);
        }
        const grp = this._buildEntityMesh(ent);
        if (grp) {
          grp.userData.entity = ent;
          grp.userData.entityIndex = i;
          grp.userData.eid = eid;
          this.entityGroup.add(grp);
          const pos = grp.position.clone();
          this._entityMeshes.set(eid, {
            grp,
            sig: effectiveSig,
            prevPos: pos.clone(),
            curPos: pos,
            prevYaw: grp.rotation.y,
            curYaw: grp.rotation.y,
            prevPitch: isCart ? grp.rotation.x : undefined,
            curPitch: isCart ? grp.rotation.x : undefined,
            prevWalkPhase: 0,
            walkPhase: 0,
            horizSpeed: 0,
          });
          if (this._isAnimatedEntityGroup(grp)) hasSpinning = true;
          entitiesChanged = true;
        }
      }
    }

    for (const [eid, prev] of this._entityMeshes.entries()) {
      if (!activeEntityIds.has(eid) || instancedIds.has(eid)) {
        this.entityGroup.remove(prev.grp);
        this._disposeObject(prev.grp);
        this._entityMeshes.delete(eid);
        entitiesChanged = true;
      }
    }
    for (const eid of this._instancedEntityPrevState.keys()) {
      if (!activeEntityIds.has(eid)) {
        this._instancedEntityPrevState.delete(eid);
      }
    }

    let anyBurning = false;
    for (let i = 0; i < this.lastEntities.length; i++) {
      const e = this.lastEntities[i];
      if (Number(e?.on_fire || 0) > 0 || !!e?.arrow_on_fire || !!e?.flaming) {
        anyBurning = true;
        break;
      }
    }
    this._hasBurningMobs = anyBurning;

    if (entitiesChanged) {
      this._rebuildStaticMobSuperBatch();
      this._rebuildEndCrystalPools();
      this._rebuildBreezeRingPool();
      this._rebuildMobEffectPools();
    } else if (this._mobEffectEntries.length > 0 || this._mobAirBubbleEntries.length > 0) {
      this._rebuildMobEffectPools();
    }

    this._hasSpinningEntities = hasSpinning;
    return { entitiesChanged, hasSpinning };
  }

  _syncInventoryIndex(inventories) {
    if (!inventories) return;
    this._invByPos.clear();
    for (let i = 0; i < inventories.length; i++) {
      const inv = inventories[i];
      if (!inv?.pos) continue;
      this._invByPos.set(posKey(inv.pos[0], inv.pos[1], inv.pos[2]), inv);
    }
  }

  updateScene(blocks, entities = [], inventories = null) {
    this.lastBlocks = blocks || [];
    this._lastBlocksDirty = false;
    if (inventories !== null && inventories !== undefined) {
      this._syncInventoryIndex(inventories);
    }

    const sceneKey = this._computeSceneKey();
    const fullRebuild = sceneKey !== this._lastSceneKey;
    if (fullRebuild) {
      this._lastSceneKey = sceneKey;
      this._clearGroup(this.worldGroup);
      this._clearGroup(this.labelGroup);
      this._clearGroup(this.fxGroup);
      this._noteParticles.length = 0;
      this._blockMeshes.clear();
      this._chunks.clear();
      this._dirtyChunks.clear();
      this._instancedRedstone.clear();
      this._rsPoolEntries.clear();
      this._dirtyRsPools.clear();
      this._superBatchedRsPools.clear();
      this._redstoneStaticAtlasMesh = null;
      this._redstoneEmissiveRedMesh = null;
      this._redstoneEmissiveWarmMesh = null;
      this._redstoneCutoutAtlasMesh = null;
      this._globalNoteQuadPool = null;
      this._activeNoteBlocks.clear();
      this._notePoolDirty = false;
      this._globalSculkTendrilPool = null;
      this._activeSculkSensors.clear();
      this._sculkPoolDirty = false;
      this._globalSpawnerMobPool = null;
      this._spawnerMobPools.clear();
      this._activeSpawners.clear();
      this._spawnerPoolDirty = false;
      this._globalBubbleColumnPool = null;
      this._activeBubbleColumns.clear();
      this._bubblePoolDirty = false;
      this._lockedHopperRingsMesh = null;
      this._lockedHopperCoords.clear();
      this._lockedHopperDirty = false;
      this._animatedChunkTiles.clear();
      this._b36Nodes.clear();
      this._animatedBlockNodes.clear();
      this._resetWorldBounds();
    }

    const posLookup = this._posLookup;
    posLookup.clear();
    for (let i = 0; i < this.lastBlocks.length; i++) {
      const b = this.lastBlocks[i];
      if (!b?.pos || b.type === 'air') continue;
      posLookup.set(posKey(b.pos[0], b.pos[1], b.pos[2]), b);
    }

    const visibleBlocks = this._visibleBlocks;
    visibleBlocks.clear();
    for (let i = 0; i < this.lastBlocks.length; i++) {
      const info = this._makeBlockInfo(this.lastBlocks[i]);
      if (!info) continue;
      visibleBlocks.set(posKey(info.x, info.y, info.z), info);
    }

    const selfDirty = this._selfDirty;
    const neighborDirty = this._neighborDirty;
    selfDirty.clear();
    neighborDirty.clear();

    let blocksChanged = fullRebuild;
    let shadowChanged = fullRebuild;

    // 1. Remove blocks no longer present or now hidden by X-ray
    if (!fullRebuild) {
      for (const [key, prev] of this._blockMeshes.entries()) {
        if (!visibleBlocks.has(key)) {
          this._removeBlockEntry(key, prev);
          if (this._shouldMarkNeighbors(prev, null)) this._markNeighborhoodDirty(prev.x, prev.y, prev.z);
          blocksChanged = true;
          if (!NON_SHADOW_TYPES.has(prev.type)) shadowChanged = true;
        }
      }
    }

    // 2. Diff visible blocks against cached scene nodes
    for (const [key, info] of visibleBlocks.entries()) {
      const prev = this._blockMeshes.get(key);
      if (!prev) {
        selfDirty.add(key);
        if (!fullRebuild && this._shouldMarkNeighbors(null, info)) this._markNeighborhoodDirty(info.x, info.y, info.z);
      } else if (
        prev.type !== info.b.type ||
        prev.isOccluder !== info.isOccluder ||
        prev.isFullOpaque !== info.isFullOpaque
      ) {
        selfDirty.add(key);
        if (this._shouldMarkNeighbors(prev, info)) this._markNeighborhoodDirty(info.x, info.y, info.z);
      } else if (prev.sig !== info.sig) {
        if (this._tryPatchBlockInPlace(prev, info)) {
          blocksChanged = true;
          if (this._lastPatchChangedShadow) shadowChanged = true;
        } else {
          selfDirty.add(key);
        }
      } else {
        // Unchanged visual state: refresh block pointer so inspector/clicks see fresh tick state
        if (prev.node) prev.node.userData.block = info.b;
        else if (prev.batched || prev.instanced) prev.block = info.b;
      }
    }

    // 3. Rebuild only dirty blocks + neighbor-dependent blocks adjacent to structural/occluder changes
    const toRebuild = this._toRebuild;
    toRebuild.clear();
    for (const key of selfDirty) toRebuild.add(key);
    for (const key of neighborDirty) {
      if (toRebuild.has(key)) continue;
      const prev = this._blockMeshes.get(key);
      if (prev && prev.neighborDependent && visibleBlocks.has(key)) {
        if (prev.batched) {
          this._markChunkDirty(prev.chunkKey, this._specPassMask(prev.staticSpec));
        } else {
          toRebuild.add(key);
        }
      }
    }

    if (toRebuild.size > 0 || this._dirtyChunks.size > 0 || this._dirtyRsPools.size > 0 || this._notePoolDirty || this._sculkPoolDirty || this._spawnerPoolDirty || this._bubblePoolDirty || this._lockedHopperDirty) {
      const { rebuiltAny, shadowChanged: rebShadow } = this._rebuildDirtyKeys(toRebuild);
      if (rebuiltAny) blocksChanged = true;
      if (rebShadow) shadowChanged = true;
    }

    // 4. Incremental Entity Updates (update position/rotation in-place when visual signature matches!)
    const { entitiesChanged, hasSpinning } = this._updateEntities(entities);

    if (blocksChanged || entitiesChanged || hasSpinning) {
      if (this._chunkBordersVisible && blocksChanged) this._rebuildChunkBorders();
      if (shadowChanged || entitiesChanged) {
        this._markShadowDirty(fullRebuild);
      }
      this.requestRender();
    }
  }

  /**
   * O(K) incremental delta scene updater for simulation ticks (avoids scanning all W world blocks).
   * Falls back cleanly to full updateScene when X-ray/environment/catalog scene key changes or uninitialized.
   */
  applySceneDelta(changedBlocks, removedPositions, entities, getFallbackAllBlocks, inventories = null) {
    if (inventories !== null && inventories !== undefined) {
      this._syncInventoryIndex(inventories);
    }
    if (typeof getFallbackAllBlocks === 'function') {
      this._getFallbackAllBlocks = getFallbackAllBlocks;
    }
    if (!this._posLookup || !this._lastSceneKey || this._computeSceneKey() !== this._lastSceneKey) {
      const all = typeof getFallbackAllBlocks === 'function'
        ? getFallbackAllBlocks()
        : (this._lastBlocksDirty ? Array.from(this._posLookup?.values() || []) : this.lastBlocks);
      this.updateScene(all, entities !== undefined ? entities : this.lastEntities);
      return;
    }

    const changed = changedBlocks || [];
    const removed = removedPositions || [];
    const posLookup = this._posLookup;
    const visibleBlocks = this._visibleBlocks;
    const selfDirty = this._selfDirty;
    const neighborDirty = this._neighborDirty;
    selfDirty.clear();
    neighborDirty.clear();

    let blocksChanged = false;
    let shadowChanged = false;

    // 1. Process removals in O(|removed|)
    for (let i = 0; i < removed.length; i++) {
      const p = removed[i];
      if (!p) continue;
      const key = posKey(p[0], p[1], p[2]);
      posLookup.delete(key);
      visibleBlocks.delete(key);
      const prev = this._blockMeshes.get(key);
      if (prev) {
        this._removeBlockEntry(key, prev);
        if (this._shouldMarkNeighbors(prev, null)) this._markNeighborhoodDirty(prev.x, prev.y, prev.z);
        blocksChanged = true;
        if (!NON_SHADOW_TYPES.has(prev.type)) shadowChanged = true;
      }
    }

    // 2. Write ALL changed blocks into _posLookup first so simultaneous moves see consistent neighbors
    for (let i = 0; i < changed.length; i++) {
      const b = changed[i];
      if (!b?.pos) continue;
      const key = posKey(b.pos[0], b.pos[1], b.pos[2]);
      if (b.type === 'air') {
        posLookup.delete(key);
      } else {
        posLookup.set(key, b);
      }
    }

    // 3. Diff changed blocks against cached scene entries in O(|changed|)
    for (let i = 0; i < changed.length; i++) {
      const b = changed[i];
      if (!b?.pos) continue;
      const key = posKey(b.pos[0], b.pos[1], b.pos[2]);
      const info = this._makeBlockInfo(b);
      if (!info) {
        visibleBlocks.delete(key);
        const prev = this._blockMeshes.get(key);
        if (prev) {
          this._removeBlockEntry(key, prev);
          if (this._shouldMarkNeighbors(prev, null)) this._markNeighborhoodDirty(prev.x, prev.y, prev.z);
          blocksChanged = true;
          if (!NON_SHADOW_TYPES.has(prev.type)) shadowChanged = true;
        }
        continue;
      }

      visibleBlocks.set(key, info);
      const prev = this._blockMeshes.get(key);
      if (!prev) {
        selfDirty.add(key);
        if (this._shouldMarkNeighbors(null, info)) this._markNeighborhoodDirty(info.x, info.y, info.z);
      } else if (
        prev.type !== info.b.type ||
        prev.isOccluder !== info.isOccluder ||
        prev.isFullOpaque !== info.isFullOpaque
      ) {
        selfDirty.add(key);
        if (this._shouldMarkNeighbors(prev, info)) this._markNeighborhoodDirty(info.x, info.y, info.z);
      } else if (prev.sig !== info.sig) {
        if (this._tryPatchBlockInPlace(prev, info)) {
          blocksChanged = true;
          if (this._lastPatchChangedShadow) shadowChanged = true;
        } else {
          selfDirty.add(key);
        }
      } else {
        if (prev.node) prev.node.userData.block = info.b;
        else if (prev.batched || prev.instanced) prev.block = info.b;
      }
    }

    if (changed.length || removed.length) {
      this._lastBlocksDirty = true;
    }

    // 4. Rebuild dirty union: selfDirty U {k in neighborDirty : prev?.neighborDependent}
    const toRebuild = this._toRebuild;
    toRebuild.clear();
    for (const key of selfDirty) toRebuild.add(key);
    for (const key of neighborDirty) {
      if (toRebuild.has(key)) continue;
      const prev = this._blockMeshes.get(key);
      if (prev && prev.neighborDependent && visibleBlocks.has(key)) {
        if (prev.batched) {
          this._markChunkDirty(prev.chunkKey, this._specPassMask(prev.staticSpec));
        } else {
          toRebuild.add(key);
        }
      }
    }

    if (toRebuild.size > 0 || this._dirtyChunks.size > 0 || this._dirtyRsPools.size > 0 || this._notePoolDirty || this._sculkPoolDirty || this._spawnerPoolDirty || this._bubblePoolDirty || this._lockedHopperDirty) {
      const { rebuiltAny, shadowChanged: rebShadow } = this._rebuildDirtyKeys(toRebuild);
      if (rebuiltAny) blocksChanged = true;
      if (rebShadow) shadowChanged = true;
    }

    // 5. Incremental entity updates
    const { entitiesChanged, hasSpinning } = entities !== undefined
      ? this._updateEntities(entities)
      : { entitiesChanged: false, hasSpinning: this._hasSpinningEntities };

    if (blocksChanged || entitiesChanged || hasSpinning) {
      if (shadowChanged || entitiesChanged) {
        this._markShadowDirty(false);
      }
      this.requestRender();
    }
  }

  _entityBox(w, h, d, colorHex, x = 0, y = 0, z = 0, extraMat = {}) {
    const mat = this._makeColorMat(colorHex, extraMat);
    const m = new THREE.Mesh(this.geoCube, mat);
    m.scale.set(w, h, d);
    m.position.set(x, y, z);
    m.castShadow = !(extraMat.transparent);
    m.receiveShadow = true;
    m.userData._mergeSpec = { type: 'color', colorHex, extraMat };
    return m;
  }

  _entityTexBox(w, h, d, facesOrTex, x = 0, y = 0, z = 0, extraMat = {}) {
    const { geo, mat } = this._resolveGroupedBoxResources(facesOrTex, extraMat.opacity ?? 1.0, extraMat);
    const m = new THREE.Mesh(geo, mat);
    m.scale.set(w, h, d);
    m.position.set(x, y, z);
    m.castShadow = !(extraMat.transparent);
    m.receiveShadow = true;
    const faces = Array.isArray(facesOrTex)
      ? facesOrTex
      : [facesOrTex, facesOrTex, facesOrTex, facesOrTex, facesOrTex, facesOrTex];
    m.userData._mergeSpec = { type: 'tex', faces, extraMat };
    return m;
  }

  /**
   * W14-GL1: Collapse static entity boxes (and idle limbs when stationary) into minimal draw calls
   * via the 1:1 native-pixel Entity Texture Atlas + vertex-color merging.
   */
  _mergeEntityBoxesByMat(grp, { includeSwingLimbs = false, convertSingletons = false } = {}) {
    if (!grp || !this.entityAtlas) return grp;
    const ud = grp.userData || {};
    const skipNodes = new Set();
    if (!includeSwingLimbs && Array.isArray(ud.swingLimbs)) {
      for (const lb of ud.swingLimbs) if (lb?.pivot) skipNodes.add(lb.pivot);
    }
    const addSkip = (v) => {
      if (!v) return;
      if (Array.isArray(v)) { for (const x of v) if (x) skipNodes.add(x); }
      else skipNodes.add(v);
    };
    addSkip(ud.breezeRings);
    addSkip(ud.blazeTiers);
    addSkip(ud.ghastTentacles);
    if (ud.shulkerLid && ud.shulkerLid.userData?.explicitPeek === undefined) {
      addSkip(ud.shulkerLid);
    }
    addSkip(ud.beeWings);
    addSkip(ud.allayWings);
    addSkip(ud.vexWings);
    addSkip(ud.phantomWings);
    addSkip(ud.shulkerBullet?.outer);
    addSkip(ud.shulkerBullet?.inner);
    addSkip(ud.endCrystal?.pivot);
    addSkip(ud.windCharge);
    addSkip(ud.evokerFangs?.jawL);
    addSkip(ud.evokerFangs?.jawR);

    const savedPos = grp.position.clone();
    const savedRot = grp.rotation.clone();
    const savedScale = grp.scale.clone();
    grp.position.set(0, 0, 0);
    grp.rotation.set(0, 0, 0);
    grp.scale.set(1, 1, 1);
    grp.updateMatrixWorld(true);

    const classifyNodeInto = (node, bucketMap) => {
      if (ud.wardenGlow && node.material === ud.wardenGlow) return;
      const spec = node.userData._mergeSpec;
      if (spec.type === 'fire_crossed') {
        const fTile = this.entityAtlas.getTile('fire_0');
        if (!fTile) return;
        const bKey = `A|VEM|1|0|1000|84|4|${THREE.DoubleSide}|1|0|1|0`;
        let b = bucketMap.get(bKey);
        if (!b) {
          b = {
            mode: 'atlas', useVertexEmissive: true, emHex: 0, emInt: 0,
            cutout: true, trans: false, op: 1.0, rough: 0.84, metal: 0.04,
            side: THREE.DoubleSide, dw: true, castShadow: false, receiveShadow: true,
            renderOrder: 0, meshes: [],
          };
          bucketMap.set(bKey, b);
        }
        b.meshes.push({ node, spec, faceTiles: [fTile, fTile, fTile, fTile, fTile, fTile], isFireCrossed: true, emHex: 0xff6b00, emInt: 0.55 });
        return;
      }
      if (spec.type === 'basic') {
        const op = spec.opacity ?? 1.0;
        const trans = !!spec.transparent || op < 0.99;
        const dw = spec.depthWrite !== undefined ? !!spec.depthWrite : !trans;
        // W19-GL3: Route ALL opaque fullbright `_mergeSpec.type === 'basic'` onto entityAtlas with diffuse=(0,0,0) & aEmissive=linear(colorHex)!
        if (!trans && op >= 0.99 && dw) {
          const wt = this.entityAtlas.getWhiteTile();
          const bKey = `A|VEM|0|0|1000|84|4|${THREE.FrontSide}|1|1|1|0`;
          let b = bucketMap.get(bKey);
          if (!b) {
            b = {
              mode: 'atlas', useVertexEmissive: true, emHex: 0, emInt: 0,
              cutout: false, trans: false, op: 1.0, rough: 0.84, metal: 0.04,
              side: THREE.FrontSide, dw: true, castShadow: true, receiveShadow: true,
              renderOrder: 0, meshes: [],
            };
            bucketMap.set(bKey, b);
          }
          b.meshes.push({ node, spec, faceTiles: [wt, wt, wt, wt, wt, wt], isFullbrightBasic: true, emHex: spec.colorHex ?? 0xffffff, emInt: 1.0 });
          return;
        }
        const bKey = `B|${trans ? 1 : 0}|${quantizeOpacity(op)}|${dw ? 1 : 0}|${node.renderOrder | 0}`;
        let b = bucketMap.get(bKey);
        if (!b) {
          b = { mode: 'basic', trans, op, dw, renderOrder: node.renderOrder | 0, meshes: [] };
          bucketMap.set(bKey, b);
        }
        b.meshes.push(node);
        return;
      }
      const ex = spec.extraMat || {};
      let faceTiles = null;
      if (spec.type === 'tex') {
        faceTiles = new Array(6);
        for (let fi = 0; fi < 6; fi++) {
          const tile = this.entityAtlas.getTile(spec.faces[fi]);
          if (!tile) return; // Keep non-atlasable texture untouched
          faceTiles[fi] = tile;
        }
      } else {
        const wt = this.entityAtlas.getWhiteTile();
        faceTiles = [wt, wt, wt, wt, wt, wt];
      }
      const emHex = typeof ex.emissive === 'number' ? ex.emissive : (ex.emissive?.getHex ? ex.emissive.getHex() : 0);
      const emInt = ex.emissiveIntensity || 0;
      const op = ex.opacity ?? 1.0;
      const cutout = !!ex.cutout;
      const trans = !!ex.transparent || op < 0.99;
      const rough = ex.roughness ?? 0.84;
      const metal = ex.metalness ?? 0.04;
      const side = ex.side ?? THREE.FrontSide;
      const dw = ex.depthWrite !== undefined ? !!ex.depthWrite : !trans;
      // W19-GL3: Opaque & cutout boxes fold emissive colors into per-vertex `aEmissive` on the unified entityAtlas material!
      const useVEm = !trans && op >= 0.99 && dw && Math.abs(rough - 0.84) < 0.01 && Math.abs(metal - 0.04) < 0.01;
      const bKey = useVEm
        ? `A|VEM|${cutout ? 1 : 0}|0|1000|84|4|${side}|1|${cutout ? (node.castShadow ? 1 : 0) : 1}|1|${node.renderOrder | 0}`
        : `A|${emHex}|${Math.round(emInt * 1000)}|${cutout ? 1 : 0}|${trans ? 1 : 0}|${quantizeOpacity(op)}|${Math.round(rough * 100)}|${Math.round(metal * 100)}|${side}|${dw ? 1 : 0}|${node.castShadow ? 1 : 0}|${node.receiveShadow ? 1 : 0}|${node.renderOrder | 0}`;
      let b = bucketMap.get(bKey);
      if (!b) {
        b = {
          mode: 'atlas', useVertexEmissive: useVEm,
          emHex: useVEm ? 0 : emHex, emInt: useVEm ? 0 : emInt,
          cutout, trans, op, rough, metal, side, dw,
          castShadow: useVEm ? (cutout ? node.castShadow : true) : node.castShadow,
          receiveShadow: useVEm ? true : node.receiveShadow,
          renderOrder: node.renderOrder | 0,
          meshes: [],
        };
        bucketMap.set(bKey, b);
      }
      b.meshes.push({ node, spec, faceTiles, emHex, emInt });
    };

    const buckets = new Map();
    const walk = (node) => {
      if (skipNodes.has(node)) return;
      if (node.isMesh && node.userData?._mergeSpec) {
        classifyNodeInto(node, buckets);
        return;
      }
      const ch = node.children;
      for (let i = 0; i < ch.length; i++) walk(ch[i]);
    };
    walk(grp);

    const su = [-1, 1, 1, -1];
    const sv = [-1, -1, 1, 1];
    const cUV = [[0, 0], [1, 0], [1, 1], [0, 1]];
    const tmpP = new THREE.Vector3();
    const tmpN = new THREE.Vector3();
    const normMat = new THREE.Matrix3();
    const tmpCol = new THREE.Color();
    const tmpEm = new THREE.Color();
    const removedParents = new Set();

    const emitBucketMesh = (b, targetParent, invMat = null, isRoot = true) => {
      const items = b.meshes;
      if (!items.length) return;
      if (isRoot && items.length === 1) {
        const onlyNode = b.mode === 'basic' ? items[0] : items[0].node;
        const isSuperBatchCandidate = convertSingletons && (
          (b.mode === 'basic' && !b.trans && b.op >= 0.99 && b.dw) ||
          (b.mode === 'atlas' && b.useVertexEmissive)
        );
        if (!Array.isArray(onlyNode.material) && !isSuperBatchCandidate && !(items[0].isFullbrightBasic || items[0].isFireCrossed)) return;
      }
      const pos = [];
      const norm = [];
      const uv = [];
      const col = [];
      const em = b.useVertexEmissive ? [] : null;
      const pts = [[0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]];
      const localM = new THREE.Matrix4();

      for (let mi = 0; mi < items.length; mi++) {
        const it = items[mi];
        const node = b.mode === 'basic' ? it : it.node;
        const spec = node.userData._mergeSpec;
        const mWorld = invMat ? localM.multiplyMatrices(invMat, node.matrixWorld) : node.matrixWorld;
        normMat.getNormalMatrix(mWorld);

        let cr = 1, cg = 1, cb = 1;
        let er = 0, eg = 0, eb = 0;
        if (b.mode === 'atlas' && it.isFullbrightBasic) {
          cr = 0; cg = 0; cb = 0;
          tmpEm.setHex(it.emHex ?? 0xffffff);
          er = tmpEm.r; eg = tmpEm.g; eb = tmpEm.b;
        } else {
          if (spec.type === 'basic' || spec.type === 'color') tmpCol.setHex(spec.colorHex ?? 0xffffff);
          else tmpCol.setHex(spec.extraMat?.color ?? 0xffffff);
          cr = tmpCol.r; cg = tmpCol.g; cb = tmpCol.b;
          if (em && it.emHex && it.emInt > 0) {
            tmpEm.setHex(it.emHex);
            er = tmpEm.r * it.emInt; eg = tmpEm.g * it.emInt; eb = tmpEm.b * it.emInt;
          }
        }

        if (b.mode === 'atlas' && it.isFireCrossed) {
          const t = it.faceTiles[0];
          const fg = this._getCrossedFireGeo();
          const fPos = fg.attributes.position.array;
          const fNorm = fg.attributes.normal.array;
          const fUv = fg.attributes.uv.array;
          const fvc = fg.attributes.position.count;
          for (let i = 0; i < fvc; i++) {
            const s3 = i * 3, s2 = i * 2;
            tmpP.set(fPos[s3], fPos[s3 + 1], fPos[s3 + 2]).applyMatrix4(mWorld);
            tmpN.set(fNorm[s3], fNorm[s3 + 1], fNorm[s3 + 2]).applyMatrix3(normMat).normalize();
            pos.push(tmpP.x, tmpP.y, tmpP.z);
            norm.push(tmpN.x, tmpN.y, tmpN.z);
            uv.push(t.u0 + fUv[s2] * (t.u1 - t.u0), t.v0 + fUv[s2 + 1] * (t.v1 - t.v0));
            col.push(1, 1, 1);
            if (em) em.push(er, eg, eb);
          }
        } else {
          const tiles = b.mode === 'atlas' ? it.faceTiles : null;
          for (let fi = 0; fi < 6; fi++) {
            const f = CUBE_FACES[fi];
            tmpN.set(f.n[0], f.n[1], f.n[2]).applyMatrix3(normMat).normalize();
            const nx = tmpN.x, ny = tmpN.y, nz = tmpN.z;
            for (let c = 0; c < 4; c++) {
              const pu = su[c], pv = sv[c];
              tmpP.set(
                0.5 * (f.n[0] + pu * f.u[0] + pv * f.v[0]),
                0.5 * (f.n[1] + pu * f.u[1] + pv * f.v[1]),
                0.5 * (f.n[2] + pu * f.u[2] + pv * f.v[2]),
              ).applyMatrix4(mWorld);
              pts[c][0] = tmpP.x; pts[c][1] = tmpP.y; pts[c][2] = tmpP.z;
            }
            const t = tiles ? tiles[fi] : null;
            for (const idx of [0, 1, 2, 0, 2, 3]) {
              const pt = pts[idx];
              pos.push(pt[0], pt[1], pt[2]);
              norm.push(nx, ny, nz);
              if (t) {
                uv.push(t.u0 + cUV[idx][0] * (t.u1 - t.u0), t.v0 + cUV[idx][1] * (t.v1 - t.v0));
              }
              col.push(cr, cg, cb);
              if (em) em.push(er, eg, eb);
            }
          }
        }
        if (node.parent) {
          if (isRoot) removedParents.add(node.parent);
          node.parent.remove(node);
        }
      }

      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
      geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
      if (b.mode === 'atlas') geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
      geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
      if (em) geo.setAttribute('aEmissive', new THREE.Float32BufferAttribute(em, 3));
      geo.computeBoundingBox();
      geo.computeBoundingSphere();
      geo.userData.disposeGeo = true;

      let mat;
      if (b.mode === 'basic') {
        const bmKey = `basic_vc|${b.trans ? 1 : 0}|${quantizeOpacity(b.op)}|${b.dw ? 1 : 0}`;
        mat = this._matCache.get(bmKey);
        if (!mat) {
          mat = new THREE.MeshBasicMaterial({
            vertexColors: true,
            transparent: b.trans,
            opacity: b.op,
            depthWrite: b.dw,
          });
          mat.userData.shared = true;
          this._matCache.set(bmKey, mat);
        }
      } else {
        mat = this._makeEntityAtlasMat({
          cutout: b.cutout,
          transparent: b.trans,
          opacity: b.op,
          emissive: b.emHex,
          emissiveIntensity: b.emInt,
          roughness: b.rough,
          metalness: b.metal,
          side: b.side,
          depthWrite: b.dw,
          useVertexEmissive: !!b.useVertexEmissive,
        });
      }
      const merged = new THREE.Mesh(geo, mat);
      merged.castShadow = b.mode === 'basic' ? false : b.castShadow;
      merged.receiveShadow = b.mode === 'basic' ? false : b.receiveShadow;
      merged.renderOrder = b.renderOrder;
      targetParent.add(merged);
    };

    for (const b of buckets.values()) {
      emitBucketMesh(b, grp, null, true);
    }

    // W18-GL1 + W19-GL3: Per-Pivot Coalescing — merge children inside skipped animated pivots (limbs + armor, blazeTiers, wings, tentacles, jaws)!
    if (skipNodes.size > 0) {
      const invPivMat = new THREE.Matrix4();
      const coalesceGroup = (piv) => {
        if (!piv || !piv.isGroup || !piv.children.length) return;
        piv.updateMatrixWorld(true);
        invPivMat.copy(piv.matrixWorld).invert();
        const pBuckets = new Map();
        const walkPiv = (node) => {
          if (node.isMesh && node.userData?._mergeSpec) {
            classifyNodeInto(node, pBuckets);
            return;
          }
          const ch = node.children;
          for (let i = 0; i < ch.length; i++) walkPiv(ch[i]);
        };
        walkPiv(piv);
        for (const b of pBuckets.values()) {
          emitBucketMesh(b, piv, invPivMat, false);
        }
      };
      for (const sn of skipNodes) {
        if (sn && sn.isGroup) coalesceGroup(sn);
      }
    }

    // Prune now-empty static sub-groups (e.g. merged bow, xbow, axe, sword, idle limb pivots)
    for (const p of removedParents) {
      let cur = p;
      while (cur && cur !== grp && cur.children.length === 0 && !skipNodes.has(cur)) {
        const par = cur.parent;
        if (par) par.remove(cur);
        cur = par;
      }
    }
    // W16-GL2: Mark ALL stationary merged entities (including limbless Guardian/Slime/MagmaCube/Wither/Blaze/Warden) eligible for _staticMobAtlasMesh!
    if (includeSwingLimbs) {
      if (ud.swingLimbs) delete grp.userData.swingLimbs;
      grp.userData._idleMerged = true;
    }

    grp.position.copy(savedPos);
    grp.rotation.copy(savedRot);
    grp.scale.copy(savedScale);
    return grp;
  }

  _getCrossedFireGeo() {
    if (this._crossedFireGeo) return this._crossedFireGeo;
    const pos = [];
    const norm = [];
    const uv = [];
    const c = Math.SQRT1_2;
    const planes = [
      { ax: c, az: -c, nx: c, nz: c },
      { ax: c, az: c, nx: -c, nz: c },
    ];
    for (let pi = 0; pi < planes.length; pi++) {
      const { ax, az, nx, nz } = planes[pi];
      const hw = 0.38; // 0.76 width
      const hh = 0.525; // 1.05 height
      const y0 = 0.52 - hh, y1 = 0.52 + hh;
      const p0 = [-ax * hw, y0, -az * hw];
      const p1 = [ax * hw, y0, az * hw];
      const p2 = [ax * hw, y1, az * hw];
      const p3 = [-ax * hw, y1, -az * hw];
      const pts = [p0, p1, p2, p0, p2, p3];
      const uvs = [[0, 0], [1, 0], [1, 1], [0, 0], [1, 1], [0, 1]];
      for (let i = 0; i < 6; i++) {
        pos.push(pts[i][0], pts[i][1], pts[i][2]);
        norm.push(nx, 0, nz);
        uv.push(uvs[i][0], uvs[i][1]);
      }
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    this._crossedFireGeo = geo;
    return geo;
  }

  _buildGlowingOutlineMesh(grp, inflate = 0.032) {
    // Build ONE crisp vanilla white-gold BackSide silhouette outline mesh around all opaque mob geometry!
    const savedPos = grp.position.clone();
    const savedRot = grp.rotation.clone();
    const savedScale = grp.scale.clone();
    grp.position.set(0, 0, 0);
    grp.rotation.set(0, 0, 0);
    grp.scale.set(1, 1, 1);
    grp.updateMatrixWorld(true);

    const pos = [];
    const tmpP = this._tmpVec3;
    const tmpN = this._tmpVec3b;
    const normMat = new THREE.Matrix3();

    grp.traverse((obj) => {
      if (!obj.isMesh || !obj.geometry || obj.userData?._isGlowOutline) return;
      if (obj.material?.transparent && (obj.material.opacity ?? 1) < 0.7) return;
      const g = obj.geometry;
      const pAttr = g.attributes?.position;
      const nAttr = g.attributes?.normal;
      if (!pAttr || !nAttr) return;
      const m = obj.matrixWorld;
      normMat.getNormalMatrix(m);
      const idxAttr = g.index;
      const count = idxAttr ? idxAttr.count : pAttr.count;
      for (let i = 0; i < count; i++) {
        const vi = idxAttr ? idxAttr.getX(i) : i;
        tmpP.set(pAttr.getX(vi), pAttr.getY(vi), pAttr.getZ(vi)).applyMatrix4(m);
        tmpN.set(nAttr.getX(vi), nAttr.getY(vi), nAttr.getZ(vi)).applyMatrix3(normMat).normalize();
        pos.push(tmpP.x + tmpN.x * inflate, tmpP.y + tmpN.y * inflate, tmpP.z + tmpN.z * inflate);
      }
    });

    grp.position.copy(savedPos);
    grp.rotation.copy(savedRot);
    grp.scale.copy(savedScale);
    if (!pos.length) return null;

    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.computeBoundingSphere();
    geo.userData.disposeGeo = true;

    let mat = this._matCache.get('mob_glow_outline');
    if (!mat) {
      mat = new THREE.MeshBasicMaterial({
        color: 0xfff3b0,
        side: THREE.BackSide,
        transparent: true,
        opacity: 0.92,
        depthWrite: false,
      });
      mat.userData.shared = true;
      this._matCache.set('mob_glow_outline', mat);
    }
    const outline = new THREE.Mesh(geo, mat);
    outline.renderOrder = 5;
    outline.userData._isGlowOutline = true;
    return outline;
  }

  _resolveArmorMat(raw) {
    const s = String(raw?.item || raw || '').toLowerCase().replace(/^minecraft:/, '');
    if (!s) return null;
    if (s.includes('netherite')) return 'netherite';
    if (s.includes('diamond')) return 'diamond';
    if (s.includes('golden') || s.includes('gold')) return 'gold';
    if (s.includes('chainmail') || s.includes('chain')) return 'chainmail';
    if (s.includes('turtle')) return 'turtle_scute';
    if (s.includes('leather')) return 'leather';
    if (s.includes('iron')) return 'iron';
    return 'iron';
  }

  _resolveMobArmorSlots(ent) {
    const arr = Array.isArray(ent.armor_items) ? ent.armor_items : [];
    let boots = String(ent.boots || arr[0]?.item || arr[0] || '').toLowerCase().replace(/^minecraft:/, '');
    let leggings = String(ent.leggings || arr[1]?.item || arr[1] || '').toLowerCase().replace(/^minecraft:/, '');
    let chestplate = String(ent.chestplate || arr[2]?.item || arr[2] || '').toLowerCase().replace(/^minecraft:/, '');
    let helmet = String(ent.helmet || arr[3]?.item || arr[3] || '').toLowerCase().replace(/^minecraft:/, '');
    const leatherN = Math.max(0, Math.min(4, Number(ent.leather_armor_pieces || 0) | 0));
    const goldN = Math.max(0, Math.min(4, Number(ent.gold_armor_pieces || 0) | 0));
    const synth = (mat, n) => {
      let rem = n - [boots, leggings, chestplate, helmet].filter((x) => x.includes(mat)).length;
      if (rem > 0 && !boots) { boots = `${mat}_boots`; rem--; }
      if (rem > 0 && !helmet) { helmet = `${mat}_helmet`; rem--; }
      if (rem > 0 && !chestplate) { chestplate = `${mat}_chestplate`; rem--; }
      if (rem > 0 && !leggings) { leggings = `${mat}_leggings`; rem--; }
    };
    if (leatherN > 0) synth('leather', leatherN);
    if (goldN > 0) synth('golden', goldN);
    const glintFx = Number(ent.frost_walker_level || 0) > 0
      ? { emissive: 0xa855f7, emissiveIntensity: 0.25 }
      : null;
    return { helmet, chestplate, leggings, boots, glintFx };
  }

  _addMobHelmet(parent, helmetRaw, hy, hw, hh, hd, fx, glintFx = null) {
    const h = String(helmetRaw?.item || helmetRaw || '').toLowerCase().replace(/^minecraft:/, '');
    if (!h) return;
    const afx = glintFx ? { ...fx, ...glintFx } : fx;
    if (h === 'carved_pumpkin' || h === 'pumpkin' || h === 'jack_o_lantern') {
      const fTex = h === 'jack_o_lantern' ? 'jack_o_lantern' : 'carved_pumpkin';
      parent.add(this._entityTexBox(
        hw + 0.08, hh + 0.08, hd + 0.08,
        ['pumpkin_side', 'pumpkin_side', 'pumpkin_top', 'pumpkin_top', fTex, 'pumpkin_side'],
        0, hy, 0, afx,
      ));
      return;
    }
    const mat = this._resolveArmorMat(h);
    if (!mat) return;
    const side = `armor_${mat}_helm_side`;
    const top = `armor_${mat}_helm_top`;
    const front = `armor_${mat}_helm_front`;
    parent.add(this._entityTexBox(
      hw + 0.065, hh + 0.065, hd + 0.065,
      [side, side, top, top, front, side],
      0, hy + 0.01, 0, { ...afx, cutout: true, side: THREE.DoubleSide },
    ));
  }

  _addMobChestplate(parent, chestRaw, cy, bw, bh, bd, armX, armY, armW, fx, glintFx = null) {
    const c = String(chestRaw?.item || chestRaw || '').toLowerCase().replace(/^minecraft:/, '');
    if (!c) return;
    const mat = this._resolveArmorMat(c);
    if (!mat) return;
    const afx = glintFx ? { ...fx, ...glintFx } : fx;
    const front = `armor_${mat}_chest_front`;
    const side = `armor_${mat}_chest_side`;
    const arm = `armor_${mat}_chest_arm`;
    parent.add(this._entityTexBox(
      bw + 0.065, bh * 0.86, bd + 0.065,
      [side, side, side, side, front, front],
      0, cy + 0.03, 0, { ...afx, cutout: true, side: THREE.DoubleSide },
    ));
    if (armX && armY && armW) {
      for (const s of [-1, 1]) {
        parent.add(this._entityTexBox(
          armW + 0.055, 0.28, armW + 0.055, arm,
          s * armX, armY, 0, { ...afx, cutout: true, side: THREE.DoubleSide },
        ));
      }
    }
  }

  _addMobLeggings(parent, legLPiv, legRPiv, legsRaw, waistY, legY, lw, ld, fx, glintFx = null) {
    const l = String(legsRaw?.item || legsRaw || '').toLowerCase().replace(/^minecraft:/, '');
    if (!l) return;
    const mat = this._resolveArmorMat(l);
    if (!mat) return;
    const afx = glintFx ? { ...fx, ...glintFx } : fx;
    const waistTex = `armor_${mat}_leg_waist`;
    const legTex = `armor_${mat}_leg`;
    parent.add(this._entityTexBox(0.50, 0.20, 0.30, waistTex, 0, waistY, 0, afx));
    if (legLPiv) {
      legLPiv.add(this._entityTexBox(lw + 0.045, 0.40, ld + 0.045, legTex, 0, legY, 0, { ...afx, cutout: true, side: THREE.DoubleSide }));
    }
    if (legRPiv) {
      legRPiv.add(this._entityTexBox(lw + 0.045, 0.40, ld + 0.045, legTex, 0, legY, 0, { ...afx, cutout: true, side: THREE.DoubleSide }));
    }
  }

  _addMobBoot(legPivot, bootsRaw, by, lw, ld, fx, glintFx = null) {
    const b = String(bootsRaw?.item || bootsRaw || '').toLowerCase().replace(/^minecraft:/, '');
    if (!b) return;
    const mat = this._resolveArmorMat(b);
    if (!mat) return;
    const afx = glintFx ? { ...fx, ...glintFx } : fx;
    const bootTex = `armor_${mat}_boot`;
    legPivot.add(this._entityTexBox(lw + 0.055, 0.24, ld + 0.055, bootTex, 0, by, 0, afx));
    legPivot.add(this._entityTexBox(lw + 0.06, 0.07, ld + 0.085, bootTex, 0, by - 0.08, 0.02, afx));
  }

  _addOffhandTotem(parent, x, y, z, fx) {
    const t = new THREE.Group();
    t.position.set(x, y, z);
    t.rotation.set(-0.25, 0.22, 0.08);
    t.add(this._entityBox(0.14, 0.14, 0.06, 0xeab308, 0, 0.10, 0, fx));
    t.add(this._entityBox(0.10, 0.14, 0.055, 0xd97706, 0, -0.04, 0, fx));
    t.add(this._entityBox(0.28, 0.07, 0.04, 0xfacc15, 0, 0.02, 0, fx));
    const eyeL = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0x22c55e));
    eyeL.scale.set(0.032, 0.032, 0.014);
    eyeL.position.set(-0.032, 0.11, 0.034);
    eyeL.userData._mergeSpec = { type: 'basic', colorHex: 0x22c55e, opacity: 1.0, transparent: false, depthWrite: true };
    const eyeR = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0x22c55e));
    eyeR.scale.set(0.032, 0.032, 0.014);
    eyeR.position.set(0.032, 0.11, 0.034);
    eyeR.userData._mergeSpec = { type: 'basic', colorHex: 0x22c55e, opacity: 1.0, transparent: false, depthWrite: true };
    t.add(eyeL, eyeR);
    parent.add(t);
  }

  _addVillagerHeadwearAndBadge(headGrp, bodyGrp, vMeta, fx, hasHelmet = false) {
    if (!vMeta) return;
    const vp = vMeta.prof;
    const vb = vMeta.biome || 'plains';
    // Profession level belt gem badge (stone/iron/gold/emerald/diamond) on right hip (merged -> 0 extra DC!)
    if (vp && vMeta.levelName) {
      const badgeHexMap = {
        stone: 0x9ca3af,
        iron: 0xe2e8f0,
        gold: 0xfacc15,
        emerald: 0x10b981,
        diamond: 0x38bdf8,
      };
      const badgeHex = badgeHexMap[vMeta.levelName] ?? 0x9ca3af;
      bodyGrp.add(this._entityBox(0.08, 0.11, 0.05, 0x3f2e1e, 0.14, 0.84, 0.155, fx));
      bodyGrp.add(this._entityBox(0.055, 0.08, 0.04, badgeHex, 0.14, 0.84, 0.168, fx));
    }
    if (hasHelmet) return;
    // Authentic 3D Minecraft 1.21.4 Profession & Biome Headwear (merged into entityAtlas -> 0 extra DC!)
    if (vp === 'farmer') {
      headGrp.add(this._entityTexBox(0.80, 0.05, 0.80, 'mob_villager_hat_straw', 0, 0.50, 0, fx));
      headGrp.add(this._entityTexBox(0.52, 0.15, 0.52, 'mob_villager_hat_straw', 0, 0.60, 0, fx));
    } else if (vp === 'librarian') {
      headGrp.add(this._entityTexBox(0.52, 0.09, 0.52, 'mob_villager_hat_book', 0, 0.60, 0, fx));
      headGrp.add(this._entityBox(0.14, 0.04, 0.14, 0xeab308, 0, 0.66, 0, fx));
    } else if (vp === 'fisherman') {
      headGrp.add(this._entityTexBox(0.68, 0.05, 0.68, 'mob_villager_hat_fisherman', 0, 0.50, 0, fx));
      headGrp.add(this._entityTexBox(0.52, 0.16, 0.52, 'mob_villager_hat_fisherman', 0, 0.60, 0, fx));
    } else if (vp === 'shepherd') {
      headGrp.add(this._entityTexBox(0.58, 0.06, 0.58, 'mob_villager_hat_shepherd', 0, 0.50, 0, fx));
      headGrp.add(this._entityTexBox(0.52, 0.16, 0.52, 'mob_villager_hat_shepherd', 0, 0.60, 0, fx));
    } else if (vp === 'armorer') {
      headGrp.add(this._entityTexBox(0.52, 0.14, 0.52, 'mob_villager_hat_armorer', 0, 0.58, 0, fx));
      headGrp.add(this._entityTexBox(0.46, 0.16, 0.05, 'mob_villager_hat_armorer', 0, 0.41, 0.265, fx));
    } else if (vp === 'cartographer') {
      headGrp.add(this._entityBox(0.15, 0.15, 0.03, 0xd4a428, 0.11, 0.25, 0.255, fx));
      headGrp.add(this._entityBox(0.10, 0.10, 0.035, 0x38bdf8, 0.11, 0.25, 0.258, { transparent: true, opacity: 0.65, ...fx }));
      headGrp.add(this._entityBox(0.50, 0.04, 0.50, 0x7c542c, 0, 0.27, 0, fx));
    } else if (vp === 'butcher') {
      // Red/white cloth Butcher headband wrapped around brow
      headGrp.add(this._entityTexBox(0.52, 0.10, 0.52, 'mob_villager_hat_butcher', 0, 0.44, 0, fx));
    } else if (vp === 'fletcher') {
      // Warm brown Fletcher cap with crisp white side feather
      headGrp.add(this._entityTexBox(0.52, 0.14, 0.52, 'mob_villager_hat_fletcher', 0, 0.57, 0, fx));
      const fFeather = this._entityBox(0.05, 0.22, 0.05, 0xf8fafc, -0.28, 0.64, -0.02, fx);
      fFeather.rotation.z = 0.28;
      headGrp.add(fFeather);
    } else if (vb === 'desert') {
      // Desert Villager folded cloth turban with golden brow band
      headGrp.add(this._entityTexBox(0.54, 0.18, 0.54, 'mob_villager_hat_desert', 0, 0.58, 0, fx));
      headGrp.add(this._entityBox(0.55, 0.05, 0.55, 0xeab308, 0, 0.51, 0, fx));
    } else if (vb === 'swamp') {
      // Swamp Villager lily-pad leaf hat
      headGrp.add(this._entityTexBox(0.62, 0.07, 0.62, 'mob_villager_hat_swamp', 0, 0.57, 0, fx));
      headGrp.add(this._entityTexBox(0.40, 0.06, 0.40, 'mob_villager_hat_swamp', 0, 0.63, 0, fx));
    }
  }

  _getBeamMat(colorHex, opacity = 0.85) {
    const opKey = Math.round(Math.max(0, Math.min(1, opacity)) * 1000);
    const key = `${colorHex}|${opKey}`;
    let mat = this._beamMatCache.get(key);
    if (!mat) {
      mat = new THREE.MeshBasicMaterial({
        color: colorHex,
        transparent: true,
        opacity: opKey / 1000,
        depthWrite: false,
        side: THREE.DoubleSide,
      });
      mat.userData.shared = true;
      this._beamMatCache.set(key, mat);
    }
    return mat;
  }

  _getGuardianBeamMat() {
    if (!this._guardianBeamMat) {
      this._guardianBeamMat = new THREE.MeshBasicMaterial({
        color: 0xf59e0b,
        transparent: true,
        opacity: 0.88,
        depthWrite: false,
        side: THREE.DoubleSide,
      });
      this._guardianBeamMat.userData.shared = true;
    }
    return this._guardianBeamMat;
  }

  _buildBeamMesh(originLocal, targetLocal, colorHex, radius = 0.075, opacity = 0.85, { mat = null } = {}) {
    const dir = new THREE.Vector3().subVectors(targetLocal, originLocal);
    const len = Math.max(0.1, dir.length());
    const mid = new THREE.Vector3().addVectors(originLocal, targetLocal).multiplyScalar(0.5);
    const useMat = mat || this._getBeamMat(colorHex, opacity);
    const beam = new THREE.Mesh(this.geoCube, useMat);
    beam.position.copy(mid);
    beam.scale.set(radius * 2, len, radius * 2);
    beam.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir.normalize());
    beam.renderOrder = 4;
    return beam;
  }

  _buildEntityMesh(ent) {
    const grp = new THREE.Group();
    const [ex, ey, ez] = ent.pos || [0, 0, 0];
    const et = resolveEntityType(ent);

    if (et === 'item') {
      grp.position.set(ex, ey + 0.28, ez);
      grp.userData.isDroppedItem = true;
      const nm = String(ent.item || 'diamond').toLowerCase().replace(/^minecraft:/, '');
      const cnt = Number(ent.count || 1);
      const catItem = getCatalogEntry(nm);
      const isBlockDrop =
        nm.includes('shulker') || nm.includes('cobble') || nm.includes('stone') || nm.includes('wool') ||
        nm === 'iron_block' || nm === 'gold_block' ||
        (!!catItem && nm !== 'bamboo' && nm !== 'cake' && nm !== 'hopper' && nm !== 'cauldron' && nm !== 'brewing_stand' && nm !== 'bell' && nm !== 'flower_pot' && nm !== 'repeater' && nm !== 'comparator' && !nm.endsWith('_door'));
      if (isBlockDrop) {
        let sixFaces;
        if (nm.includes('shulker')) {
          const pfx = nm === 'shulker_box' || !nm.endsWith('_shulker_box') ? 'shulker' : `shulker_${nm.slice(0, -'_shulker_box'.length)}`;
          sixFaces = [`${pfx}_side`, `${pfx}_side`, `${pfx}_top`, `${pfx}_bottom`, `${pfx}_side`, `${pfx}_side`];
        } else if (catItem) {
          sixFaces = this._catalogSixFaces(nm, nm);
        } else {
          const fb = nm.includes('cobble') ? 'cobblestone' : nm.includes('wool') ? 'white_wool' : nm === 'iron_block' ? 'iron_block' : nm === 'gold_block' ? 'gold_block' : 'smooth_stone';
          sixFaces = [fb, fb, fb, fb, fb, fb];
        }
        const sc = nm.includes('shulker') ? 0.34 : 0.26;
        const extra = catItem?.tr ? { cutout: true, side: THREE.DoubleSide } : {};
        // W18-GL4: Build dropped block cubes via _entityTexBox + merge -> folds directly into _dynMobAtlasMesh (0 extra DC!)
        grp.add(this._entityTexBox(sc, sc, sc, sixFaces, 0, 0, 0, extra));
        if (cnt > 1) {
          grp.add(this._entityTexBox(0.24, 0.24, 0.24, sixFaces, 0.11, 0.07, 0.09, extra));
        }
        this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      } else {
        // W18-GL4: Batch dropped sprite items into entityAtlas cutout quads -> collapses ALL dropped items into 1 DC (_dynMobCutoutAtlasMesh)!
        const itemTile = this.entityAtlas ? this.entityAtlas.getTile(`item_${nm}`) : null;
        if (itemTile) {
          const pos = [];
          const norm = [];
          const uv = [];
          const col = [];
          const pushQuad = (ox, oy, oz, sz) => {
            const h = sz * 0.5;
            const pts = [
              [ox - h, oy - h, oz, itemTile.u0, itemTile.v0],
              [ox + h, oy - h, oz, itemTile.u1, itemTile.v0],
              [ox + h, oy + h, oz, itemTile.u1, itemTile.v1],
              [ox - h, oy + h, oz, itemTile.u0, itemTile.v1],
            ];
            for (const idx of [0, 1, 2, 0, 2, 3]) {
              const p = pts[idx];
              pos.push(p[0], p[1], p[2]);
              norm.push(0, 0, 1);
              uv.push(p[3], p[4]);
              col.push(1, 1, 1);
            }
          };
          pushQuad(0, 0, 0, 0.44);
          if (cnt > 1) pushQuad(0.08, 0.05, 0.05, 0.38);
          const geo = new THREE.BufferGeometry();
          geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
          geo.setAttribute('normal', new THREE.Float32BufferAttribute(norm, 3));
          geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
          geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
          geo.setAttribute('aEmissive', new THREE.Float32BufferAttribute(new Float32Array(pos.length), 3));
          geo.computeBoundingBox();
          geo.computeBoundingSphere();
          geo.userData.disposeGeo = true;
          const m = new THREE.Mesh(geo, this._makeEntityAtlasMat({ cutout: true, side: THREE.DoubleSide, useVertexEmissive: true }));
          m.castShadow = false;
          m.receiveShadow = true;
          grp.add(m);
        } else {
          const mat = this._makeItemSpriteMat(`item_${nm}`);
          const sp = new THREE.Sprite(mat);
          sp.scale.set(0.46, 0.46, 1);
          grp.add(sp);
          if (cnt > 1) {
            const sp2 = new THREE.Sprite(mat);
            sp2.scale.set(0.40, 0.40, 1);
            sp2.position.set(0.10, 0.06, 0.06);
            grp.add(sp2);
          }
        }
      }
      return grp;
    }

    if (et === 'primed_tnt') {
      grp.position.set(ex, ey + 0.49, ez);
      const fuse = typeof ent.fuse === 'number' ? ent.fuse : 79;
      const fuseFlash = Math.floor(fuse / 5) % 2 === 0;
      const swell = fuse <= 10 ? (1.0 + Math.pow(Math.max(0, 10 - fuse) / 10, 2) * 0.35) : 1.0;
      const isUw = !!ent.underwater_tnt;
      const tntFaces = isUw
        ? ['tnt_underwater_side', 'tnt_underwater_side', 'tnt_underwater_top', 'tnt_underwater_bottom', 'tnt_underwater_side', 'tnt_underwater_side']
        : ['tnt_side', 'tnt_side', 'tnt_top', 'tnt_bottom', 'tnt_side', 'tnt_side'];
      // W19-V5: Primed TNT & Underwater TNT batched directly onto `_dynMobAtlasMesh` with `aEmissive` blink (0 extra DC)!
      grp.add(this._entityTexBox(
        0.98 * swell,
        0.98 * (fuse <= 10 ? 1.0 - (10 - fuse) * 0.015 : 1.0),
        0.98 * swell,
        tntFaces,
        0, 0, 0,
        fuseFlash ? { emissive: isUw ? 0xbae6fd : 0xffffff, emissiveIntensity: 0.56 } : {},
      ));
      const sparkHex = fuseFlash ? 0xfef08a : (isUw ? 0x38bdf8 : 0xff8c1a);
      const spark = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(sparkHex));
      spark.scale.set(0.14, 0.14, 0.14);
      spark.position.set(0, 0.54, 0);
      spark.userData._mergeSpec = { type: 'basic', colorHex: sparkHex, opacity: 1.0, transparent: false, depthWrite: true };
      grp.add(spark);
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    if (et === 'falling_block') {
      grp.position.set(ex, ey + 0.49, ez);
      const blkId = String(ent.block || 'sand').toLowerCase().replace(/^minecraft:/, '');
      if (blkId === 'anvil' || blkId === 'chipped_anvil' || blkId === 'damaged_anvil') {
        const topTex = blkId === 'chipped_anvil' ? 'chipped_anvil_top' : (blkId === 'damaged_anvil' ? 'damaged_anvil_top' : 'anvil_top');
        const af = { up: { tex: 'anvil' }, down: { tex: 'anvil' }, north: { tex: 'anvil' }, south: { tex: 'anvil' }, east: { tex: 'anvil' }, west: { tex: 'anvil' } };
        const anvMesh = this._makeMcElementsMerged([
          { from: [2, 0, 2], to: [14, 4, 14], faces: af },
          { from: [3, 4, 4], to: [13, 5, 12], faces: af },
          { from: [4, 5, 6], to: [12, 10, 10], faces: af },
          { from: [0, 10, 3], to: [16, 16, 13], faces: { ...af, up: { tex: topTex, uv: [3, 0, 13, 16], rot: 90 } } },
        ], 1.0);
        anvMesh.scale.setScalar(0.98);
        grp.add(anvMesh);
        return grp;
      }
      if (blkId === 'dragon_egg') {
        const df = { up: { tex: 'dragon_egg' }, down: { tex: 'dragon_egg' }, north: { tex: 'dragon_egg' }, south: { tex: 'dragon_egg' }, east: { tex: 'dragon_egg' }, west: { tex: 'dragon_egg' } };
        const eggMesh = this._makeMcElementsMerged([
          { from: [2, 0, 2], to: [14, 3, 14], faces: df },
          { from: [1, 3, 1], to: [15, 9, 15], faces: df },
          { from: [2, 9, 2], to: [14, 13, 14], faces: df },
          { from: [4, 13, 4], to: [12, 16, 12], faces: df },
        ], 1.0);
        eggMesh.scale.setScalar(0.98);
        grp.add(eggMesh);
        return grp;
      }
      if (blkId === 'pointed_dripstone') {
        const dFaces = { up: { tex: 'dripstone_block' }, down: { tex: 'dripstone_block' }, north: { tex: 'dripstone_block' }, south: { tex: 'dripstone_block' }, east: { tex: 'dripstone_block' }, west: { tex: 'dripstone_block' } };
        const dMesh = this._makeMcElementsMerged([
          { from: [3.25, 11, 3.25], to: [12.75, 16, 12.75], faces: dFaces },
          { from: [5, 5, 5], to: [11, 11, 11], faces: dFaces },
          { from: [6.75, 0, 6.75], to: [9.25, 5, 9.25], faces: dFaces },
        ], 1.0);
        dMesh.scale.setScalar(0.98);
        grp.add(dMesh);
        return grp;
      }
      const sixFaces = blkId === 'tnt'
        ? ['tnt_side', 'tnt_side', 'tnt_top', 'tnt_bottom', 'tnt_side', 'tnt_side']
        : this._catalogSixFaces(blkId, blkId);
      const res = this._resolveGroupedBoxResources(sixFaces, 1.0);
      const m = new THREE.Mesh(res.geo, res.mat);
      m.scale.setScalar(0.98);
      m.castShadow = true;
      m.receiveShadow = true;
      grp.add(m);
      return grp;
    }

    if (et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart' || et === 'furnace_minecart') {
      const ori = this._getMinecartOrientation(ent);
      grp.position.set(ex, ey + ori.yLift, ez);
      grp.rotation.order = 'YXZ';
      grp.rotation.y = ori.yaw;
      grp.rotation.x = ori.pitch;
      // W16-GL6: Build minecart hull + payload with entityAtlas boxes so hull + cargo collapse to 1 DC and fold into _staticMobAtlasMesh when stationary!
      const hull = new THREE.Group();
      hull.rotation.y = Math.PI / 2;
      grp.add(hull);
      const hullBoxes = [
        [0.88, 0.08, 0.70, 'minecart_bottom', 0, 0.10, 0],
        [0.88, 0.42, 0.08, 'minecart_side', 0, 0.31, 0.31],
        [0.88, 0.42, 0.08, 'minecart_side', 0, 0.31, -0.31],
        [0.08, 0.42, 0.54, 'minecart_side', 0.40, 0.31, 0],
        [0.08, 0.42, 0.54, 'minecart_side', -0.40, 0.31, 0],
        [0.76, 0.06, 0.54, 'minecart_bottom', 0, 0.15, 0],
        [0.16, 0.12, 0.06, 'minecart_side', -0.26, 0.06, -0.30],
        [0.16, 0.12, 0.06, 'minecart_side', -0.26, 0.06, 0.30],
        [0.16, 0.12, 0.06, 'minecart_side', 0.26, 0.06, -0.30],
        [0.16, 0.12, 0.06, 'minecart_side', 0.26, 0.06, 0.30],
      ];
      for (let hi = 0; hi < hullBoxes.length; hi++) {
        const hb = hullBoxes[hi];
        hull.add(this._entityTexBox(hb[0], hb[1], hb[2], hb[3], hb[4], hb[5], hb[6]));
      }

      const variant = ent.variant || (
        et === 'hopper_minecart' ? 'hopper'
          : et === 'chest_minecart' ? 'chest'
            : et === 'tnt_minecart' ? 'tnt'
              : et === 'furnace_minecart' ? 'furnace'
                : 'normal'
      );
      if (variant === 'hopper') {
        const cargoTier = getMinecartCargoTier(ent, variant);
        hull.add(this._entityTexBox(0.64, 0.18, 0.07, 'hopper', 0, 0.55, 0.235));
        hull.add(this._entityTexBox(0.64, 0.18, 0.07, 'hopper', 0, 0.55, -0.235));
        hull.add(this._entityTexBox(0.07, 0.18, 0.40, 'hopper', 0.285, 0.55, 0));
        hull.add(this._entityTexBox(0.07, 0.18, 0.40, 'hopper', -0.285, 0.55, 0));
        hull.add(this._entityTexBox(0.50, 0.08, 0.40, 'hopper_inside', 0, 0.54, 0));
        hull.add(this._entityTexBox(0.42, 0.20, 0.38, 'hopper', 0, 0.36, 0));
        if (cargoTier === 'partial') {
          hull.add(this._entityTexBox(0.46, 0.06, 0.36, 'barrel_top', 0, 0.595, 0));
        } else if (cargoTier === 'full') {
          hull.add(this._entityTexBox(0.48, 0.08, 0.38, 'barrel_top', 0, 0.625, 0));
          hull.add(this._entityTexBox(0.26, 0.05, 0.22, 'gold_block', 0, 0.67, 0));
        }
      } else if (variant === 'chest') {
        const cargoTier = getMinecartCargoTier(ent, variant);
        hull.add(this._entityTexBox(
          0.62, 0.54, 0.54,
          ['chest_side', 'chest_side', 'chest_top', 'chest_top', 'chest_front', 'chest_side'],
          0, 0.46, 0,
        ));
        if (cargoTier === 'partial' || cargoTier === 'full') {
          hull.add(this._entityTexBox(0.09, 0.15, 0.05, 'gold_block', 0, 0.50, 0.285));
        }
        if (cargoTier === 'full') {
          hull.add(this._entityTexBox(0.64, 0.044, 0.56, 'gold_block', 0, 0.74, 0));
        }
      } else if (variant === 'tnt') {
        const fuse = typeof ent.fuse === 'number' ? ent.fuse : -1;
        const lateFuse = fuse >= 0 && fuse <= 10;
        const flash = fuse >= 0 && Math.floor(fuse / 5) % 2 === 0;
        const swell = lateFuse ? (1.0 + Math.pow(Math.max(0, 10 - fuse) / 10, 2) * 0.32) : 1.0;
        const sy = lateFuse ? (1.0 - (10 - fuse) * 0.015) : 1.0;
        const tntFx = flash ? { emissive: 0xffffff, emissiveIntensity: 0.52 } : {};
        hull.add(this._entityTexBox(
          0.62 * swell, 0.54 * sy, 0.54 * swell,
          ['tnt_side', 'tnt_side', 'tnt_top', 'tnt_bottom', 'tnt_side', 'tnt_side'],
          0, 0.46, 0, tntFx,
        ));
        if (lateFuse) {
          const spHex = flash ? 0xfef08a : 0xff8c1a;
          const sp = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(spHex));
          sp.scale.set(0.14, 0.14, 0.14);
          sp.position.set(0, 0.46 + 0.27 * sy + 0.09, 0);
          sp.userData._mergeSpec = { type: 'basic', colorHex: spHex, opacity: 1.0, transparent: false, depthWrite: true };
          hull.add(sp);
        }
      } else if (variant === 'furnace') {
        const fuelLit = Number(ent.fuel || 0) > 0 || !!ent.lit;
        const frontTex = fuelLit ? 'furnace_on' : 'furnace';
        const fFx = fuelLit ? { emissive: 0xff6b1a, emissiveIntensity: 0.42 } : {};
        hull.add(this._entityTexBox(
          0.62, 0.54, 0.54,
          [frontTex, 'furnace_side', 'furnace_top', 'furnace_top', 'furnace_side', 'furnace_side'],
          0, 0.46, 0, fFx,
        ));
        if (fuelLit) {
          hull.add(this._entityTexBox(0.02, 0.16, 0.30, 'magma_block', 0.315, 0.36, 0, fFx));
        }
      }
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    if (et === 'mob') {
      grp.position.set(ex, ey, ez);
      const mob = String(ent.mob || 'sheep').toLowerCase();
      const hurt = Number(ent.hurt_cooldown || 0) > 5;
      const fire = Number(ent.on_fire || 0) > 0;
      const glowing = Number(ent.glowing_ticks || 0) > 0 || !!ent.glowing;
      const fx = hurt
        ? { emissive: 0xd92626, emissiveIntensity: 0.32 }
        : {};
      // Track 2.4: Authentic Vanilla AgeableListModel baby proportions (0.5x body/limbs, 0.8x head!)
      const isBaby = !!ent.baby;
      if (isBaby) grp.scale.setScalar(0.5);
      const makeHeadGroup = (py, pz = 0) => {
        const hg = new THREE.Group();
        hg.position.set(0, py, pz);
        if (isBaby) hg.scale.setScalar(1.6); // 0.5 * 1.6 = 0.8x exact vanilla baby head!
        grp.add(hg);
        return hg;
      };
      const vel = ent.vel || ent.velocity;
      if (Array.isArray(vel) && vel.length >= 3) {
        const vx = Number(vel[0]) || 0;
        const vz = Number(vel[2]) || 0;
        if (vx * vx + vz * vz > 1e-4) {
          grp.rotation.y = Math.atan2(vx, vz);
        }
      }

      const swingLimbs = [];
      const addLimb = (mesh, pivotY, sign, amp = 0.52) => {
        const piv = new THREE.Group();
        piv.position.set(mesh.position.x, pivotY, mesh.position.z);
        mesh.position.set(0, mesh.position.y - pivotY, 0);
        piv.add(mesh);
        grp.add(piv);
        swingLimbs.push({ pivot: piv, sign, amp });
        return piv;
      };

      if (mob === 'sheep') {
        const sheared = !!ent.sheared;
        let woolColor = null;
        if (ent.color !== undefined && ent.color !== null) {
          if (typeof ent.color === 'number') woolColor = SHEEP_WOOL_BY_IDX[(ent.color | 0) & 15];
          else {
            const cname = String(ent.color).toLowerCase().replace(/^minecraft:/, '');
            if (SHEEP_WOOL_HEX[cname] !== undefined) woolColor = SHEEP_WOOL_HEX[cname];
          }
        }
        const woolFx = woolColor !== null && woolColor !== 0xffffff ? { ...fx, color: woolColor } : fx;
        // 4 legs (official sheep.png hooves + sheep_fur.png upper wool cuffs, seated cleanly into body!)
        for (const lx of [-0.20, 0.20]) {
          for (const lz of [-0.30, 0.30]) {
            const sign = (lx * lz > 0) ? 1 : -1;
            const piv = addLimb(this._entityTexBox(0.18, 0.52, 0.18, 'mob_sheep_leg', lx, 0.26, lz, fx), 0.50, sign, 0.48);
            if (!sheared) {
              piv.add(this._entityTexBox(0.22, 0.24, 0.22, 'mob_sheep_leg_wool', 0, -0.10, 0, woolFx));
            }
          }
        }
        // Body: official sheep_fur.png fluffy tinted wool vs sheared sheep.png skin (zero gap above legs!)
        grp.add(this._entityTexBox(
          sheared ? 0.56 : 0.78,
          sheared ? 0.44 : 0.64,
          sheared ? 0.90 : 1.06,
          sheared ? 'mob_sheep_skin' : 'mob_sheep_wool',
          0, 0.69, 0, sheared ? fx : woolFx,
        ));
        // Head with official 6x6 Minecraft sheep face on +Z + head side UV + wool hood on back/top
        const shSide = 'mob_sheep_head_side';
        const shTop = sheared ? 'mob_sheep_head_side' : 'mob_sheep_head_wool';
        const shHead = makeHeadGroup(0.94, 0.52);
        shHead.add(this._entityTexBox(
          0.38, 0.38, 0.48,
          [shSide, shSide, shTop, shSide, 'mob_sheep_face', shTop],
          0, 0, 0.10, fx,
        ));
        if (!sheared) {
          shHead.add(this._entityTexBox(0.44, 0.44, 0.34, 'mob_sheep_head_wool', 0, 0.02, 0, woolFx));
        }
      } else if (mob === 'iron_golem') {
        // Track 2.2: Authentic Iron Golem crackiness overlays (75% / 50% / 25% HP -> low/medium/high)
        const crackTier = resolveIronGolemCrack(ent);
        const igIron = crackTier ? `mob_iron_golem_iron_crack_${crackTier}` : 'mob_iron_golem_iron';
        const igBody = crackTier ? `mob_iron_golem_body_crack_${crackTier}` : 'mob_iron_golem_body';
        const igFace = crackTier ? `mob_iron_golem_face_crack_${crackTier}` : 'mob_iron_golem_face';
        // Thick weathered iron legs (0..0.96)
        addLimb(this._entityTexBox(0.34, 0.96, 0.34, igIron, -0.24, 0.48, 0, fx), 0.96, 1, 0.42);
        addLimb(this._entityTexBox(0.34, 0.96, 0.34, igIron, 0.24, 0.48, 0, fx), 0.96, -1, 0.42);
        // Waist + vine-wrapped massive chest
        grp.add(this._entityTexBox(0.58, 0.34, 0.42, igIron, 0, 1.13, 0, fx));
        grp.add(this._entityTexBox(
          1.06, 0.88, 0.62,
          [igIron, igIron, igIron, igIron, igBody, igBody],
          0, 1.72, 0, fx,
        ));
        // Long hanging iron arms (seated flush into torso)
        addLimb(this._entityTexBox(0.28, 1.56, 0.32, igIron, -0.66, 1.36, 0, fx), 2.08, -1, 0.36);
        addLimb(this._entityTexBox(0.28, 1.56, 0.32, igIron, 0.66, 1.36, 0, fx), 2.08, 1, 0.36);
        // Iconic Iron Golem head with pixel brow, glowing crimson eyes & textured iron villager nose
        grp.add(this._entityTexBox(
          0.48, 0.56, 0.48,
          [igIron, igIron, igIron, igIron, igFace, igIron],
          0, 2.42, 0.08, fx,
        ));
        grp.add(this._entityTexBox(0.12, 0.22, 0.14, 'mob_iron_golem_nose', 0, 2.28, 0.35, fx));
        const golemEyeMat = this._makeFullbrightMat(0xdc2626);
        for (const gx of [-0.11, 0.11]) {
          const ge = new THREE.Mesh(this.geoCube, golemEyeMat);
          ge.scale.set(0.085, 0.055, 0.014);
          ge.position.set(gx, 2.42, 0.324);
          ge.userData._mergeSpec = { type: 'basic', colorHex: 0xdc2626, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(ge);
        }
      } else if (mob === 'chicken') {
        addLimb(this._entityBox(0.08, 0.20, 0.08, 0xd8a62a, -0.09, 0.10, 0, fx), 0.20, 1, 0.55);
        addLimb(this._entityBox(0.08, 0.20, 0.08, 0xd8a62a, 0.09, 0.10, 0, fx), 0.20, -1, 0.55);
        grp.add(this._entityTexBox(0.36, 0.32, 0.44, 'mob_chicken_feather', 0, 0.36, 0, fx));
        // Left and right feathered wings
        grp.add(this._entityTexBox(0.06, 0.22, 0.32, 'mob_chicken_feather', -0.21, 0.38, -0.02, fx));
        grp.add(this._entityTexBox(0.06, 0.22, 0.32, 'mob_chicken_feather', 0.21, 0.38, -0.02, fx));
        const ckHead = makeHeadGroup(0.56, 0.22);
        ckHead.add(this._entityTexBox(
          0.22, 0.26, 0.22,
          ['mob_chicken_feather', 'mob_chicken_feather', 'mob_chicken_feather', 'mob_chicken_feather', 'mob_chicken_face', 'mob_chicken_feather'],
          0, 0, 0, fx,
        ));
        ckHead.add(this._entityBox(0.14, 0.08, 0.12, 0xe8a825, 0, -0.02, 0.14, fx));
        ckHead.add(this._entityBox(0.08, 0.08, 0.06, 0xd92626, 0, -0.10, 0.12, fx));
      } else if (mob === 'creeper') {
        const swellRaw = Math.max(0, Number(ent.creeper_swell || 0));
        const swellFrac = Math.min(1, swellRaw / 30);
        const crFx = (swellRaw > 0 && (Math.floor(swellRaw / 3) % 2 === 0))
          ? { emissive: 0xffffff, emissiveIntensity: 0.45 + swellFrac * 0.45, ...fx }
          : fx;
        if (swellRaw > 0) {
          const sxz = 1.0 + swellFrac * 0.28;
          const sy = 1.0 - swellFrac * 0.10;
          grp.scale.multiply(this._tmpVec3.set(sxz, sy, sxz));
        }
        for (const lx of [-0.15, 0.15]) {
          for (const lz of [-0.14, 0.14]) {
            addLimb(this._entityTexBox(0.20, 0.38, 0.20, 'mob_creeper_skin', lx, 0.19, lz, crFx), 0.38, (lx * lz > 0) ? 1 : -1, 0.5);
          }
        }
        grp.add(this._entityTexBox(0.46, 0.84, 0.28, 'mob_creeper_skin', 0, 0.80, 0, crFx));
        grp.add(this._entityTexBox(
          0.48, 0.48, 0.48,
          ['mob_creeper_skin', 'mob_creeper_skin', 'mob_creeper_skin', 'mob_creeper_skin', 'mob_creeper_face', 'mob_creeper_skin'],
          0, 1.46, 0, crFx,
        ));
        if (ent.charged || ent.powered) {
          // Charged Creeper translucent electric cyan aura shell (merged into 1 mesh by _mergeEntityBoxesByMat!)
          const auraMat = this._makeFullbrightMat(0x38bdf8, { opacity: 0.30, transparent: true, depthWrite: false });
          const auraSpec = { type: 'basic', colorHex: 0x38bdf8, opacity: 0.30, transparent: true, depthWrite: false };
          const auraBody = new THREE.Mesh(this.geoCube, auraMat);
          auraBody.scale.set(0.60, 0.96, 0.42);
          auraBody.position.set(0, 0.80, 0);
          auraBody.renderOrder = 2;
          auraBody.userData._mergeSpec = auraSpec;
          const auraHead = new THREE.Mesh(this.geoCube, auraMat);
          auraHead.scale.set(0.60, 0.60, 0.60);
          auraHead.position.set(0, 1.46, 0);
          auraHead.renderOrder = 2;
          auraHead.userData._mergeSpec = auraSpec;
          grp.add(auraBody, auraHead);
        }
      } else if (mob === 'enderman') {
        const endHeld = String(ent.enderman_held_block || '').toLowerCase().replace(/^minecraft:/, '');
        addLimb(this._entityTexBox(0.14, 1.45, 0.14, 'mob_enderman_body', -0.14, 0.725, 0, fx), 1.45, 1, 0.42);
        addLimb(this._entityTexBox(0.14, 1.45, 0.14, 'mob_enderman_body', 0.14, 0.725, 0, fx), 1.45, -1, 0.42);
        grp.add(this._entityTexBox(0.44, 0.76, 0.24, 'mob_enderman_body', 0, 1.83, 0, fx));
        if (endHeld) {
          // W19-V1: Enderman pitched arms holding 0.50-scale block between hands (0 extra DC via entityAtlas)!
          const armL = this._entityTexBox(0.12, 1.35, 0.12, 'mob_enderman_body', -0.28, 1.62, 0.30, fx);
          armL.rotation.x = -0.52;
          const armR = this._entityTexBox(0.12, 1.35, 0.12, 'mob_enderman_body', 0.28, 1.62, 0.30, fx);
          armR.rotation.x = -0.52;
          grp.add(armL, armR);
          const blkFaces = this._catalogSixFaces(endHeld, endHeld);
          const blkCat = getCatalogEntry(endHeld);
          grp.add(this._entityTexBox(0.50, 0.50, 0.50, blkFaces, 0, 1.05, 0.46, blkCat?.tr ? { cutout: true, side: THREE.DoubleSide, ...fx } : fx));
        } else {
          addLimb(this._entityTexBox(0.12, 1.35, 0.12, 'mob_enderman_body', -0.28, 1.54, 0, fx), 2.18, -1, 0.32);
          addLimb(this._entityTexBox(0.12, 1.35, 0.12, 'mob_enderman_body', 0.28, 1.54, 0, fx), 2.18, 1, 0.32);
        }
        grp.add(this._entityTexBox(
          0.46, 0.46, 0.46,
          ['mob_enderman_body', 'mob_enderman_body', 'mob_enderman_body', 'mob_enderman_body', 'mob_enderman_face', 'mob_enderman_body'],
          0, 2.44, 0, fx,
        ));
        // W19-GL3: Fullbright magenta Enderman eyes via _mergeSpec -> folds into entityAtlas via `aEmissive` (0 extra DC)!
        const emEyeOuter = this._makeFullbrightMat(0xf0abfc);
        const emEyePupil = this._makeFullbrightMat(0xe879f9);
        for (const exOff of [-0.12, 0.12]) {
          const eo = new THREE.Mesh(this.geoCube, emEyeOuter);
          eo.scale.set(0.15, 0.055, 0.012);
          eo.position.set(exOff, 2.41, 0.234);
          eo.userData._mergeSpec = { type: 'basic', colorHex: 0xf0abfc, opacity: 1.0, transparent: false, depthWrite: true };
          const ep = new THREE.Mesh(this.geoCube, emEyePupil);
          ep.scale.set(0.06, 0.055, 0.016);
          ep.position.set(exOff, 2.41, 0.237);
          ep.userData._mergeSpec = { type: 'basic', colorHex: 0xe879f9, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(eo, ep);
        }
      } else if (mob === 'mooshroom') {
        const isBrown = ent.mooshroom_brown === true || String(ent.variant || ent.props?.variant || '').toLowerCase() === 'brown';
        const bodyTex = isBrown ? 'mob_mooshroom_brown_hide' : 'mob_mooshroom_red_hide';
        const faceTex = isBrown ? 'mob_mooshroom_brown_face' : 'mob_mooshroom_red_face';
        const mushTex = isBrown ? 'brown_mushroom' : 'red_mushroom';
        for (const lx of [-0.20, 0.20]) {
          for (const lz of [-0.30, 0.30]) {
            addLimb(this._entityTexBox(0.18, 0.52, 0.18, bodyTex, lx, 0.26, lz, fx), 0.52, (lx * lz > 0) ? 1 : -1, 0.48);
          }
        }
        grp.add(this._entityTexBox(0.70, 0.62, 1.04, bodyTex, 0, 0.82, 0, fx));
        const mhHead = makeHeadGroup(1.02, 0.56);
        mhHead.add(this._entityTexBox(
          0.44, 0.44, 0.42,
          [bodyTex, bodyTex, bodyTex, bodyTex, faceTex, bodyTex],
          0, 0, 0, fx,
        ));
        mhHead.add(this._entityBox(0.06, 0.16, 0.06, 0x9e9a92, -0.24, 0.22, 0, fx));
        mhHead.add(this._entityBox(0.06, 0.16, 0.06, 0x9e9a92, 0.24, 0.22, 0, fx));
        mhHead.add(this._entityTexBox(0.12, 0.07, 0.06, bodyTex, -0.27, 0.10, -0.02, fx));
        mhHead.add(this._entityTexBox(0.12, 0.07, 0.06, bodyTex, 0.27, 0.10, -0.02, fx));
        grp.add(this._entityBox(0.26, 0.10, 0.30, 0xf2b5c4, 0, 0.48, -0.18, fx));
        // 3 merged crossed red/brown mushroom cards on back & head (1 draw call!)
        const mushMat = this._makeStdMat(mushTex, 1.0, { cutout: true, side: THREE.DoubleSide, ...fx });
        const mushMesh = new THREE.Mesh(this._getMooshroomMushroomsGeo(), mushMat);
        grp.add(mushMesh);
      } else if (mob === 'cow' || mob === 'pig') {
        const isCow = mob === 'cow';
        const bodyTex = isCow ? 'mob_cow_hide' : 'mob_pig_skin';
        const faceTex = isCow ? 'mob_cow_face' : 'mob_pig_face';
        const legH = isCow ? 0.52 : 0.34;
        for (const lx of [-0.20, 0.20]) {
          for (const lz of [-0.30, 0.30]) {
            addLimb(this._entityTexBox(0.18, legH, 0.18, bodyTex, lx, legH / 2, lz, fx), legH, (lx * lz > 0) ? 1 : -1, 0.48);
          }
        }
        grp.add(this._entityTexBox(isCow ? 0.70 : 0.58, isCow ? 0.62 : 0.46, isCow ? 1.04 : 0.86, bodyTex, 0, isCow ? 0.82 : 0.56, 0, fx));
        const cpHead = makeHeadGroup(isCow ? 1.02 : 0.68, 0.56);
        cpHead.add(this._entityTexBox(
          0.44, 0.44, 0.42,
          [bodyTex, bodyTex, bodyTex, bodyTex, faceTex, bodyTex],
          0, 0, 0, fx,
        ));
        if (isCow) {
          cpHead.add(this._entityBox(0.06, 0.16, 0.06, 0x9e9a92, -0.24, 0.22, 0, fx));
          cpHead.add(this._entityBox(0.06, 0.16, 0.06, 0x9e9a92, 0.24, 0.22, 0, fx));
          // Cow side ears + pink udder underneath belly
          cpHead.add(this._entityTexBox(0.12, 0.07, 0.06, bodyTex, -0.27, 0.10, -0.02, fx));
          cpHead.add(this._entityTexBox(0.12, 0.07, 0.06, bodyTex, 0.27, 0.10, -0.02, fx));
          grp.add(this._entityBox(0.26, 0.10, 0.30, 0xf2b5c4, 0, 0.48, -0.18, fx));
        } else {
          cpHead.add(this._entityTexBox(
            0.22, 0.16, 0.08,
            ['mob_pig_skin', 'mob_pig_skin', 'mob_pig_skin', 'mob_pig_skin', 'mob_pig_snout', 'mob_pig_skin'],
            0, -0.06, 0.24, fx,
          ));
          // Pig side ears
          const earL = this._entityTexBox(0.12, 0.10, 0.05, bodyTex, -0.25, 0.12, 0, fx);
          earL.rotation.z = 0.25;
          const earR = this._entityTexBox(0.12, 0.10, 0.05, bodyTex, 0.25, 0.12, 0, fx);
          earR.rotation.z = -0.25;
          cpHead.add(earL, earR);
        }
      } else if (mob === 'copper_golem') {
        // 4-stage oxidation parity (`unaffected`, `exposed`, `weathered`, `oxidized`) uniformly across head/torso/legs/arms/rod cap!
        const oxStage = resolveCopperOxStage(ent);
        const cgBodyTex = oxStage === 'unaffected' ? 'mob_copper_golem_body' : `mob_copper_golem_${oxStage}_body`;
        const cgFaceTex = oxStage === 'unaffected' ? 'mob_copper_golem_face' : `mob_copper_golem_${oxStage}_face`;
        const cgCapTex = oxStage === 'unaffected' ? 'copper_block' : `${oxStage}_copper`;
        const cgRodHex = oxStage === 'oxidized' ? 0x3c7c68 : (oxStage === 'weathered' ? 0x527a66 : (oxStage === 'exposed' ? 0x845842 : 0x8f4928));
        addLimb(this._entityTexBox(0.14, 0.28, 0.14, cgBodyTex, -0.10, 0.14, 0, fx), 0.28, 1, 0.5);
        addLimb(this._entityTexBox(0.14, 0.28, 0.14, cgBodyTex, 0.10, 0.14, 0, fx), 0.28, -1, 0.5);
        grp.add(this._entityTexBox(0.36, 0.34, 0.24, cgBodyTex, 0, 0.44, 0, fx));
        addLimb(this._entityTexBox(0.12, 0.36, 0.12, cgBodyTex, -0.24, 0.44, 0.04, fx), 0.58, -1, 0.42);
        addLimb(this._entityTexBox(0.12, 0.36, 0.12, cgBodyTex, 0.24, 0.44, 0.04, fx), 0.58, 1, 0.42);
        grp.add(this._entityTexBox(
          0.38, 0.32, 0.34,
          [cgBodyTex, cgBodyTex, cgBodyTex, cgBodyTex, cgFaceTex, cgBodyTex],
          0, 0.76, 0, fx,
        ));
        grp.add(this._entityBox(0.08, 0.12, 0.10, cgRodHex, 0, 0.72, 0.20, fx));
        grp.add(this._entityBox(0.06, 0.16, 0.06, cgRodHex, 0, 0.98, 0, fx));
        grp.add(this._entityTexBox(0.14, 0.12, 0.14, cgCapTex, 0, 1.10, 0, fx));
      } else if (mob === 'allay') {
        const glow = { emissive: 0x22d3ee, emissiveIntensity: 0.35, ...fx };
        const heldRaw = ent.held_item || ent.allay_held_item || ent.item || ent.hand_item || ent.inventory?.slots?.[0]?.item || '';
        const held = String(heldRaw).toLowerCase().replace(/^minecraft:/, '');
        grp.add(this._entityTexBox(0.24, 0.30, 0.16, 'mob_allay_body', 0, 0.25, 0, glow));
        const armL = this._entityTexBox(0.08, 0.22, 0.08, 'mob_allay_body', -0.16, 0.27, held ? 0.08 : 0.02, glow);
        const armR = this._entityTexBox(0.08, 0.22, 0.08, 'mob_allay_body', 0.16, 0.27, held ? 0.08 : 0.02, glow);
        if (held) {
          armL.rotation.x = -0.78;
          armR.rotation.x = -0.78;
        }
        grp.add(armL, armR);
        grp.add(this._entityTexBox(
          0.28, 0.28, 0.28,
          ['mob_allay_head', 'mob_allay_head', 'mob_allay_head', 'mob_allay_head', 'mob_allay_face', 'mob_allay_head'],
          0, 0.52, 0, glow,
        ));
        if (held) {
          const catHeld = getCatalogEntry(held);
          const isHeldBlock =
            held.includes('shulker') || held.includes('cobble') || held.includes('stone') || held.includes('wool') ||
            held === 'iron_block' || held === 'gold_block' ||
            (!!catHeld && held !== 'bamboo' && held !== 'cake' && held !== 'hopper' && held !== 'cauldron' && held !== 'brewing_stand' && held !== 'bell' && held !== 'flower_pot' && held !== 'repeater' && held !== 'comparator' && !held.endsWith('_door'));
          if (isHeldBlock) {
            const heldFaces = held.includes('shulker')
              ? (() => {
                  const pfx = held === 'shulker_box' || !held.endsWith('_shulker_box') ? 'shulker' : `shulker_${held.slice(0, -'_shulker_box'.length)}`;
                  return [`${pfx}_side`, `${pfx}_side`, `${pfx}_top`, `${pfx}_bottom`, `${pfx}_side`, `${pfx}_side`];
                })()
              : (catHeld ? this._catalogSixFaces(held, held) : held);
            const hCube = this._entityTexBox(0.24, 0.24, 0.24, heldFaces, 0, 0.22, 0.22, catHeld?.tr ? { cutout: true } : {});
            hCube.rotation.set(0.22, Math.PI / 4, 0);
            grp.add(hCube);
          } else {
            const itemMat = this._makeStdMat(`item_${held}`, 1.0, { cutout: true, side: THREE.DoubleSide });
            const itemQuad = new THREE.Mesh(this.geoItemFramePlane, itemMat);
            itemQuad.scale.set(0.68, 0.68, 1);
            itemQuad.position.set(0, 0.22, 0.23);
            itemQuad.rotation.set(-0.28, 0.16, 0.12);
            grp.add(itemQuad);
          }
        }
        // Animated fluttering translucent Allay wings hinged at spine
        const wingMat = { ...glow, transparent: true, opacity: 0.74, depthWrite: false };
        const wLPiv = new THREE.Group();
        wLPiv.position.set(-0.08, 0.36, -0.08);
        wLPiv.add(this._entityBox(0.28, 0.18, 0.03, 0x99f6e4, -0.14, 0, -0.04, wingMat));
        const wRPiv = new THREE.Group();
        wRPiv.position.set(0.08, 0.36, -0.08);
        wRPiv.add(this._entityBox(0.28, 0.18, 0.03, 0x99f6e4, 0.14, 0, -0.04, wingMat));
        grp.add(wLPiv, wRPiv);
        grp.userData.allayWings = [wLPiv, wRPiv];
      } else if (mob === 'spider' || mob === 'cave_spider') {
        const isCave = mob === 'cave_spider';
        const sBody = isCave ? 'mob_cave_spider_body' : 'mob_spider_body';
        const sFace = isCave ? 'mob_cave_spider_face' : 'mob_spider_face';
        if (isCave) grp.scale.multiplyScalar(0.5);
        grp.add(this._entityTexBox(
          0.46, 0.42, 0.46,
          [sBody, sBody, sBody, sBody, sFace, sBody],
          0, 0.42, 0.34, fx,
        ));
        // Fullbright glowing crimson Spider / Cave Spider eyes -> merged into 1 BufferGeometry by _mergeEntityBoxesByMat!
        const redBright = this._makeFullbrightMat(0xff2222);
        const redDeep = this._makeFullbrightMat(0xc81010);
        const eyeCoords = [
          [-0.12, 0.45, 0.085, 0.065, redBright, 0xff2222],
          [0.12, 0.45, 0.085, 0.065, redBright, 0xff2222],
          [-0.045, 0.47, 0.055, 0.045, redDeep, 0xc81010],
          [0.045, 0.47, 0.055, 0.045, redDeep, 0xc81010],
          [-0.09, 0.37, 0.055, 0.045, redDeep, 0xc81010],
          [0.09, 0.37, 0.055, 0.045, redDeep, 0xc81010],
        ];
        for (const [exOff, eyOff, ew, eh, emat, eHex] of eyeCoords) {
          const em = new THREE.Mesh(this.geoCube, emat);
          em.scale.set(ew, eh, 0.014);
          em.position.set(exOff, eyOff, 0.575);
          em.userData._mergeSpec = { type: 'basic', colorHex: eHex, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(em);
        }
        grp.add(this._entityTexBox(0.36, 0.30, 0.34, sBody, 0, 0.40, -0.04, fx));
        grp.add(this._entityTexBox(0.62, 0.48, 0.68, sBody, 0, 0.44, -0.48, fx));
        // 8 articulated Spider legs attached to swingLimbs for authentic horizontal scuttling
        const legZs = [-0.26, -0.08, 0.10, 0.28];
        for (const side of [-1, 1]) {
          for (let li = 0; li < legZs.length; li++) {
            const baseYaw = side * (li - 1.5) * 0.20;
            const piv = new THREE.Group();
            piv.position.set(side * 0.16, 0.34, legZs[li]);
            piv.rotation.y = baseYaw;
            const leg = this._entityTexBox(0.64, 0.09, 0.09, sBody, side * 0.27, -0.14, 0, fx);
            leg.rotation.z = -side * 0.52;
            piv.add(leg);
            grp.add(piv);
            swingLimbs.push({ pivot: piv, sign: side * (li % 2 === 0 ? 1 : -1), amp: 0.34, axis: 'y', baseRot: baseYaw });
          }
        }
      } else if (mob === 'blaze') {
        const blazeCharging = Number(ent.blaze_charge_ticks || 0) > 0;
        const gold = blazeCharging
          ? { emissive: 0xff6a00, emissiveIntensity: 0.95, ...fx }
          : { emissive: 0xffb300, emissiveIntensity: 0.45, ...fx };
        grp.add(this._entityTexBox(
          0.46, 0.46, 0.46,
          ['mob_blaze_head', 'mob_blaze_head', 'mob_blaze_head', 'mob_blaze_head', 'mob_blaze_face', 'mob_blaze_head'],
          0, 1.50, 0, gold,
        ));
        grp.add(this._entityBox(0.14, 0.72, 0.14, 0x52525b, 0, 0.90, 0, fx));
        // W19-GL3 + W19-V7: 3 THREE.Group pivots holding 4 `_entityTexBox('gold_block')` rods -> coalesce into `_dynMobAtlasMesh` (-3 DC on #99)!
        const blazeTiers = [];
        const radMul = blazeCharging ? 0.72 : 1.0;
        const spdMul = blazeCharging ? 1.65 : 1.0;
        const tierSpecs = [
          { y: 1.18, r: 0.48 * radMul, phase: 0, speed: 1.45 * spdMul },
          { y: 0.84, r: 0.37 * radMul, phase: Math.PI / 4, speed: -1.9 * spdMul },
          { y: 0.48, r: 0.26 * radMul, phase: 0.2, speed: 2.4 * spdMul },
        ];
        for (const ts of tierSpecs) {
          const piv = new THREE.Group();
          piv.position.y = ts.y;
          piv.userData.baseY = ts.y;
          piv.userData.speed = ts.speed;
          for (let ri = 0; ri < 4; ri++) {
            const ang = ts.phase + (ri * Math.PI) / 2;
            piv.add(this._entityTexBox(0.09, 0.44, 0.09, 'gold_block', Math.cos(ang) * ts.r, 0, Math.sin(ang) * ts.r, gold));
          }
          grp.add(piv);
          blazeTiers.push(piv);
        }
        grp.userData.blazeTiers = blazeTiers;
      } else if (mob === 'ghast') {
        // Authentic 4x4x4 floating Minecraft Ghast + crying/firing face + 9 articulated hanging tentacles!
        const shooting = !!(ent.shooting || ent.angry || fire);
        const gFace = shooting ? 'mob_ghast_shooting_face' : 'mob_ghast_face';
        const gFx = shooting ? { emissive: 0x5a1810, emissiveIntensity: 0.18, ...fx } : fx;
        grp.add(this._entityTexBox(
          4.0, 4.0, 4.0,
          ['mob_ghast_side', 'mob_ghast_side', 'mob_ghast_top', 'mob_ghast_bottom', gFace, 'mob_ghast_side'],
          0, 3.0, 0, gFx,
        ));
        const tentacleLayout = [
          [-1.35, -1.15, 1.45, 0.0], [0.0, -1.25, 1.75, 0.9], [1.35, -1.15, 1.35, 1.7],
          [-1.05, 0.05, 1.85, 2.5],  [0.25, -0.05, 1.50, 3.3], [1.20, 0.15, 1.70, 4.1],
          [-1.30, 1.20, 1.30, 4.9],  [-0.05, 1.25, 1.65, 5.5], [1.30, 1.15, 1.40, 0.5],
        ];
        const ghastTentacles = [];
        for (const [tx, tz, tLen, phase] of tentacleLayout) {
          const piv = new THREE.Group();
          piv.position.set(tx, 1.04, tz);
          piv.userData.phase = phase;
          piv.add(this._entityTexBox(0.36, tLen, 0.36, 'mob_ghast_tentacle', 0, -tLen / 2, 0, fx));
          grp.add(piv);
          ghastTentacles.push(piv);
        }
        grp.userData.ghastTentacles = ghastTentacles;
      } else if (mob === 'wither_skeleton') {
        const wsArmor = this._resolveMobArmorSlots(ent);
        const wsLegL = addLimb(this._entityTexBox(0.16, 0.90, 0.16, 'mob_wither_skeleton_body', -0.15, 0.45, 0, fx), 0.90, 1, 0.48);
        const wsLegR = addLimb(this._entityTexBox(0.16, 0.90, 0.16, 'mob_wither_skeleton_body', 0.15, 0.45, 0, fx), 0.90, -1, 0.48);
        if (wsArmor.boots) {
          this._addMobBoot(wsLegL, wsArmor.boots, -0.78, 0.16, 0.16, fx, wsArmor.glintFx);
          this._addMobBoot(wsLegR, wsArmor.boots, -0.78, 0.16, 0.16, fx, wsArmor.glintFx);
        }
        if (wsArmor.leggings) {
          this._addMobLeggings(grp, wsLegL, wsLegR, wsArmor.leggings, 0.92, -0.24, 0.16, 0.16, fx, wsArmor.glintFx);
        }
        grp.add(this._entityTexBox(0.54, 0.86, 0.28, 'mob_wither_skeleton_body', 0, 1.33, 0, { ...fx, side: THREE.DoubleSide, cutout: true }));
        if (wsArmor.chestplate) {
          this._addMobChestplate(grp, wsArmor.chestplate, 1.33, 0.54, 0.86, 0.28, 0.35, 1.56, 0.16, fx, wsArmor.glintFx);
        }
        addLimb(this._entityTexBox(0.16, 0.86, 0.16, 'mob_wither_skeleton_body', -0.35, 1.32, 0, fx), 1.72, -1, 0.4);
        const rArm = this._entityTexBox(0.16, 0.86, 0.16, 'mob_wither_skeleton_body', 0.35, 1.32, 0.18, fx);
        rArm.rotation.x = -0.55;
        grp.add(rArm);
        // Authentic Wither Skeleton Stone Sword held forward in right hand!
        const sw = new THREE.Group();
        sw.position.set(0.35, 1.04, 0.46);
        sw.rotation.x = 0.65;
        sw.add(this._entityBox(0.06, 0.22, 0.06, 0x5c3c1e, 0, -0.06, 0, fx));
        sw.add(this._entityBox(0.24, 0.06, 0.07, 0x6e737b, 0, 0.06, 0, fx));
        sw.add(this._entityTexBox(0.11, 0.62, 0.045, 'stone', 0, 0.39, 0, fx));
        sw.add(this._entityTexBox(0.07, 0.12, 0.045, 'cobblestone', 0, 0.74, 0, fx));
        grp.add(sw);
        grp.add(this._entityTexBox(
          0.56, 0.56, 0.56,
          ['mob_wither_skeleton_head', 'mob_wither_skeleton_head', 'mob_wither_skeleton_head', 'mob_wither_skeleton_head', 'mob_wither_skeleton_face', 'mob_wither_skeleton_head'],
          0, 2.03, 0, fx,
        ));
      } else if (mob === 'slime') {
        // Track 2.3: Authentic Mojang 1.21.4 entity/slime/slime.png inner/outer crops + elastic jump stretch when vel[1] > 0.05!
        const explicitSz = ent.size !== undefined && ent.size !== null ? Number(ent.size) : NaN;
        const mh = ent.max_health !== undefined ? Number(ent.max_health) : 4;
        const slimeSize = Number.isFinite(explicitSz) && explicitSz > 0
          ? Math.max(1, Math.min(4, Math.round(explicitSz)))
          : (mh >= 16 ? 4 : (mh >= 4 ? 2 : 1));
        const sc = 0.5202 * slimeSize;
        const vySlime = Array.isArray(vel) ? (Number(vel[1]) || 0) : 0;
        const stretchY = vySlime > 0.05 ? (1.0 + Math.min(0.32, vySlime * 0.65)) : 1.0;
        const squashXZ = 1.0 / Math.sqrt(stretchY);
        const coreSc = sc * 0.72;
        const innerCore = this._entityTexBox(
          coreSc * squashXZ, coreSc * stretchY, coreSc * squashXZ,
          ['mob_slime_inner', 'mob_slime_inner', 'mob_slime_inner', 'mob_slime_inner', 'mob_slime_face', 'mob_slime_inner'],
          0, sc * 0.5 * stretchY, 0, { transparent: false, depthWrite: true, ...fx },
        );
        innerCore.renderOrder = 0;
        const outerGel = this._entityTexBox(
          sc * squashXZ, sc * stretchY, sc * squashXZ, 'mob_slime_outer',
          0, sc * 0.5 * stretchY, 0, { opacity: 0.62, transparent: true, depthWrite: false, ...fx },
        );
        outerGel.renderOrder = 2;
        grp.add(innerCore, outerGel);
      } else if (mob === 'magma_cube') {
        const explicitSz = ent.size !== undefined && ent.size !== null ? Number(ent.size) : NaN;
        const mh = ent.max_health !== undefined ? Number(ent.max_health) : 4;
        const mcSize = Number.isFinite(explicitSz) && explicitSz > 0
          ? Math.max(1, Math.min(4, Math.round(explicitSz)))
          : (mh >= 16 ? 4 : (mh >= 4 ? 2 : 1));
        const sc = 0.5202 * mcSize;
        const vyMc = Array.isArray(vel) ? (Number(vel[1]) || 0) : 0;
        const splitGap = vyMc > 0.05 ? Math.min(0.095, vyMc * 0.22) : 0;
        const coreH = sc * (0.78 + splitGap * 4.5);
        // Authentic 8-slice stacked dark obsidian Magma Cube showing fullbright glowing molten lava core + jump slice-split expansion!
        const mcCore = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xff6a10));
        mcCore.scale.set(sc * 0.58, coreH, sc * 0.58);
        mcCore.position.set(0, sc * (0.50 + splitGap * 2.6), 0);
        mcCore.userData._mergeSpec = { type: 'basic', colorHex: 0xff6a10, opacity: 1.0, transparent: false, depthWrite: true };
        grp.add(mcCore);
        const sliceH = sc * 0.105;
        for (let si = 0; si < 8; si++) {
          const sy = sc * (0.065 + si * (0.124 + splitGap));
          const isEyeSlice = si === 5 || si === 6;
          const faces = isEyeSlice
            ? ['mob_magma_cube_body', 'mob_magma_cube_body', 'mob_magma_cube_body', 'mob_magma_cube_body', 'mob_magma_cube_face', 'mob_magma_cube_body']
            : 'mob_magma_cube_body';
          grp.add(this._entityTexBox(sc, sliceH, sc, faces, 0, sy, 0, fx));
        }
        // Fullbright glowing orange-yellow Magma Cube eyes -> merged into 1 BufferGeometry!
        const eyeY = sc * (0.72 + splitGap * 5.5);
        const eyeOuter = this._makeFullbrightMat(0xff7b00);
        const eyePupil = this._makeFullbrightMat(0xfef08a);
        for (const exOff of [-sc * 0.24, sc * 0.24]) {
          const eo = new THREE.Mesh(this.geoCube, eyeOuter);
          eo.scale.set(sc * 0.22, sc * 0.11, 0.016);
          eo.position.set(exOff, eyeY, sc * 0.505);
          eo.userData._mergeSpec = { type: 'basic', colorHex: 0xff7b00, opacity: 1.0, transparent: false, depthWrite: true };
          const ep = new THREE.Mesh(this.geoCube, eyePupil);
          ep.scale.set(sc * 0.10, sc * 0.07, 0.02);
          ep.position.set(exOff, eyeY, sc * 0.51);
          ep.userData._mergeSpec = { type: 'basic', colorHex: 0xfef08a, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(eo, ep);
        }
      } else if (mob === 'shulker') {
        // W18-V3: 16 Dyed Shulker shell colors + exact `shulker_peek` (0 closed vs 30/100 open lid offset) coalesced in pivot!
        const rawShCol = String(ent.color || '').toLowerCase().replace(/^minecraft:/, '');
        const shPfx = OFFICIAL_SHULKER_COLORS.has(rawShCol) ? `shulker_${rawShCol}` : 'shulker';
        const shShell = [`${shPfx}_side`, `${shPfx}_side`, `${shPfx}_top`, `${shPfx}_bottom`, `${shPfx}_side`, `${shPfx}_side`];
        grp.add(this._entityTexBox(0.96, 0.38, 0.96, shShell, 0, 0.19, 0, fx));
        const rawPeek = ent.shulker_peek ?? ent.peek;
        const hasExplicitPeek = rawPeek !== undefined && rawPeek !== null && rawPeek !== '' && Number.isFinite(Number(rawPeek));
        const peekFrac = hasExplicitPeek ? Math.max(0, Math.min(1, Number(rawPeek) / 100)) : null;
        const lidPiv = new THREE.Group();
        const lidBaseY = 0.67;
        lidPiv.position.set(0, hasExplicitPeek ? (lidBaseY + peekFrac * 0.42) : 0.78, 0);
        lidPiv.rotation.y = hasExplicitPeek ? (peekFrac * 0.55) : 0.24;
        lidPiv.userData.baseY = lidBaseY;
        if (hasExplicitPeek) lidPiv.userData.explicitPeek = peekFrac;
        lidPiv.add(this._entityTexBox(0.96, 0.58, 0.96, shShell, 0, 0, 0, fx));
        grp.add(lidPiv);
        grp.userData.shulkerLid = lidPiv;
        grp.add(this._entityTexBox(
          0.42, 0.42, 0.42,
          ['mob_shulker_head_side', 'mob_shulker_head_side', 'mob_shulker_head_side', 'mob_shulker_head_side', 'mob_shulker_head', 'mob_shulker_head_side'],
          0, 0.49, 0, fx,
        ));
      } else if (mob === 'dolphin') {
        // Wave 18 Mob: Authentic Minecraft 1.21.4 Dolphin (entity/dolphin.png -> entityAtlas!)
        const dFaces = ['mob_dolphin_body', 'mob_dolphin_body', 'mob_dolphin_top', 'mob_dolphin_belly', 'mob_dolphin_body', 'mob_dolphin_body'];
        grp.add(this._entityTexBox(0.46, 0.40, 0.84, dFaces, 0, 0.34, 0, fx));
        // Rounded head + sleek dolphin snout/beak
        const dHead = makeHeadGroup(0.34, 0.58);
        dHead.add(this._entityTexBox(
          0.42, 0.38, 0.38,
          ['mob_dolphin_head', 'mob_dolphin_head', 'mob_dolphin_top', 'mob_dolphin_belly', 'mob_dolphin_face', 'mob_dolphin_head'],
          0, 0, 0, fx,
        ));
        dHead.add(this._entityTexBox(0.18, 0.14, 0.28, 'mob_dolphin_head', 0, -0.08, 0.28, fx));
        // Swept dorsal fin
        const dFin = this._entityTexBox(0.06, 0.28, 0.26, 'mob_dolphin_top', 0, 0.60, -0.06, fx);
        dFin.rotation.x = -0.52;
        grp.add(dFin);
        // Side pectoral flippers
        for (const side of [-1, 1]) {
          const pec = this._entityTexBox(0.32, 0.06, 0.22, 'mob_dolphin_body', side * 0.34, 0.22, 0.14, fx);
          pec.rotation.z = -side * 0.42;
          pec.rotation.y = -side * 0.22;
          grp.add(pec);
        }
        // Tapered tail + broad horizontal tail fluke
        grp.add(this._entityTexBox(0.26, 0.24, 0.56, dFaces, 0, 0.32, -0.66, fx));
        grp.add(this._entityTexBox(0.68, 0.06, 0.32, 'mob_dolphin_top', 0, 0.32, -1.06, fx));
      } else if (mob === 'sniffer') {
        // Wave 18 Mob + W19-V7: Authentic 6-legged Sniffer + digging torso drop & downward snout pitch!
        const isDigging = Number(ent.sniffer_dig_ticks || 0) > 0;
        const dropY = isDigging ? -0.18 : 0;
        for (const lx of [-0.52, 0.52]) {
          for (const lz of [-0.66, 0.0, 0.66]) {
            const sign = (lx * (lz >= 0 ? 1 : -1) > 0) ? 1 : -1;
            addLimb(this._entityTexBox(0.28, 0.48, 0.28, 'mob_sniffer_leg', lx, 0.24, lz, fx), 0.48, sign, 0.36);
          }
        }
        // Broad rust-red body + lush mossy green carapace saddle
        grp.add(this._entityTexBox(1.36, 0.72, 1.80, 'mob_sniffer_body', 0, 0.74 + dropY, 0, fx));
        grp.add(this._entityTexBox(
          1.42, 0.34, 1.86,
          ['mob_sniffer_moss_side', 'mob_sniffer_moss_side', 'mob_sniffer_moss', 'mob_sniffer_body', 'mob_sniffer_moss_side', 'mob_sniffer_moss_side'],
          0, 1.18 + dropY, 0, fx,
        ));
        // Wide Sniffer head + floppy rust ears + broad golden-ochre sniffing snout
        const snHead = makeHeadGroup(0.76 + dropY, 1.06);
        if (isDigging) snHead.rotation.x = 0.58;
        snHead.add(this._entityTexBox(
          0.76, 0.66, 0.62,
          ['mob_sniffer_head_eye', 'mob_sniffer_head_eye', 'mob_sniffer_head', 'mob_sniffer_head', 'mob_sniffer_head', 'mob_sniffer_head'],
          0, 0, 0, fx,
        ));
        snHead.add(this._entityTexBox(
          0.72, 0.34, 0.44,
          ['mob_sniffer_snout', 'mob_sniffer_snout', 'mob_sniffer_snout_top', 'mob_sniffer_snout', 'mob_sniffer_snout', 'mob_sniffer_snout'],
          0, -0.10, 0.48, fx,
        ));
        for (const side of [-1, 1]) {
          const ear = this._entityTexBox(0.08, 0.56, 0.40, 'mob_sniffer_body', side * 0.44, -0.06, -0.06, fx);
          ear.rotation.z = side * 0.16;
          snHead.add(ear);
        }
      } else if (mob === 'squid' || mob === 'glow_squid') {
        // Wave 18 Mob: Authentic Minecraft 1.21.4 Squid & Glow Squid (entity/squid/{squid,glow_squid}.png -> entityAtlas!)
        const isGlow = mob === 'glow_squid';
        const sqBody = isGlow ? 'mob_glow_squid_body' : 'mob_squid_body';
        const sqTop = isGlow ? 'mob_glow_squid_top' : 'mob_squid_top';
        const sqTent = isGlow ? 'mob_glow_squid_tentacle' : 'mob_squid_tentacle';
        grp.add(this._entityTexBox(
          0.58, 0.76, 0.58,
          [sqBody, sqBody, sqTop, sqTop, sqBody, sqBody],
          0, 0.94, 0, fx,
        ));
        for (let ti = 0; ti < 8; ti++) {
          const ang = (ti * Math.PI) / 4;
          const tx = Math.cos(ang) * 0.22;
          const tz = Math.sin(ang) * 0.22;
          const tent = this._entityTexBox(0.10, 0.68, 0.10, sqTent, tx, 0.28, tz, fx);
          tent.rotation.x = Math.sin(ang) * 0.18;
          tent.rotation.z = -Math.cos(ang) * 0.18;
          grp.add(tent);
        }
        if (isGlow) {
          // Bioluminescent turquoise accent specks (merges cleanly into _staticMobBasicMesh / _dynMobBasicMesh -> 0 extra DC!)
          const gMat = this._makeFullbrightMat(0x5eead4);
          const spots = [
            [-0.18, 1.06, 0.296], [0.16, 0.88, 0.296], [-0.14, 0.80, -0.296], [0.296, 0.98, 0.10], [-0.296, 0.92, -0.12],
          ];
          for (const [sx, sy, sz] of spots) {
            const sp = new THREE.Mesh(this.geoCube, gMat);
            sp.scale.set(0.08, 0.08, 0.08);
            sp.position.set(sx, sy, sz);
            sp.userData._mergeSpec = { type: 'basic', colorHex: 0x5eead4, opacity: 1.0, transparent: false, depthWrite: true };
            grp.add(sp);
          }
        }
      } else if (mob === 'cat') {
        // Track 2.10: Authentic 11 official Mojang 1.21.4 Cat variants + tamed dye collar (folds into _staticMobAtlasMesh!)
        const cVar = resolveCatVariant(ent);
        const cFur = `mob_cat_${cVar}_fur`;
        const cFace = `mob_cat_${cVar}_face`;
        for (const lx of [-0.11, 0.11]) {
          for (const lz of [-0.22, 0.20]) {
            addLimb(this._entityTexBox(0.09, 0.26, 0.09, cFur, lx, 0.13, lz, fx), 0.26, (lx * lz > 0) ? 1 : -1, 0.5);
          }
        }
        grp.add(this._entityTexBox(0.28, 0.26, 0.58, cFur, 0, 0.34, 0, fx));
        grp.add(this._entityTexBox(
          0.28, 0.24, 0.28,
          [cFur, cFur, cFur, cFur, cFace, cFur],
          0, 0.44, 0.36, fx,
        ));
        grp.add(this._entityTexBox(0.07, 0.08, 0.05, cFur, -0.10, 0.59, 0.34, fx));
        grp.add(this._entityTexBox(0.07, 0.08, 0.05, cFur, 0.10, 0.59, 0.34, fx));
        grp.add(this._entityTexBox(0.08, 0.08, 0.40, cFur, 0, 0.46, -0.44, fx));
        if (ent.tamed || ent.collar_color) {
          const cCol = SHEEP_WOOL_HEX[String(ent.collar_color || 'red').toLowerCase()] ?? 0xdc2626;
          grp.add(this._entityBox(0.30, 0.07, 0.08, cCol, 0, 0.40, 0.24, fx));
        }
      } else if (mob === 'armadillo') {
        // Wave 17 Entity: Armadillo (unrolled banded shell + head + legs + tail vs armadillo_rolled 9x9x9 armored ball!)
        const rolled = !!(ent.armadillo_rolled || ent.rolled || ent.state === 'scared' || ent.state === 'rolled');
        if (rolled) {
          grp.add(this._entityTexBox(
            0.5625, 0.5625, 0.5625,
            ['mob_armadillo_rolled_side', 'mob_armadillo_rolled_side', 'mob_armadillo_rolled_top', 'mob_armadillo_rolled_top', 'mob_armadillo_rolled_front', 'mob_armadillo_rolled_side'],
            0, 0.28125, 0, fx,
          ));
        } else {
          for (const lx of [-0.14, 0.14]) {
            for (const lz of [-0.22, 0.20]) {
              addLimb(this._entityTexBox(0.11, 0.19, 0.11, 'mob_armadillo_leg', lx, 0.095, lz, fx), 0.19, (lx * lz > 0) ? 1 : -1, 0.45);
            }
          }
          grp.add(this._entityTexBox(
            0.52, 0.42, 0.72,
            ['mob_armadillo_shell_side', 'mob_armadillo_shell_side', 'mob_armadillo_shell_top', 'mob_armadillo_leg', 'mob_armadillo_shell_side', 'mob_armadillo_shell_side'],
            0, 0.36, -0.02, fx,
          ));
          const armHead = makeHeadGroup(0.30, 0.42);
          armHead.add(this._entityTexBox(
            0.22, 0.26, 0.20,
            ['mob_armadillo_head_side', 'mob_armadillo_head_side', 'mob_armadillo_head_side', 'mob_armadillo_head_side', 'mob_armadillo_face', 'mob_armadillo_head_side'],
            0, 0, 0.02, fx,
          ));
          const earL = this._entityTexBox(0.05, 0.16, 0.08, 'mob_armadillo_head_side', -0.14, 0.14, -0.02, fx);
          const earR = this._entityTexBox(0.05, 0.16, 0.08, 'mob_armadillo_head_side', 0.14, 0.14, -0.02, fx);
          earL.rotation.z = 0.35;
          earR.rotation.z = -0.35;
          armHead.add(earL, earR);
          const tail = this._entityTexBox(0.10, 0.10, 0.34, 'mob_armadillo_shell_side', 0, 0.26, -0.50, fx);
          tail.rotation.x = -0.45;
          grp.add(tail);
        }
      } else if (mob === 'snow_golem') {
        grp.add(this._entityTexBox(0.68, 0.62, 0.68, 'mob_snow_golem_body', 0, 0.31, 0, fx));
        grp.add(this._entityTexBox(0.56, 0.56, 0.56, 'mob_snow_golem_body', 0, 0.88, 0, fx));
        const headFaces = ent.sheared === true
          ? ['snow_block', 'snow_block', 'snow_block', 'snow_block', 'mob_snow_golem_face', 'snow_block']
          : ['pumpkin_side', 'pumpkin_side', 'pumpkin_top', 'pumpkin_top', 'carved_pumpkin', 'pumpkin_side'];
        grp.add(this._entityTexBox(0.56, 0.56, 0.56, headFaces, 0, 1.43, 0, fx));
        const armL = this._entityTexBox(0.09, 0.58, 0.09, 'oak_log', -0.34, 0.90, 0, fx);
        const armR = this._entityTexBox(0.09, 0.58, 0.09, 'oak_log', 0.34, 0.90, 0, fx);
        armL.rotation.z = 0.38;
        armR.rotation.z = -0.38;
        grp.add(armL, armR);
      } else if (mob === 'wither') {
        // Wither Boss: 3 floating dark skeletal skulls, central spine + 3 rib bars + blue wither_armor aura at <= 50% HP!
        const wHeadFaces = ['mob_wither_head', 'mob_wither_head', 'mob_wither_head', 'mob_wither_head', 'mob_wither_face', 'mob_wither_head'];
        // Central spine & 3 horizontal ribs
        grp.add(this._entityTexBox(0.24, 1.45, 0.24, 'mob_wither_body', 0, 1.32, 0, fx));
        grp.add(this._entityTexBox(0.86, 0.16, 0.28, 'mob_wither_body', 0, 1.88, 0, fx));
        grp.add(this._entityTexBox(0.76, 0.14, 0.24, 'mob_wither_body', 0, 1.56, 0, fx));
        grp.add(this._entityTexBox(0.62, 0.14, 0.22, 'mob_wither_body', 0, 1.24, 0, fx));
        // Tail segment curving back
        const tail = this._entityTexBox(0.20, 0.55, 0.20, 'mob_wither_body', 0, 0.52, -0.14, fx);
        tail.rotation.x = 0.42;
        grp.add(tail);
        // 3 Skulls (large center skull + 2 slightly smaller side skulls)
        grp.add(this._entityTexBox(0.58, 0.58, 0.58, wHeadFaces, 0, 2.38, 0.04, fx));
        grp.add(this._entityTexBox(0.44, 0.44, 0.44, wHeadFaces, -0.68, 2.24, 0.06, fx));
        grp.add(this._entityTexBox(0.44, 0.44, 0.44, wHeadFaces, 0.68, 2.24, 0.06, fx));
        // Translucent glowing blue Wither Armor shield when HP <= 50% max_health OR during 220-GT spawn invulnerability!
        const hp = Number(ent.health ?? ent.max_health ?? 300);
        const mhp = Number(ent.max_health ?? 300);
        if (Number(ent.wither_invuln_ticks || 0) > 0 || (mhp > 0 && hp <= mhp * 0.5)) {
          const armorFx = { transparent: true, opacity: 0.46, depthWrite: false, emissive: 0x38bdf8, emissiveIntensity: 0.65 };
          const aSpine = this._entityTexBox(1.06, 1.58, 0.46, 'mob_wither_armor', 0, 1.52, 0, armorFx);
          const aHead = this._entityTexBox(1.88, 0.72, 0.72, 'mob_wither_armor', 0, 2.34, 0.04, armorFx);
          aSpine.renderOrder = 3;
          aHead.renderOrder = 3;
          grp.add(aSpine, aHead);
        }
      } else if (mob === 'ravager') {
        // Hulking dark-grey Illager Bull + W19-V7 stunned/roaring head drop & flare!
        const ravStun = Number(ent.ravager_stun_ticks || 0) > 0;
        const ravRoar = Number(ent.ravager_roar_ticks || 0) > 0;
        const ravFx = ravRoar ? { emissive: 0xdc2626, emissiveIntensity: 0.38, ...fx } : fx;
        for (const lx of [-0.52, 0.52]) {
          for (const lz of [-0.66, 0.58]) {
            addLimb(this._entityTexBox(0.42, 1.05, 0.42, 'mob_ravager_body', lx, 0.525, lz, ravFx), 1.05, (lx * lz > 0) ? 1 : -1, 0.36);
          }
        }
        // Massive torso + iron shoulder armor plates + leather saddle
        grp.add(this._entityTexBox(1.28, 1.02, 1.72, 'mob_ravager_body', 0, 1.44, -0.04, ravFx));
        grp.add(this._entityTexBox(1.40, 0.56, 0.86, 'mob_ravager_armor', 0, 1.62, 0.38, ravFx));
        grp.add(this._entityBox(1.16, 0.14, 0.74, 0x6b3e24, 0, 2.00, -0.10, ravFx));
        // Thick armored neck + massive Ravager bull head (articulated for stun drop / roar tilt!)
        grp.add(this._entityTexBox(0.68, 0.62, 0.52, 'mob_ravager_body', 0, ravStun ? 1.50 : 1.66, 0.92, ravFx));
        const ravHead = makeHeadGroup(ravStun ? 1.28 : (ravRoar ? 1.78 : 1.56), ravRoar ? 1.48 : 1.38);
        if (ravStun) ravHead.rotation.x = 0.48;
        else if (ravRoar) ravHead.rotation.x = -0.35;
        ravHead.add(this._entityTexBox(
          0.92, 0.96, 0.88,
          ['mob_ravager_armor', 'mob_ravager_armor', 'mob_ravager_armor', 'mob_ravager_body', 'mob_ravager_face', 'mob_ravager_body'],
          0, 0, 0, ravFx,
        ));
        if (ravStun) {
          for (const [sx, sz] of [[-0.36, 0.18], [0, -0.28], [0.36, 0.18]]) {
            const star = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xfacc15));
            star.scale.set(0.11, 0.11, 0.11);
            star.position.set(sx, 0.72, sz);
            star.userData._mergeSpec = { type: 'basic', colorHex: 0xfacc15, opacity: 1.0, transparent: false, depthWrite: true };
            ravHead.add(star);
          }
        }
        // 2 Curved forward bull horns (2 segments each)
        for (const sx of [-1, 1]) {
          const hBase = this._entityTexBox(0.16, 0.16, 0.42, 'bone_block_side', sx * 0.52, 0.32, 0.08, ravFx);
          hBase.rotation.y = sx * 0.25;
          hBase.rotation.x = -0.35;
          const hTip = this._entityTexBox(0.12, 0.40, 0.12, 'bone_block_side', sx * 0.56, 0.52, 0.30, ravFx);
          hTip.rotation.x = 0.55;
          ravHead.add(hBase, hTip);
        }
      } else if (mob === 'vex') {
        // Hovering translucent winged spirit (pale-blue normal, glowing crimson when charging=true) + mini iron sword!
        const chg = !!ent.charging;
        const vexGlow = chg
          ? { emissive: 0xef4444, emissiveIntensity: 0.62, transparent: true, opacity: 0.88, ...fx }
          : { emissive: 0x93c5fd, emissiveIntensity: 0.30, transparent: true, opacity: 0.84, ...fx };
        const vBody = chg ? 'mob_vex_charging_body' : 'mob_vex_body';
        const vFace = chg ? 'mob_vex_charging_face' : 'mob_vex_face';
        const vHead = chg ? 'mob_vex_charging_body' : 'mob_vex_head';
        grp.add(this._entityTexBox(0.24, 0.32, 0.16, vBody, 0, 0.38, 0, vexGlow));
        grp.add(this._entityTexBox(0.08, 0.22, 0.08, vBody, -0.16, 0.40, chg ? 0.08 : 0, vexGlow));
        const rArm = this._entityTexBox(0.08, 0.22, 0.08, vBody, 0.16, 0.42, 0.10, vexGlow);
        rArm.rotation.x = chg ? -1.2 : -0.65;
        grp.add(rArm);
        grp.add(this._entityTexBox(0.28, 0.28, 0.28, [vHead, vHead, vHead, vHead, vFace, vHead], 0, 0.68, 0, vexGlow));
        // Mini Iron Sword in right hand
        grp.add(this._entityBox(0.035, 0.035, 0.36, 0xd4dae3, 0.17, 0.40, 0.30, { roughness: 0.35, metalness: 0.45, ...fx }));
        grp.add(this._entityBox(0.11, 0.035, 0.035, 0x7c5329, 0.17, 0.40, 0.14, fx));
        // Animated fluttering translucent Vex wings
        const wMat = { transparent: true, opacity: 0.62, depthWrite: false, emissive: chg ? 0xf87171 : 0xbae6fd, emissiveIntensity: 0.42 };
        const vwL = new THREE.Group();
        vwL.position.set(-0.08, 0.46, -0.08);
        vwL.add(this._entityBox(0.32, 0.22, 0.025, chg ? 0xfca5a5 : 0xdbeafe, -0.16, 0, -0.04, wMat));
        const vwR = new THREE.Group();
        vwR.position.set(0.08, 0.46, -0.08);
        vwR.add(this._entityBox(0.32, 0.22, 0.025, chg ? 0xfca5a5 : 0xdbeafe, 0.16, 0, -0.04, wMat));
        grp.add(vwL, vwR);
        grp.userData.vexWings = [vwL, vwR];
      } else if (mob === 'zombie_villager') {
        // Track 2.9: Authentic entity/zombie_villager/ profession, biome type, & level-badge overlays + hats + boots!
        const zvMeta = resolveVillagerMeta(ent);
        const zvLegs = zvMeta.biome !== 'plains' ? `mob_zombie_villager_legs_${zvMeta.biome}` : 'mob_zombie_villager_legs';
        const zvRobe = zvMeta.prof
          ? `mob_zombie_villager_prof_${zvMeta.prof}${zvMeta.levelName ? `_lvl_${zvMeta.levelName}` : ''}`
          : (zvMeta.biome !== 'plains' ? `mob_zombie_villager_biome_${zvMeta.biome}` : 'mob_zombie_villager_robe');
        const zvArmor = this._resolveMobArmorSlots(ent);
        const zvLegL = addLimb(this._entityTexBox(0.22, 0.72, 0.22, zvLegs, -0.13, 0.36, 0, fx), 0.72, 1, 0.52);
        const zvLegR = addLimb(this._entityTexBox(0.22, 0.72, 0.22, zvLegs, 0.13, 0.36, 0, fx), 0.72, -1, 0.52);
        if (zvArmor.boots) {
          this._addMobBoot(zvLegL, zvArmor.boots, -0.60, 0.22, 0.22, fx, zvArmor.glintFx);
          this._addMobBoot(zvLegR, zvArmor.boots, -0.60, 0.22, 0.22, fx, zvArmor.glintFx);
        }
        if (zvArmor.leggings) {
          this._addMobLeggings(grp, zvLegL, zvLegR, zvArmor.leggings, 0.74, -0.22, 0.22, 0.22, fx, zvArmor.glintFx);
        }
        grp.add(this._entityTexBox(0.48, 0.72, 0.28, zvRobe, 0, 1.08, 0, fx));
        if (zvArmor.chestplate) {
          this._addMobChestplate(grp, zvArmor.chestplate, 1.08, 0.48, 0.72, 0.28, 0.34, 1.30, 0.20, fx, zvArmor.glintFx);
        }
        grp.add(this._entityTexBox(0.20, 0.20, 0.68, zvRobe, -0.34, 1.32, 0.26, fx));
        grp.add(this._entityTexBox(0.20, 0.20, 0.68, zvRobe, 0.34, 1.32, 0.26, fx));
        const zvHead = makeHeadGroup(1.44, 0);
        zvHead.add(this._entityTexBox(
          0.48, 0.56, 0.48,
          ['mob_zombie_villager_head', 'mob_zombie_villager_head', 'mob_zombie_villager_head', 'mob_zombie_villager_head', 'mob_zombie_villager_face', 'mob_zombie_villager_head'],
          0, 0.28, 0, fx,
        ));
        zvHead.add(this._entityTexBox(0.11, 0.20, 0.11, 'mob_zombie_villager_head', 0, 0.10, 0.28, fx));
        if (zvArmor.helmet) this._addMobHelmet(zvHead, zvArmor.helmet, 0.28, 0.48, 0.56, 0.48, fx, zvArmor.glintFx);
        this._addVillagerHeadwearAndBadge(zvHead, grp, zvMeta, fx, !!zvArmor.helmet);
        if (Number(ent.cure_ticks || 0) > 0) {
          grp.userData.curingShake = true;
        }
      } else if (mob === 'bee') {
        // W18-V5: Bee nectar/angry/angry_nectar 1.21.4 variants + hide stinger when has_stung!
        const isAngry = !!(ent.angry || Number(ent.anger_time || 0) > 0);
        const hasNectar = !!(ent.has_nectar || ent.nectar);
        const hasStung = !!(ent.has_stung || ent.stung);
        const bPfx = isAngry && hasNectar ? 'mob_bee_angry_nectar' : (isAngry ? 'mob_bee_angry' : (hasNectar ? 'mob_bee_nectar' : 'mob_bee'));
        grp.add(this._entityTexBox(
          0.44, 0.44, 0.62,
          [`${bPfx}_side`, `${bPfx}_side`, `${bPfx}_body`, `${bPfx}_body`, `${bPfx}_face`, `${bPfx}_body`],
          0, 0.45, 0, fx,
        ));
        if (isAngry) {
          const bEyeMat = this._makeFullbrightMat(0xef4444);
          for (const bxOff of [-0.14, 0.14]) {
            const be = new THREE.Mesh(this.geoCube, bEyeMat);
            be.scale.set(0.08, 0.10, 0.014);
            be.position.set(bxOff, 0.46, 0.314);
            be.userData._mergeSpec = { type: 'basic', colorHex: 0xef4444, opacity: 1.0, transparent: false, depthWrite: true };
            grp.add(be);
          }
        }
        // 2 dark antennae + 6 tiny legs + optional rear stinger (hidden when has_stung=true!)
        grp.add(this._entityBox(0.035, 0.10, 0.14, 0x221d18, -0.10, 0.58, 0.36, fx));
        grp.add(this._entityBox(0.035, 0.10, 0.14, 0x221d18, 0.10, 0.58, 0.36, fx));
        for (const lz of [-0.16, 0.0, 0.16]) {
          grp.add(this._entityBox(0.04, 0.11, 0.04, 0x221d18, -0.14, 0.18, lz, fx));
          grp.add(this._entityBox(0.04, 0.11, 0.04, 0x221d18, 0.14, 0.18, lz, fx));
        }
        if (!hasStung) {
          grp.add(this._entityBox(0.035, 0.035, 0.12, 0x18181b, 0, 0.42, -0.35, fx));
        }
        // 2 hinged animated flapping translucent Bee wings
        const bWingMat = { transparent: true, opacity: 0.72, depthWrite: false };
        const bwL = new THREE.Group();
        bwL.position.set(-0.14, 0.67, 0.02);
        bwL.add(this._entityBox(0.32, 0.03, 0.24, 0xe0f2fe, -0.16, 0, 0, bWingMat));
        const bwR = new THREE.Group();
        bwR.position.set(0.14, 0.67, 0.02);
        bwR.add(this._entityBox(0.32, 0.03, 0.24, 0xe0f2fe, 0.16, 0, 0, bWingMat));
        grp.add(bwL, bwR);
        grp.userData.beeWings = [bwL, bwR];
      } else if (mob === 'frog') {
        // Real Minecraft Frog with 3 biome variants (temperate/cold/warm), 4 folded legs + webbed feet!
        const fv = String(ent.variant || ent.color || 'temperate').toLowerCase();
        const fBody = fv === 'cold' ? 'mob_frog_cold_body' : (fv === 'warm' ? 'mob_frog_warm_body' : 'mob_frog_body');
        const fFace = fv === 'cold' ? 'mob_frog_cold_face' : (fv === 'warm' ? 'mob_frog_warm_face' : 'mob_frog_face');
        const footHex = fv === 'cold' ? 0x3b6e32 : (fv === 'warm' ? 0xd8d2c6 : 0xb86d28);
        grp.add(this._entityTexBox(
          0.46, 0.24, 0.48,
          [fBody, fBody, fBody, fBody, fFace, fBody],
          0, 0.18, 0, fx,
        ));
        // Protruding top eyes
        grp.add(this._entityTexBox(0.12, 0.12, 0.12, fBody, -0.14, 0.34, 0.14, fx));
        grp.add(this._entityTexBox(0.12, 0.12, 0.12, fBody, 0.14, 0.34, 0.14, fx));
        grp.add(this._entityBox(0.05, 0.05, 0.04, 0x1a120b, -0.14, 0.35, 0.20, fx));
        grp.add(this._entityBox(0.05, 0.05, 0.04, 0x1a120b, 0.14, 0.35, 0.20, fx));
        // 4 folded frog legs + flat webbed feet
        for (const side of [-1, 1]) {
          addLimb(this._entityTexBox(0.12, 0.16, 0.12, fBody, side * 0.24, 0.10, 0.16, fx), 0.16, side, 0.35);
          addLimb(this._entityTexBox(0.14, 0.16, 0.20, fBody, side * 0.25, 0.10, -0.16, fx), 0.16, -side, 0.38);
          grp.add(this._entityBox(0.16, 0.025, 0.18, footHex, side * 0.27, 0.014, 0.20, fx));
          grp.add(this._entityBox(0.18, 0.025, 0.22, footHex, side * 0.29, 0.014, -0.14, fx));
        }
      } else if (mob === 'breeze') {
        // Breeze head + overhanging swirling wind-brow hood + fullbright yellow eyes + W19-GL3 pooled wind rings!
        grp.add(this._entityTexBox(
          0.48, 0.48, 0.48,
          ['mob_breeze_head', 'mob_breeze_head', 'mob_breeze_head', 'mob_breeze_head', 'mob_breeze_face', 'mob_breeze_head'],
          0, 1.38, 0, { emissive: 0xa5b4fc, emissiveIntensity: 0.18, ...fx },
        ));
        // Overhanging wind-brow hood cap
        grp.add(this._entityBox(0.54, 0.14, 0.54, 0x8177c4, 0, 1.56, 0.01, { emissive: 0x6366f1, emissiveIntensity: 0.18, ...fx }));
        grp.add(this._entityBox(0.52, 0.08, 0.10, 0x6d62a8, 0, 1.49, 0.26, { emissive: 0x818cf8, emissiveIntensity: 0.22, ...fx }));
        // Fullbright yellow Breeze eyes via _mergeSpec -> folds into entityAtlas via `aEmissive` (0 extra DC)!
        for (const bxOff of [-0.11, 0.11]) {
          const be = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xfde047));
          be.scale.set(0.11, 0.06, 0.014);
          be.position.set(bxOff, 1.38, 0.246);
          be.userData._mergeSpec = { type: 'basic', colorHex: 0xfde047, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(be);
        }
        // Central glowing breeze rod + 3 wind funnels driven by ONE global `_globalBreezeRingPool` InstancedMesh!
        grp.add(this._entityBox(0.16, 0.90, 0.16, 0x818cf8, 0, 0.72, 0, { emissive: 0x6366f1, emissiveIntensity: 0.42, ...fx }));
        grp.userData.breezePooled = true;
      } else if (mob === 'guardian' || mob === 'elder_guardian') {
        const isElder = mob === 'elder_guardian';
        const gScale = isElder ? 2.35 : 1.0;
        const gBody = isElder ? 'mob_elder_guardian_body' : 'mob_guardian_body';
        const gFace = isElder ? 'mob_elder_guardian_face' : 'mob_guardian_face';
        const spHex = isElder ? 0x7b8ea3 : 0xd97736;
        const finHex = isElder ? 0x9aaec2 : 0xdd7a32;
        if (isElder) grp.scale.multiplyScalar(gScale);
        grp.add(this._entityTexBox(
          0.78, 0.78, 0.78,
          [gBody, gBody, gBody, gBody, gFace, gBody],
          0, 0.45, 0, fx,
        ));
        // 12 authentic Guardian / Elder Guardian spikes
        const spikeDirs = [
          [1, 0, 1], [-1, 0, 1], [1, 0, -1], [-1, 0, -1],
          [1, 1, 0], [-1, 1, 0], [0, 1, 1], [0, 1, -1],
          [1, -1, 0], [-1, -1, 0], [0, -1, 1], [0, -1, -1],
        ];
        const upV = this._tmpVec3.set(0, 1, 0);
        const dir = this._tmpVec3b;
        for (const [sx, sy, sz] of spikeDirs) {
          dir.set(sx, sy, sz).normalize();
          const sp = this._entityBox(0.09, 0.34, 0.09, spHex, dir.x * 0.48, 0.45 + dir.y * 0.48, dir.z * 0.48, fx);
          sp.quaternion.setFromUnitVectors(upV, dir);
          grp.add(sp);
        }
        // 3-segment tapering tail extending toward -Z + broad vertical tail fin
        grp.add(this._entityTexBox(0.32, 0.32, 0.36, gBody, 0, 0.45, -0.56, fx));
        grp.add(this._entityTexBox(0.24, 0.24, 0.32, gBody, 0, 0.45, -0.88, fx));
        grp.add(this._entityTexBox(0.16, 0.16, 0.28, gBody, 0, 0.45, -1.16, fx));
        grp.add(this._entityBox(0.06, 0.56, 0.34, finHex, 0, 0.45, -1.44, fx));
        // Track 2.3: Live Guardian / Elder Guardian Laser Beam when guardian_beam_ticks > 0!
        if (Number(ent.guardian_beam_ticks || 0) > 0) {
          const originL = new THREE.Vector3(0, 0.45, 0.40);
          const bt = ent.beam_target || ent.guardian_beam_target;
          let targetL = new THREE.Vector3(0, 0.45, 4.5 / gScale);
          if (Array.isArray(bt) && bt.length >= 3) {
            const dx = (Number(bt[0]) - ex) / gScale;
            const dy = (Number(bt[1]) - ey) / gScale;
            const dz = (Number(bt[2]) - ez) / gScale;
            const invY = -grp.rotation.y;
            const c = Math.cos(invY), s = Math.sin(invY);
            targetL.set(dx * c + dz * s, dy, -dx * s + dz * c);
          }
          const beam = this._buildBeamMesh(originL, targetL, 0xf59e0b, 0.055 / gScale, 0.88, { mat: this._getGuardianBeamMat() });
          grp.add(beam);
          grp.userData.guardianBeam = beam;
        }
      } else if (mob === 'fox') {
        const isSnow = String(ent.variant || ent.color || '').toLowerCase() === 'snow';
        const fFur = isSnow ? 'mob_snow_fox_fur' : 'mob_fox_fur';
        const fFace = isSnow ? 'mob_snow_fox_face' : 'mob_fox_face';
        const fTail = isSnow ? 'mob_snow_fox_tail' : 'mob_fox_tail';
        const pawHex = isSnow ? 0x94a3b8 : 0x292524;
        for (const lx of [-0.14, 0.14]) {
          for (const lz of [-0.26, 0.24]) {
            addLimb(this._entityBox(0.10, 0.30, 0.10, pawHex, lx, 0.15, lz, fx), 0.30, (lx * lz > 0) ? 1 : -1, 0.50);
          }
        }
        grp.add(this._entityTexBox(0.36, 0.34, 0.68, fFur, 0, 0.42, 0, fx));
        // Fluffy white-tipped horizontal fox tail
        grp.add(this._entityTexBox(0.22, 0.24, 0.52, fTail, 0, 0.40, -0.58, fx));
        const fxHead = makeHeadGroup(0.46, 0.42);
        fxHead.add(this._entityTexBox(
          0.42, 0.32, 0.34,
          [fFur, fFur, fFur, fFur, fFace, fFur],
          0, 0, 0, fx,
        ));
        // Snout + dark nose + triangular dark-tipped ears
        fxHead.add(this._entityTexBox(0.22, 0.12, 0.18, fFur, 0, -0.09, 0.24, fx));
        fxHead.add(this._entityBox(0.08, 0.06, 0.05, 0x1c1917, 0, -0.07, 0.34, fx));
        fxHead.add(this._entityBox(0.10, 0.12, 0.06, pawHex, -0.14, 0.22, 0.02, fx));
        fxHead.add(this._entityBox(0.10, 0.12, 0.06, pawHex, 0.14, 0.22, 0.02, fx));
      } else if (mob === 'turtle') {
        // Wide domed patterned green sea turtle shell + cream belly + 4 broad flippers + green head!
        grp.add(this._entityTexBox(0.96, 0.24, 1.06, 'mob_turtle_shell', 0, 0.26, 0, fx));
        grp.add(this._entityTexBox(0.76, 0.14, 0.86, 'mob_turtle_shell', 0, 0.42, 0, fx));
        grp.add(this._entityBox(0.82, 0.08, 0.92, 0xe8d9a8, 0, 0.12, 0, fx));
        // 4 flat swimming flippers
        addLimb(this._entityTexBox(0.48, 0.07, 0.22, 'mob_turtle_skin', -0.64, 0.12, 0.34, fx), 0.16, 1, 0.35);
        addLimb(this._entityTexBox(0.48, 0.07, 0.22, 'mob_turtle_skin', 0.64, 0.12, 0.34, fx), 0.16, -1, 0.35);
        addLimb(this._entityTexBox(0.32, 0.07, 0.28, 'mob_turtle_skin', -0.36, 0.12, -0.58, fx), 0.16, -1, 0.30);
        addLimb(this._entityTexBox(0.32, 0.07, 0.28, 'mob_turtle_skin', 0.36, 0.12, -0.58, fx), 0.16, 1, 0.30);
        const ttHead = makeHeadGroup(0.24, 0.66);
        ttHead.add(this._entityTexBox(
          0.32, 0.26, 0.34,
          ['mob_turtle_skin', 'mob_turtle_skin', 'mob_turtle_skin', 'mob_turtle_skin', 'mob_turtle_face', 'mob_turtle_skin'],
          0, 0, 0, fx,
        ));
      } else if (mob === 'axolotl') {
        // Track 2.10: Authentic 5 Mojang 1.21.4 Axolotl color variants (lucy/wild/gold/cyan/blue)!
        const axoVar = resolveAxolotlVariant(ent);
        const axoBodyTex = `mob_axolotl_${axoVar}_body`;
        const axoFaceTex = `mob_axolotl_${axoVar}_face`;
        const axoPalette = {
          lucy: { fin: 0xf472b6, tail: 0xf9a8d4, gill: 0xec4899 },
          wild: { fin: 0x8b6239, tail: 0xa1764a, gill: 0x6b4523 },
          gold: { fin: 0xfacc15, tail: 0xfde047, gill: 0xeab308 },
          cyan: { fin: 0xe2f5fb, tail: 0xdbeafe, gill: 0xf472b6 },
          blue: { fin: 0x60a5fa, tail: 0x818cf8, gill: 0xf97316 },
        }[axoVar] || { fin: 0xf472b6, tail: 0xf9a8d4, gill: 0xec4899 };
        grp.add(this._entityTexBox(0.36, 0.20, 0.56, axoBodyTex, 0, 0.16, 0, fx));
        grp.add(this._entityBox(0.05, 0.14, 0.54, axoPalette.fin, 0, 0.30, -0.06, fx)); // dorsal crest
        grp.add(this._entityBox(0.06, 0.22, 0.52, axoPalette.tail, 0, 0.18, -0.52, fx)); // flattened tail
        for (const lx of [-0.22, 0.22]) {
          for (const lz of [-0.18, 0.18]) {
            addLimb(this._entityTexBox(0.08, 0.14, 0.08, axoBodyTex, lx, 0.07, lz, fx), 0.14, (lx * lz > 0) ? 1 : -1, 0.40);
          }
        }
        const axHead = makeHeadGroup(0.20, 0.40);
        axHead.add(this._entityTexBox(
          0.42, 0.24, 0.28,
          [axoBodyTex, axoBodyTex, axoBodyTex, axoBodyTex, axoFaceTex, axoBodyTex],
          0, 0, 0, fx,
        ));
        // Feathery external gill tufts (left, right, top)
        axHead.add(this._entityBox(0.16, 0.22, 0.04, axoPalette.gill, -0.28, 0.02, -0.02, fx));
        axHead.add(this._entityBox(0.16, 0.22, 0.04, axoPalette.gill, 0.28, 0.02, -0.02, fx));
        axHead.add(this._entityBox(0.32, 0.12, 0.04, axoPalette.gill, 0, 0.18, -0.02, fx));
      } else if (mob === 'strider') {
        // W18-V4: Nether Strider — cold/shivering (`strider_cold.png` + shiver anim) & saddled (`strider_saddle.png`)!
        const isCold = !!(ent.strider_shivering || ent.cold || ent.shivering);
        const isSaddled = !!(ent.saddled || ent.saddle);
        const stPfx = `mob_strider${isCold ? '_cold' : ''}${isSaddled ? '_saddled' : ''}`;
        const stLegTex = isCold ? 'mob_strider_cold_leg' : 'mob_strider_leg';
        const bristleHex = isCold ? 0xb4b8d0 : 0xd6d3d1;
        addLimb(this._entityTexBox(0.22, 0.96, 0.22, stLegTex, -0.22, 0.48, 0, fx), 0.96, 1, 0.48);
        addLimb(this._entityTexBox(0.22, 0.96, 0.22, stLegTex, 0.22, 0.48, 0, fx), 0.96, -1, 0.48);
        grp.add(this._entityTexBox(
          0.92, 0.80, 0.92,
          [`${stPfx}_body`, `${stPfx}_body`, `${stPfx}_top`, `${stPfx}_body`, `${stPfx}_face`, `${stPfx}_body`],
          0, 1.32, 0, fx,
        ));
        if (isSaddled) {
          // Subtle raised leather saddle seat & stirrup rims on top of Strider
          grp.add(this._entityBox(0.62, 0.06, 0.56, 0x6b3a1e, 0, 1.74, -0.02, fx));
          grp.add(this._entityBox(0.64, 0.07, 0.12, 0x4a2612, 0, 1.77, -0.24, fx));
          grp.add(this._entityBox(0.64, 0.06, 0.10, 0x4a2612, 0, 1.76, 0.22, fx));
        }
        // 3 tiers of drooping shaggy bristles on both sides
        for (const side of [-1, 1]) {
          for (const [by, bz, ang] of [[1.62, 0.10, 0.55], [1.44, -0.05, 0.62], [1.24, -0.12, 0.68]]) {
            const br = this._entityBox(0.46, 0.05, 0.66, bristleHex, side * 0.58, by, bz, fx);
            br.rotation.z = -side * ang;
            grp.add(br);
          }
        }
        if (isCold) grp.userData.striderShiver = true;
      } else if (mob === 'wolf') {
        // Track 2.10: Authentic 9 Mojang 1.21.4 Wolf biome coats (pale/woods/ashen/black/chestnut/rusty/snowy/spotted/striped) + tame/angry states!
        const wVar = resolveWolfVariant(ent);
        const wAngry = !!(ent.angry || Number(ent.anger_time || 0) > 0);
        const wTame = !wAngry && !!(ent.tamed || ent.collar_color);
        const wPrefix = `mob_wolf${wVar !== 'pale' ? `_${wVar}` : ''}${wAngry ? '_angry' : (wTame ? '_tame' : '')}`;
        const wFurTex = `${wPrefix}_fur`;
        const wManeTex = `${wPrefix}_mane`;
        const wFaceTex = `${wPrefix}_face`;
        for (const lx of [-0.14, 0.14]) {
          for (const lz of [-0.28, 0.22]) {
            addLimb(this._entityTexBox(0.11, 0.42, 0.11, wFurTex, lx, 0.21, lz, fx), 0.42, (lx * lz > 0) ? 1 : -1, 0.52);
          }
        }
        grp.add(this._entityTexBox(0.36, 0.34, 0.52, wFurTex, 0, 0.52, -0.10, fx));
        grp.add(this._entityTexBox(0.46, 0.42, 0.36, wManeTex, 0, 0.54, 0.22, fx));
        if (ent.tamed || ent.collar_color) {
          const cCol = SHEEP_WOOL_HEX[String(ent.collar_color || 'red').toLowerCase()] ?? 0xdc2626;
          grp.add(this._entityBox(0.48, 0.08, 0.08, cCol, 0, 0.56, 0.41, fx));
        }
        const tail = this._entityTexBox(0.11, 0.11, 0.44, wFurTex, 0, 0.56, -0.54, fx);
        tail.rotation.x = wAngry ? -0.18 : -0.45;
        grp.add(tail);
        const wfHead = makeHeadGroup(0.58, 0.52);
        wfHead.add(this._entityTexBox(
          0.34, 0.34, 0.28,
          [wFurTex, wFurTex, wFurTex, wFurTex, wFaceTex, wFurTex],
          0, 0, 0, fx,
        ));
        wfHead.add(this._entityTexBox(0.18, 0.16, 0.20, wManeTex, 0, -0.07, 0.22, fx));
        wfHead.add(this._entityBox(0.08, 0.06, 0.05, 0x18181b, 0, -0.02, 0.32, fx));
        wfHead.add(this._entityTexBox(0.10, 0.12, 0.06, wFurTex, -0.12, 0.22, -0.02, fx));
        wfHead.add(this._entityTexBox(0.10, 0.12, 0.06, wFurTex, 0.12, 0.22, -0.02, fx));
      } else if (mob === 'endermite') {
        // 4 authentic tapering purple Endermite segments (atlas-merged into StaticMobSuper!) + glowing crimson eye!
        grp.add(this._entityTexBox(0.26, 0.19, 0.13, 'mob_endermite_body', 0, 0.095, 0.24, fx));
        grp.add(this._entityTexBox(0.38, 0.26, 0.30, 'mob_endermite_body', 0, 0.13, 0.02, fx));
        grp.add(this._entityTexBox(0.22, 0.16, 0.14, 'mob_endermite_body', 0, 0.08, -0.20, fx));
        grp.add(this._entityTexBox(0.11, 0.10, 0.14, 'mob_endermite_body', 0, 0.05, -0.34, fx));
        const miteEye = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xff2244));
        miteEye.scale.set(0.08, 0.055, 0.016);
        miteEye.position.set(0, 0.11, 0.315);
        miteEye.userData._mergeSpec = { type: 'basic', colorHex: 0xff2244, opacity: 1.0, transparent: false, depthWrite: true };
        grp.add(miteEye);
      } else if (mob === 'silverfish') {
        // W17-GL4: 7-segment graduated Silverfish + 3 dorsal crests via _entityTexBox -> folds into _staticMobAtlasMesh (0 extra DC)!
        const segs = [
          [3 / 16, 2 / 16, 2 / 16, 0, 1.0 / 16,  0.34],
          [4 / 16, 3 / 16, 2 / 16, 0, 1.5 / 16,  0.215],
          [6 / 16, 4 / 16, 3 / 16, 0, 2.0 / 16,  0.06],
          [3 / 16, 3 / 16, 3 / 16, 0, 1.5 / 16, -0.125],
          [2 / 16, 2 / 16, 3 / 16, 0, 1.0 / 16, -0.31],
          [2 / 16, 1.2 / 16, 2 / 16, 0, 0.6 / 16, -0.465],
          [1 / 16, 1 / 16, 2 / 16, 0, 0.5 / 16, -0.59],
          [9 / 16, 5.5 / 16, 2.2 / 16, 0, 3.1 / 16,  0.06],
          [6 / 16, 4.0 / 16, 2.2 / 16, 0, 2.5 / 16,  0.215],
          [4.2 / 16, 3.0 / 16, 2.2 / 16, 0, 1.8 / 16, -0.31],
        ];
        for (const [w, h, d, sx, sy, sz] of segs) {
          grp.add(this._entityTexBox(w, h, d, 'mob_silverfish_body', sx, sy, sz, fx));
        }
      } else if (mob === 'hoglin' || mob === 'zoglin') {
        const isZog = mob === 'zoglin';
        const hBody = isZog ? 'mob_zoglin_body' : 'mob_hoglin_body';
        const hFace = isZog ? 'mob_zoglin_face' : 'mob_hoglin_face';
        for (const lx of [-0.28, 0.28]) {
          for (const lz of [-0.42, 0.42]) {
            addLimb(this._entityTexBox(0.22, 0.46, 0.22, hBody, lx, 0.23, lz, fx), 0.46, (lx * lz > 0) ? 1 : -1, 0.45);
          }
        }
        grp.add(this._entityTexBox(0.86, 0.72, 1.24, hBody, 0, 0.80, 0, fx));
        grp.add(this._entityTexBox(
          0.76, 0.52, 0.62,
          [hBody, hBody, hBody, hBody, hFace, hBody],
          0, 0.92, 0.78, fx,
        ));
        grp.add(this._entityTexBox(0.12, 0.30, 0.12, 'bone_block_side', -0.36, 0.96, 1.06, fx));
        grp.add(this._entityTexBox(0.12, 0.30, 0.12, 'bone_block_side', 0.36, 0.96, 1.06, fx));
      } else if (mob === 'creaking') {
        // Tall asymmetric 2.7-block Pale Garden Creaking bark silhouette + 3 glowing orange eyes + chest heart slit!
        addLimb(this._entityTexBox(0.18, 1.28, 0.18, 'mob_creaking_bark', -0.20, 0.64, 0, fx), 1.26, 1, 0.34);
        addLimb(this._entityTexBox(0.16, 1.14, 0.16, 'mob_creaking_bark', 0.20, 0.57, 0.04, fx), 1.12, -1, 0.34);
        // Asymmetric gnarled pale-oak torso
        const trunk = this._entityTexBox(
          0.56, 0.88, 0.34,
          ['mob_creaking_bark', 'mob_creaking_bark', 'mob_creaking_bark', 'mob_creaking_bark', 'mob_creaking_body', 'mob_creaking_bark'],
          -0.02, 1.62, 0, fx,
        );
        trunk.rotation.z = 0.06;
        grp.add(trunk);
        // W15-GL1: Glowing orange chest heart slit + 6 eye quads tagged with _mergeSpec -> 1 single emissive mesh!
        const crOrange = this._makeFullbrightMat(0xff7b1c);
        const crHot = this._makeFullbrightMat(0xfde047);
        const chestSlit = new THREE.Mesh(this.geoCube, crOrange);
        chestSlit.scale.set(0.09, 0.30, 0.018);
        chestSlit.position.set(-0.02, 1.60, 0.178);
        chestSlit.userData._mergeSpec = { type: 'basic', colorHex: 0xff7b1c, opacity: 1.0, transparent: false, depthWrite: true };
        const chestCore = new THREE.Mesh(this.geoCube, crHot);
        chestCore.scale.set(0.045, 0.14, 0.022);
        chestCore.position.set(-0.02, 1.60, 0.182);
        chestCore.userData._mergeSpec = { type: 'basic', colorHex: 0xfde047, opacity: 1.0, transparent: false, depthWrite: true };
        grp.add(chestSlit, chestCore);
        // Uneven long gnarled hanging bark arms
        addLimb(this._entityTexBox(0.16, 1.38, 0.16, 'mob_creaking_bark', -0.40, 1.38, 0.02, fx), 2.04, -1, 0.32);
        addLimb(this._entityTexBox(0.15, 1.16, 0.15, 'mob_creaking_bark', 0.36, 1.32, -0.02, fx), 1.88, 1, 0.32);
        // Branch-crest head with asymmetric bark horns + 3 fullbright glowing orange eyes!
        grp.add(this._entityTexBox(
          0.38, 0.56, 0.36,
          ['mob_creaking_bark', 'mob_creaking_bark', 'mob_creaking_bark', 'mob_creaking_bark', 'mob_creaking_face', 'mob_creaking_bark'],
          0.02, 2.30, 0.02, fx,
        ));
        grp.add(this._entityTexBox(0.12, 0.30, 0.12, 'mob_creaking_bark', -0.14, 2.66, 0, fx));
        grp.add(this._entityTexBox(0.10, 0.22, 0.10, 'mob_creaking_bark', 0.16, 2.62, 0.02, fx));
        grp.add(this._entityTexBox(0.08, 0.18, 0.08, 'mob_creaking_bark', -0.24, 2.54, 0, fx));
        const eyeCoords = [
          [-0.08, 2.36],
          [0.10, 2.40],
          [0.02, 2.22],
        ];
        for (const [exOff, eyOff] of eyeCoords) {
          const eo = new THREE.Mesh(this.geoCube, crOrange);
          eo.scale.set(0.08, 0.048, 0.016);
          eo.position.set(exOff, eyOff, 0.205);
          eo.userData._mergeSpec = { type: 'basic', colorHex: 0xff7b1c, opacity: 1.0, transparent: false, depthWrite: true };
          const ep = new THREE.Mesh(this.geoCube, crHot);
          ep.scale.set(0.036, 0.032, 0.02);
          ep.position.set(exOff, eyOff, 0.208);
          ep.userData._mergeSpec = { type: 'basic', colorHex: 0xfde047, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(eo, ep);
        }
      } else if (mob === 'phantom') {
        // Midnight-indigo gliding Phantom with articulated flapping wings + glowing emerald eyes!
        grp.add(this._entityTexBox(0.38, 0.20, 0.60, 'mob_phantom_body', 0, 0.48, 0, fx));
        grp.add(this._entityTexBox(
          0.42, 0.20, 0.34,
          ['mob_phantom_body', 'mob_phantom_body', 'mob_phantom_body', 'mob_phantom_body', 'mob_phantom_face', 'mob_phantom_body'],
          0, 0.46, 0.44, fx,
        ));
        // Fullbright emerald-green Phantom eyes -> merged into 1 mesh!
        const pEyeMat = this._makeFullbrightMat(0x22ff66);
        for (const pxOff of [-0.11, 0.11]) {
          const pe = new THREE.Mesh(this.geoCube, pEyeMat);
          pe.scale.set(0.09, 0.055, 0.016);
          pe.position.set(pxOff, 0.47, 0.616);
          pe.userData._mergeSpec = { type: 'basic', colorHex: 0x22ff66, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(pe);
        }
        // Tapering segmented tail
        grp.add(this._entityTexBox(0.20, 0.14, 0.38, 'mob_phantom_body', 0, 0.47, -0.46, fx));
        grp.add(this._entityTexBox(0.10, 0.09, 0.34, 'mob_phantom_body', 0, 0.46, -0.80, fx));
        // 2 wide hinged flapping Phantom wings (animated in _initLoop!)
        const pwL = new THREE.Group();
        pwL.position.set(-0.18, 0.50, 0.02);
        pwL.add(this._entityTexBox(0.56, 0.06, 0.54, 'mob_phantom_wing', -0.28, 0, 0, fx));
        pwL.add(this._entityTexBox(0.46, 0.05, 0.40, 'mob_phantom_wing', -0.76, -0.02, -0.04, fx));
        const pwR = new THREE.Group();
        pwR.position.set(0.18, 0.50, 0.02);
        pwR.add(this._entityTexBox(0.56, 0.06, 0.54, 'mob_phantom_wing', 0.28, 0, 0, fx));
        pwR.add(this._entityTexBox(0.46, 0.05, 0.40, 'mob_phantom_wing', 0.76, -0.02, -0.04, fx));
        grp.add(pwL, pwR);
        grp.userData.phantomWings = [pwL, pwR];
      } else if (mob === 'warden') {
        addLimb(this._entityTexBox(0.38, 1.05, 0.38, 'sculk', -0.26, 0.525, 0, fx), 1.05, 1, 0.40);
        addLimb(this._entityTexBox(0.38, 1.05, 0.38, 'sculk', 0.26, 0.525, 0, fx), 1.05, -1, 0.40);
        grp.add(this._entityTexBox(
          0.96, 1.15, 0.58,
          ['sculk', 'sculk', 'sculk', 'sculk', 'mob_warden_body', 'sculk'],
          0, 1.62, 0, fx,
        ));
        // Heavy Warden arms hanging flush beside torso
        addLimb(this._entityTexBox(0.36, 1.38, 0.36, 'sculk', -0.66, 1.48, 0, fx), 2.12, -1, 0.34);
        addLimb(this._entityTexBox(0.36, 1.38, 0.36, 'sculk', 0.66, 1.48, 0, fx), 2.12, 1, 0.34);
        grp.add(this._entityTexBox(
          0.76, 0.72, 0.58,
          ['sculk', 'sculk', 'sculk', 'sculk', 'mob_warden_face', 'sculk'],
          0, 2.54, 0, fx,
        ));
        // Protruding Warden glowing sculk tendril ears + pulsing cyan fullbright heart & face bioluminescence!
        const earFx = { emissive: 0x22d3ee, emissiveIntensity: 0.45, ...fx };
        grp.add(this._entityBox(0.28, 0.36, 0.10, 0x16808a, -0.52, 2.74, 0, earFx));
        grp.add(this._entityBox(0.28, 0.36, 0.10, 0x16808a, 0.52, 2.74, 0, earFx));
        // W15-GL1: Merge Warden heartGlow + faceGlowL + earGlowL + earGlowR into ONE pulse-emissive mesh (4 -> 1 DC!)
        const pulseMat = new THREE.MeshBasicMaterial({ color: 0x22f3ff, transparent: true, opacity: 0.85, depthWrite: false });
        const wardenGlowGeo = this._mergeUnitBoxesGeo([
          { w: 0.32, h: 0.40, d: 0.018, x: 0, y: 1.62, z: 0.295 },
          { w: 0.46, h: 0.09, d: 0.016, x: 0, y: 2.45, z: 0.295 },
          { w: 0.16, h: 0.22, d: 0.016, x: -0.52, y: 2.76, z: 0.056 },
          { w: 0.16, h: 0.22, d: 0.016, x: 0.52, y: 2.76, z: 0.056 },
        ], { cacheKey: 'warden_glow_parts' });
        const wardenGlowMesh = new THREE.Mesh(wardenGlowGeo, pulseMat);
        grp.add(wardenGlowMesh);
        grp.userData.wardenGlow = pulseMat;
        grp.userData.wardenAnger = Number(ent.warden_anger || 0);
      } else if (mob === 'goat') {
        // Wave 19 Mob #59: Mountain Goat (entity/goat/goat.png -> entityAtlas!) + optional left/right horns + ram charge pose!
        const hasLeftHorn = ent.goat_left_horn !== false;
        const hasRightHorn = ent.goat_right_horn !== false;
        const isRamming = !!(ent.goat_ram_target || ent.ramming);
        for (const lx of [-0.18, 0.18]) {
          for (const lz of [-0.36, 0.34]) {
            addLimb(this._entityTexBox(0.16, 0.56, 0.16, 'mob_goat_leg', lx, 0.28, lz, fx), 0.56, (lx * lz > 0) ? 1 : -1, 0.48);
          }
        }
        grp.add(this._entityTexBox(
          0.56, 0.62, 1.02,
          ['mob_goat_body_side', 'mob_goat_body_side', 'mob_goat_body_top', 'mob_goat_body_top', 'mob_goat_body_side', 'mob_goat_body_side'],
          0, 0.80, 0, fx,
        ));
        // Short upturned tail
        const gTail = this._entityTexBox(0.10, 0.14, 0.12, 'mob_goat_body_top', 0, 0.96, -0.54, fx);
        gTail.rotation.x = 0.55;
        grp.add(gTail);
        // Rectangular goat head + goatee + side ears + left/right curved dark horns!
        const gHead = makeHeadGroup(isRamming ? 0.82 : 1.04, isRamming ? 0.62 : 0.56);
        gHead.rotation.x = isRamming ? 0.52 : -0.18;
        gHead.add(this._entityTexBox(
          0.34, 0.42, 0.54,
          ['mob_goat_head_side', 'mob_goat_head_side', 'mob_goat_head_top', 'mob_goat_head_top', 'mob_goat_face', 'mob_goat_head_side'],
          0, 0, 0.06, fx,
        ));
        // Goat chin beard + side ears
        gHead.add(this._entityTexBox(0.10, 0.20, 0.10, 'mob_goat_body_top', 0, -0.26, 0.14, fx));
        for (const side of [-1, 1]) {
          const ear = this._entityTexBox(0.16, 0.07, 0.08, 'mob_goat_head_side', side * 0.22, 0.12, -0.06, fx);
          ear.rotation.z = -side * 0.22;
          gHead.add(ear);
        }
        if (hasLeftHorn) {
          const hL = this._entityTexBox(0.085, 0.36, 0.085, 'mob_goat_horn', -0.10, 0.34, -0.06, fx);
          hL.rotation.x = -0.28;
          hL.rotation.z = 0.08;
          gHead.add(hL);
        }
        if (hasRightHorn) {
          const hR = this._entityTexBox(0.085, 0.36, 0.085, 'mob_goat_horn', 0.10, 0.34, -0.06, fx);
          hR.rotation.x = -0.28;
          hR.rotation.z = -0.08;
          gHead.add(hR);
        }
      } else if (mob === 'ocelot') {
        // Wave 19 Mob #60: Sleek Spotted Jungle Ocelot (entity/cat/ocelot.png -> entityAtlas!)
        for (const lx of [-0.11, 0.11]) {
          for (const lz of [-0.26, 0.24]) {
            addLimb(this._entityTexBox(0.10, 0.36, 0.10, 'mob_ocelot_fur', lx, 0.18, lz, fx), 0.36, (lx * lz > 0) ? 1 : -1, 0.56);
          }
        }
        grp.add(this._entityTexBox(0.28, 0.28, 0.80, 'mob_ocelot_fur', 0, 0.44, 0, fx));
        const ocHead = makeHeadGroup(0.50, 0.46);
        ocHead.add(this._entityTexBox(
          0.30, 0.24, 0.28,
          ['mob_ocelot_fur', 'mob_ocelot_fur', 'mob_ocelot_fur', 'mob_ocelot_fur', 'mob_ocelot_face', 'mob_ocelot_fur'],
          0, 0, 0, fx,
        ));
        ocHead.add(this._entityTexBox(0.12, 0.08, 0.08, 'mob_ocelot_face', 0, -0.05, 0.17, fx));
        ocHead.add(this._entityTexBox(0.06, 0.09, 0.06, 'mob_ocelot_fur', -0.10, 0.16, -0.02, fx));
        ocHead.add(this._entityTexBox(0.06, 0.09, 0.06, 'mob_ocelot_fur', 0.10, 0.16, -0.02, fx));
        // 2-segment graceful jungle tail
        const t1 = this._entityTexBox(0.075, 0.075, 0.42, 'mob_ocelot_fur', 0, 0.50, -0.56, fx);
        t1.rotation.x = 0.26;
        const t2 = this._entityTexBox(0.065, 0.065, 0.36, 'mob_ocelot_fur', 0, 0.62, -0.88, fx);
        t2.rotation.x = 0.52;
        grp.add(t1, t2);
      } else if (mob === 'pufferfish') {
        // Wave 19 Mob #61: Pufferfish (entity/fish/pufferfish.png -> entityAtlas!) with 3 distinct puff states (0/1/2)!
        const pState = Math.max(0, Math.min(2, Math.round(Number(ent.puffer_state ?? ent.puff_state ?? 0) || 0)));
        if (pState === 0) {
          // Small 0.35 streamlined fish
          grp.add(this._entityTexBox(
            0.22, 0.20, 0.34,
            ['mob_pufferfish_small_body', 'mob_pufferfish_small_body', 'mob_pufferfish_small_body', 'mob_pufferfish_small_body', 'mob_pufferfish_small_front', 'mob_pufferfish_small_body'],
            0, 0.18, 0, fx,
          ));
          grp.add(this._entityBox(0.03, 0.16, 0.12, 0xeab308, 0, 0.18, -0.22, fx));
          for (const side of [-1, 1]) {
            const fin = this._entityBox(0.10, 0.04, 0.08, 0xfde047, side * 0.15, 0.16, 0.02, fx);
            fin.rotation.z = -side * 0.35;
            grp.add(fin);
          }
        } else if (pState === 1) {
          // Medium 0.50 semi-puffed spiky cube
          grp.add(this._entityTexBox(
            0.48, 0.46, 0.48,
            ['mob_pufferfish_med_front', 'mob_pufferfish_med_front', 'mob_pufferfish_med_top', 'mob_pufferfish_med_top', 'mob_pufferfish_med_front', 'mob_pufferfish_med_top'],
            0, 0.28, 0, fx,
          ));
          for (const sx of [-1, 1]) {
            for (const sy of [-1, 1]) {
              grp.add(this._entityBox(0.05, 0.05, 0.08, 0xfef08a, sx * 0.24, 0.28 + sy * 0.14, 0.24, fx));
              grp.add(this._entityBox(0.08, 0.05, 0.05, 0xfef08a, sx * 0.28, 0.28 + sy * 0.14, 0, fx));
            }
          }
        } else {
          // Full 0.70 inflated spiky pufferfish!
          grp.add(this._entityTexBox(
            0.70, 0.70, 0.70,
            ['mob_pufferfish_big_side', 'mob_pufferfish_big_side', 'mob_pufferfish_big_top', 'mob_pufferfish_big_top', 'mob_pufferfish_big_front', 'mob_pufferfish_big_side'],
            0, 0.38, 0, fx,
          ));
          const spikePos = [
            [0.39, 0.54, 0], [-0.39, 0.54, 0], [0.39, 0.22, 0], [-0.39, 0.22, 0],
            [0, 0.77, 0.18], [0, 0.77, -0.18], [0.18, 0.77, 0], [-0.18, 0.77, 0],
            [0.24, 0.38, 0.39], [-0.24, 0.38, 0.39], [0.24, 0.38, -0.39], [-0.24, 0.38, -0.39],
          ];
          for (const [spX, spY, spZ] of spikePos) {
            grp.add(this._entityBox(0.08, 0.08, 0.08, 0xfef9c3, spX, spY, spZ, fx));
          }
        }
      } else {
        // Textured Humanoid mobs: Zombie, Husk, Drowned, Skeleton, Stray, Bogged, Villager, Witch, Pillager, Evoker, Vindicator, Piglin, PiglinBrute, ZombifiedPiglin
        if (mob === 'husk') grp.scale.multiplyScalar(1.06);
        const isIllager = mob === 'pillager' || mob === 'evoker' || mob === 'vindicator';
        const vMeta = mob === 'villager' ? resolveVillagerMeta(ent) : null;
        const villagerLegTex = vMeta && vMeta.biome !== 'plains' ? `mob_villager_legs_${vMeta.biome}` : 'mob_villager_legs';
        const villagerBodyTex = vMeta
          ? (vMeta.prof
            ? `mob_villager_prof_${vMeta.prof}${vMeta.levelName ? `_lvl_${vMeta.levelName}` : ''}`
            : (vMeta.biome !== 'plains' ? `mob_villager_biome_${vMeta.biome}` : 'mob_villager_robe'))
          : 'mob_villager_robe';
        const legTex = mob === 'skeleton' ? 'mob_skeleton_limb'
          : mob === 'stray' ? 'mob_stray_limb'
          : mob === 'bogged' ? 'mob_bogged_limb'
          : mob === 'drowned' ? 'mob_drowned_pants'
          : mob === 'husk' ? 'mob_husk_pants'
          : mob === 'villager' ? villagerLegTex
          : mob === 'witch' ? 'mob_witch_robe'
          : mob === 'pillager' ? 'mob_pillager_robe'
          : mob === 'evoker' ? 'mob_evoker_robe'
          : mob === 'vindicator' ? 'mob_vindicator_robe'
          : mob === 'piglin_brute' ? 'mob_piglin_brute_body'
          : mob === 'piglin' ? 'mob_piglin_body'
          : mob === 'zombified_piglin' ? 'mob_zombified_piglin_body'
          : 'mob_zombie_pants';
        const bodyTex = mob === 'skeleton' ? 'mob_skeleton_body'
          : mob === 'stray' ? 'mob_stray_body'
          : mob === 'bogged' ? 'mob_bogged_body'
          : mob === 'drowned' ? 'mob_drowned_body'
          : mob === 'husk' ? 'mob_husk_body'
          : mob === 'villager' ? villagerBodyTex
          : mob === 'witch' ? 'mob_witch_robe'
          : mob === 'pillager' ? 'mob_pillager_robe'
          : mob === 'evoker' ? 'mob_evoker_robe'
          : mob === 'vindicator' ? 'mob_vindicator_robe'
          : mob === 'piglin_brute' ? 'mob_piglin_brute_body'
          : mob === 'piglin' ? 'mob_piglin_body'
          : mob === 'zombified_piglin' ? 'mob_zombified_piglin_body'
          : 'mob_zombie_body';
        const armTex = mob === 'skeleton' ? 'mob_skeleton_limb'
          : mob === 'stray' ? 'mob_stray_limb'
          : mob === 'bogged' ? 'mob_bogged_limb'
          : mob === 'drowned' ? 'mob_drowned_skin'
          : mob === 'husk' ? 'mob_husk_arm'
          : mob === 'zombie' ? 'mob_zombie_arm'
          : bodyTex;
        const headSide = mob === 'skeleton' ? 'mob_skeleton_head'
          : mob === 'stray' ? 'mob_stray_head'
          : mob === 'bogged' ? 'mob_bogged_head'
          : mob === 'drowned' ? 'mob_drowned_head'
          : mob === 'husk' ? 'mob_husk_head'
          : mob === 'piglin_brute' ? 'mob_piglin_brute_head'
          : mob === 'piglin' ? 'mob_piglin_head'
          : mob === 'zombified_piglin' ? 'mob_zombified_piglin_head'
          : mob === 'villager' ? 'mob_villager_head'
          : mob === 'witch' ? 'mob_witch_head'
          : mob === 'pillager' ? 'mob_pillager_head'
          : mob === 'evoker' ? 'mob_evoker_head'
          : mob === 'vindicator' ? 'mob_vindicator_head'
          : 'mob_zombie_head';
        const headTop = mob === 'villager' ? 'mob_villager_head_top' : headSide;
        const faceTex = mob === 'skeleton' ? 'mob_skeleton_face'
          : mob === 'stray' ? 'mob_stray_face'
          : mob === 'bogged' ? 'mob_bogged_face'
          : mob === 'drowned' ? 'mob_drowned_face'
          : mob === 'husk' ? 'mob_husk_face'
          : mob === 'villager' ? 'mob_villager_face'
          : mob === 'witch' ? 'mob_witch_face'
          : mob === 'pillager' ? 'mob_pillager_face'
          : mob === 'evoker' ? 'mob_evoker_face'
          : mob === 'vindicator' ? 'mob_vindicator_face'
          : mob === 'piglin_brute' ? 'mob_piglin_brute_face'
          : mob === 'piglin' ? 'mob_piglin_face'
          : mob === 'zombified_piglin' ? 'mob_zombified_piglin_face'
          : 'mob_zombie_face';
        const isSkel = mob === 'skeleton' || mob === 'stray' || mob === 'bogged';
        const thin = isSkel ? 0.14 : 0.22;
        const headH = (mob === 'villager' || mob === 'witch' || isIllager) ? 0.56 : 0.48;
        const armX = 0.24 + thin / 2;
        const humArmor = this._resolveMobArmorSlots(ent);
        const humLegL = addLimb(this._entityTexBox(thin, 0.72, thin, legTex, -0.13, 0.36, 0, fx), 0.72, 1, 0.52);
        const humLegR = addLimb(this._entityTexBox(thin, 0.72, thin, legTex, 0.13, 0.36, 0, fx), 0.72, -1, 0.52);
        if (humArmor.boots) {
          this._addMobBoot(humLegL, humArmor.boots, -0.60, thin, thin, fx, humArmor.glintFx);
          this._addMobBoot(humLegR, humArmor.boots, -0.60, thin, thin, fx, humArmor.glintFx);
        }
        if (humArmor.leggings) {
          this._addMobLeggings(grp, humLegL, humLegR, humArmor.leggings, 0.74, -0.22, thin, thin, fx, humArmor.glintFx);
        }
        grp.add(this._entityTexBox(0.48, 0.72, 0.28, bodyTex, 0, 1.08, 0, isSkel ? { ...fx, side: THREE.DoubleSide, cutout: true } : fx));
        if (humArmor.chestplate) {
          this._addMobChestplate(grp, humArmor.chestplate, 1.08, 0.48, 0.72, 0.28, armX, 1.30, thin, fx, humArmor.glintFx);
        }
        const isPiglinBartering = mob === 'piglin' && (Number(ent.barter_timer || 0) > 0 || !!ent.bartering || !!ent.admiring);
        const isEvokerCasting = mob === 'evoker' && !!(ent.casting || ent.spellcasting || ent.spell || Number(ent.spell_ticks || 0) > 0);
        const isWitchDrinking = mob === 'witch' && (Number(ent.witch_drink_ticks || ent.drink_ticks || 0) > 0 || !!ent.drinking);
        if (mob === 'zombie' || mob === 'husk' || mob === 'drowned' || isSkel) {
          const dMain = mob === 'drowned' ? String(ent.weapon || ent.held_item || ent.main_hand || '').toLowerCase().replace(/^minecraft:/, '') : '';
          const dOff = mob === 'drowned' ? String(ent.off_hand || ent.offhand || ent.offhand_item || '').toLowerCase().replace(/^minecraft:/, '') : '';
          const hasTrident = mob === 'drowned' && (dMain.includes('trident') || !!ent.has_trident);
          const hasNautilus = mob === 'drowned' && (dOff.includes('nautilus') || dMain.includes('nautilus') || !!ent.has_nautilus_shell);
          grp.add(this._entityTexBox(thin, thin, 0.68, armTex, -armX, 1.32, 0.26, fx));
          if (hasTrident) {
            // W18-V7: Drowned raising Prismarine Trident overhead in right hand!
            const rArm = this._entityTexBox(thin, 0.68, thin, armTex, armX, 1.62, 0.14, fx);
            rArm.rotation.x = -0.35;
            grp.add(rArm);
            const tri = new THREE.Group();
            tri.position.set(armX, 1.88, 0.30);
            tri.rotation.x = 0.28;
            tri.add(this._entityBox(0.055, 0.055, 1.05, 0x2dd4bf, 0, 0, -0.05, fx));
            tri.add(this._entityBox(0.26, 0.055, 0.055, 0x5eead4, 0, 0, 0.44, fx));
            tri.add(this._entityBox(0.045, 0.045, 0.28, 0x99f6e4, 0, 0, 0.60, fx));
            tri.add(this._entityBox(0.045, 0.045, 0.22, 0x99f6e4, -0.10, 0, 0.56, fx));
            tri.add(this._entityBox(0.045, 0.045, 0.22, 0x99f6e4, 0.10, 0, 0.56, fx));
            grp.add(tri);
          } else {
            grp.add(this._entityTexBox(thin, thin, 0.68, armTex, armX, 1.32, 0.26, fx));
          }
          if (hasNautilus) {
            // W18-V7: Drowned holding spiral Nautilus Shell in left hand!
            grp.add(this._entityBox(0.22, 0.22, 0.14, 0xf3e8d2, -armX, 1.30, 0.58, fx));
            grp.add(this._entityBox(0.14, 0.14, 0.16, 0xd49b7a, -armX, 1.31, 0.60, fx));
            grp.add(this._entityBox(0.07, 0.07, 0.18, 0x9a5b3f, -armX + 0.02, 1.30, 0.61, fx));
          }
          if (isSkel) {
            // Authentic curved wooden Minecraft Bow held out by Skeleton / Stray / Bogged!
            const bow = new THREE.Group();
            bow.position.set(armX - 0.04, 1.30, 0.60);
            bow.add(this._entityBox(0.05, 0.34, 0.06, 0x7c5329, 0, 0, 0.06, fx));
            const upperLimb = this._entityBox(0.05, 0.28, 0.05, 0x6b4520, 0, 0.25, -0.02, fx);
            upperLimb.rotation.x = -0.52;
            const lowerLimb = this._entityBox(0.05, 0.28, 0.05, 0x6b4520, 0, -0.25, -0.02, fx);
            lowerLimb.rotation.x = 0.52;
            const bowStr = this._entityBox(0.018, 0.68, 0.018, 0xd8dce4, 0, 0, -0.10, fx);
            bow.add(upperLimb, lowerLimb, bowStr);
            grp.add(bow);
          }
        } else if (isEvokerCasting) {
          // W18-V7: Evoker raised arms spellcasting pose + glowing cyan-violet spell sparks!
          const castL = this._entityTexBox(0.20, 0.64, 0.20, bodyTex, -0.44, 1.56, 0.08, fx);
          castL.rotation.z = 0.42;
          castL.rotation.x = -0.25;
          const castR = this._entityTexBox(0.20, 0.64, 0.20, bodyTex, 0.44, 1.56, 0.08, fx);
          castR.rotation.z = -0.42;
          castR.rotation.x = -0.25;
          grp.add(castL, castR);
          const spMat = this._makeFullbrightMat(0xc084fc);
          for (const sx of [-0.56, 0.56]) {
            const sp = new THREE.Mesh(this.geoCube, spMat);
            sp.scale.set(0.11, 0.11, 0.11);
            sp.position.set(sx, 1.92, 0.16);
            sp.userData._mergeSpec = { type: 'basic', colorHex: 0xc084fc, opacity: 1.0, transparent: false, depthWrite: true };
            grp.add(sp);
          }
        } else if (isWitchDrinking) {
          // W18-V7: Witch drinking glowing crimson Healing Potion bottle held up to mouth!
          grp.add(this._entityTexBox(0.18, 0.44, 0.20, bodyTex, -0.30, 1.18, 0.04, fx));
          const drinkArm = this._entityTexBox(0.20, 0.56, 0.20, bodyTex, 0.26, 1.36, 0.24, fx);
          drinkArm.rotation.x = -1.15;
          drinkArm.rotation.z = 0.32;
          grp.add(drinkArm);
          // 3D Potion Bottle held before Witch's face (0 extra DC via entityAtlas/basic merge!)
          grp.add(this._entityBox(0.14, 0.16, 0.14, 0xf43f5e, 0.06, 1.48, 0.38, fx));
          grp.add(this._entityBox(0.08, 0.07, 0.08, 0xcbd5e1, 0.06, 1.59, 0.38, fx));
          grp.add(this._entityBox(0.06, 0.05, 0.06, 0x9a6b3e, 0.06, 1.64, 0.38, fx));
          const potGlow = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xfb7185));
          potGlow.scale.set(0.08, 0.08, 0.08);
          potGlow.position.set(0.06, 1.48, 0.46);
          potGlow.userData._mergeSpec = { type: 'basic', colorHex: 0xfb7185, opacity: 1.0, transparent: false, depthWrite: true };
          grp.add(potGlow);
        } else if (mob === 'villager' || mob === 'witch' || mob === 'evoker') {
          // Iconic Minecraft folded Villager / Witch / Evoker sleeves across chest
          grp.add(this._entityTexBox(0.18, 0.44, 0.20, bodyTex, -0.30, 1.18, 0.04, fx));
          grp.add(this._entityTexBox(0.18, 0.44, 0.20, bodyTex, 0.30, 1.18, 0.04, fx));
          grp.add(this._entityTexBox(0.46, 0.20, 0.22, bodyTex, 0, 1.04, 0.16, fx));
        } else if (mob === 'pillager') {
          // Pillager aiming wooden Crossbow forward!
          grp.add(this._entityTexBox(0.20, 0.20, 0.58, bodyTex, -0.32, 1.24, 0.22, fx));
          grp.add(this._entityTexBox(0.20, 0.20, 0.58, bodyTex, 0.32, 1.24, 0.22, fx));
          const xbow = new THREE.Group();
          xbow.position.set(0.06, 1.22, 0.56);
          xbow.add(this._entityBox(0.07, 0.07, 0.48, 0x6e4724, 0, 0, 0, fx));
          xbow.add(this._entityBox(0.56, 0.05, 0.06, 0x52341a, 0, 0.01, 0.18, fx));
          xbow.add(this._entityBox(0.52, 0.02, 0.02, 0xd4d8e2, 0, 0.01, 0.04, fx));
          xbow.add(this._entityBox(0.03, 0.03, 0.38, 0x9ca3af, 0, 0.04, 0.10, fx));
          grp.add(xbow);
        } else if (mob === 'piglin') {
          // W18-V6: Piglin admiring Gold Ingot when barter_timer > 0, or holding Golden Sword / Crossbow!
          const pWpn = String(ent.weapon || ent.held_item || ent.main_hand || '').toLowerCase().replace(/^minecraft:/, '');
          if (isPiglinBartering) {
            const lArm = this._entityTexBox(0.20, 0.62, 0.20, armTex, -0.26, 1.18, 0.20, fx);
            lArm.rotation.x = -0.82;
            lArm.rotation.z = -0.22;
            const rArm = this._entityTexBox(0.20, 0.62, 0.20, armTex, 0.34, 1.12, 0.06, fx);
            rArm.rotation.x = -0.25;
            grp.add(lArm, rArm);
            // Gleaming 3D Gold Ingot held in left hand while Piglin tilts head down to inspect it!
            grp.add(this._entityTexBox(0.14, 0.065, 0.26, 'gold_block', -0.14, 1.16, 0.42, fx));
          } else if (pWpn.includes('sword')) {
            addLimb(this._entityTexBox(0.20, 0.66, 0.22, armTex, -0.34, 1.10, 0, fx), 1.40, -1, 0.44);
            const rArm = this._entityTexBox(0.20, 0.66, 0.22, armTex, 0.34, 1.24, 0.22, fx);
            rArm.rotation.x = -0.85;
            grp.add(rArm);
            const gSw = new THREE.Group();
            gSw.position.set(0.35, 1.12, 0.54);
            gSw.rotation.x = 0.68;
            gSw.add(this._entityBox(0.06, 0.20, 0.06, 0x5c3c1e, 0, -0.05, 0, fx));
            gSw.add(this._entityBox(0.22, 0.06, 0.07, 0xe8b923, 0, 0.06, 0, fx));
            gSw.add(this._entityTexBox(0.10, 0.54, 0.045, 'gold_block', 0, 0.35, 0, fx));
            gSw.add(this._entityTexBox(0.065, 0.10, 0.045, 'gold_block', 0, 0.66, 0, fx));
            grp.add(gSw);
          } else {
            // Default Piglin Crossbow aiming pose!
            grp.add(this._entityTexBox(0.20, 0.20, 0.58, armTex, -0.32, 1.24, 0.22, fx));
            grp.add(this._entityTexBox(0.20, 0.20, 0.58, armTex, 0.32, 1.24, 0.22, fx));
            const xbow = new THREE.Group();
            xbow.position.set(0.06, 1.22, 0.56);
            xbow.add(this._entityBox(0.07, 0.07, 0.48, 0x6e4724, 0, 0, 0, fx));
            xbow.add(this._entityBox(0.56, 0.05, 0.06, 0x52341a, 0, 0.01, 0.18, fx));
            xbow.add(this._entityBox(0.52, 0.02, 0.02, 0xd4d8e2, 0, 0.01, 0.04, fx));
            xbow.add(this._entityBox(0.03, 0.03, 0.38, 0x9ca3af, 0, 0.04, 0.10, fx));
            grp.add(xbow);
          }
        } else if (mob === 'vindicator' || mob === 'piglin_brute') {
          // Vindicator (Iron Axe) & Piglin Brute (Golden Axe) — normalized roughness/metalness so it merges cleanly without splitting buckets!
          const isBrute = mob === 'piglin_brute';
          addLimb(this._entityTexBox(0.20, 0.66, 0.22, bodyTex, -0.34, 1.10, 0, fx), 1.40, -1, 0.44);
          const vArm = this._entityTexBox(0.20, 0.66, 0.22, bodyTex, 0.34, 1.26, 0.22, fx);
          vArm.rotation.x = -0.95;
          grp.add(vArm);
          const axe = new THREE.Group();
          axe.position.set(0.36, 1.18, 0.56);
          axe.rotation.x = 0.55;
          axe.add(this._entityBox(0.055, 0.62, 0.055, 0x5c3c1e, 0, 0.18, 0, fx));
          axe.add(this._entityBox(0.05, 0.24, 0.22, isBrute ? 0xf5c842 : 0xc8d0dc, 0, 0.44, 0.11, fx));
          axe.add(this._entityBox(0.05, 0.16, 0.08, isBrute ? 0xca8a04 : 0x9aa3b2, 0, 0.44, -0.05, fx));
          grp.add(axe);
        } else if (mob === 'zombified_piglin') {
          const isZAngry = Number(ent.zombified_piglin_anger || 0) > 0 || !!ent.angry;
          if (isZAngry) {
            // W19-V7: Provoked Zombified Piglin raised-sword attack pose (both arms pitched -1.35)!
            const lArm = this._entityTexBox(0.20, 0.66, 0.22, armTex, -0.34, 1.34, 0.28, fx);
            lArm.rotation.x = -1.35;
            const rArm = this._entityTexBox(0.20, 0.66, 0.22, armTex, 0.34, 1.34, 0.28, fx);
            rArm.rotation.x = -1.35;
            grp.add(lArm, rArm);
          } else {
            addLimb(this._entityTexBox(0.20, 0.66, 0.22, armTex, -0.34, 1.10, 0, fx), 1.40, -1, 0.44);
            const rArm = this._entityTexBox(0.20, 0.66, 0.22, armTex, 0.34, 1.24, 0.22, fx);
            rArm.rotation.x = -0.85;
            grp.add(rArm);
          }
          // Zombified Piglin Golden Sword held in right hand (normalized material so it merges in 1 bucket!)
          const gSw = new THREE.Group();
          gSw.position.set(0.35, isZAngry ? 1.42 : 1.12, isZAngry ? 0.62 : 0.54);
          gSw.rotation.x = isZAngry ? 0.22 : 0.68;
          gSw.add(this._entityBox(0.06, 0.20, 0.06, 0x5c3c1e, 0, -0.05, 0, fx));
          gSw.add(this._entityBox(0.22, 0.06, 0.07, 0xe8b923, 0, 0.06, 0, fx));
          gSw.add(this._entityTexBox(0.10, 0.54, 0.045, 'gold_block', 0, 0.35, 0, fx));
          gSw.add(this._entityTexBox(0.065, 0.10, 0.045, 'gold_block', 0, 0.66, 0, fx));
          grp.add(gSw);
        } else {
          addLimb(this._entityTexBox(0.20, 0.66, 0.22, armTex, -0.34, 1.10, 0, fx), 1.40, -1, 0.44);
          addLimb(this._entityTexBox(0.20, 0.66, 0.22, armTex, 0.34, 1.10, 0, fx), 1.40, 1, 0.44);
        }
        // W19-V7: Villager or humanoid mob holding Totem of Undying in offhand!
        const offhandRaw = String(ent.offhand_item || ent.off_hand || ent.offhand || '').toLowerCase().replace(/^minecraft:/, '');
        if (offhandRaw.includes('totem')) {
          this._addOffhandTotem(grp, -0.36, 1.14, 0.32, fx);
        }
        const humHead = makeHeadGroup(1.44, 0);
        if (isPiglinBartering) humHead.rotation.x = 0.46;
        else if (isWitchDrinking) humHead.rotation.x = -0.18;
        humHead.add(this._entityTexBox(
          0.48, headH, 0.48,
          [headSide, headSide, headTop, headTop, faceTex, headSide],
          0, headH / 2, 0, fx,
        ));
        if (mob === 'zombified_piglin' && (Number(ent.zombified_piglin_anger || 0) > 0 || !!ent.angry)) {
          for (const zxOff of [-0.11, 0.11]) {
            const ze = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xff2222));
            ze.scale.set(0.09, 0.055, 0.015);
            ze.position.set(zxOff, 0.24, 0.246);
            ze.userData._mergeSpec = { type: 'basic', colorHex: 0xff2222, opacity: 1.0, transparent: false, depthWrite: true };
            humHead.add(ze);
          }
        }
        if (humArmor.helmet) {
          this._addMobHelmet(humHead, humArmor.helmet, headH / 2, 0.48, headH, 0.48, fx, humArmor.glintFx);
        }
        if (mob === 'drowned') {
          // Fullbright glowing cyan Drowned eyes -> merged into 1 mesh!
          const drEye = this._makeFullbrightMat(0x44f5e6);
          for (const dxOff of [-0.11, 0.11]) {
            const de = new THREE.Mesh(this.geoCube, drEye);
            de.scale.set(0.10, 0.055, 0.015);
            de.position.set(dxOff, 0.22, 0.246);
            de.userData._mergeSpec = { type: 'basic', colorHex: 0x44f5e6, opacity: 1.0, transparent: false, depthWrite: true };
            humHead.add(de);
          }
        }
        if (mob === 'bogged') {
          // Bogged fullbright pale-cyan eyes -> merged into 1 mesh + merged skull mushrooms -> 1 mesh!
          const bogEye = this._makeFullbrightMat(0x67e8f9);
          for (const bxOff of [-0.11, 0.11]) {
            const be = new THREE.Mesh(this.geoCube, bogEye);
            be.scale.set(0.09, 0.05, 0.015);
            be.position.set(bxOff, 0.22, 0.246);
            be.userData._mergeSpec = { type: 'basic', colorHex: 0x67e8f9, opacity: 1.0, transparent: false, depthWrite: true };
            humHead.add(be);
          }
          const bogMushElems = [
            { from: [4.2, 7.6, 8.96], to: [8.68, 12.08, 8.96], elemRot: { angle: 45, axis: 'y', origin: [6.4, 9.8, 8.96] }, faces: { north: { tex: 'red_mushroom', uv: [0, 0, 16, 16] } } },
            { from: [4.2, 7.6, 8.96], to: [8.68, 12.08, 8.96], elemRot: { angle: -45, axis: 'y', origin: [6.4, 9.8, 8.96] }, faces: { north: { tex: 'red_mushroom', uv: [0, 0, 16, 16] } } },
            { from: [8.0, 7.6, 7.04], to: [11.84, 11.44, 7.04], elemRot: { angle: 45, axis: 'y', origin: [9.92, 9.5, 7.04] }, faces: { north: { tex: 'brown_mushroom', uv: [0, 0, 16, 16] } } },
            { from: [8.0, 7.6, 7.04], to: [11.84, 11.44, 7.04], elemRot: { angle: -45, axis: 'y', origin: [9.92, 9.5, 7.04] }, faces: { north: { tex: 'brown_mushroom', uv: [0, 0, 16, 16] } } },
          ];
          const bogMushGeo = this._buildAtlasMcElemsGeo('bogged_skull_mushrooms', bogMushElems);
          if (bogMushGeo) {
            const bm = new THREE.Mesh(bogMushGeo, this._makeAtlasMat(2, 1.0, { side: THREE.DoubleSide }));
            bm.position.set(0, 0.50, 0);
            humHead.add(bm);
          }
        }
        if (mob === 'piglin' || mob === 'piglin_brute' || mob === 'zombified_piglin') {
          // Angled floppy side ears + 3D protruding piglin snout + ivory tusks!
          const earL = this._entityTexBox(0.07, 0.28, 0.22, headSide, -0.28, 0.22, 0, fx);
          earL.rotation.z = -0.46;
          const earR = this._entityTexBox(0.07, 0.28, 0.22, headSide, 0.28, 0.22, 0, fx);
          earR.rotation.z = 0.46;
          humHead.add(earL, earR);
          humHead.add(this._entityTexBox(
            0.22, 0.16, 0.08,
            [headSide, headSide, headSide, headSide, 'mob_pig_snout', headSide],
            0, 0.18, 0.27, fx,
          ));
          humHead.add(this._entityBox(0.045, 0.09, 0.045, 0xf2ece0, -0.12, 0.15, 0.28, fx));
          humHead.add(this._entityBox(0.045, 0.09, 0.045, 0xf2ece0, 0.12, 0.15, 0.28, fx));
        }
        if (mob === 'villager' || mob === 'witch' || isIllager) {
          humHead.add(this._entityTexBox(0.11, 0.20, 0.11, headSide, 0, 0.10, 0.28, fx));
        }
        if (mob === 'villager' && vMeta) {
          this._addVillagerHeadwearAndBadge(humHead, grp, vMeta, fx, !!humArmor.helmet);
        }
        if (isIllager) {
          // Prominent dark Illager brow ridge
          humHead.add(this._entityBox(0.46, 0.06, 0.04, 0x26292e, 0, 0.33, 0.25, fx));
        }
        if (mob === 'witch') {
          // 4-tier tilted pointed Witch hat with iconic dark-green hat band!
          humHead.add(this._entityBox(0.66, 0.07, 0.66, 0x1d1b24, 0, 0.58, 0, fx));
          humHead.add(this._entityBox(0.44, 0.07, 0.44, 0x346b28, 0, 0.65, 0, fx));
          humHead.add(this._entityBox(0.40, 0.24, 0.40, 0x1d1b24, 0, 0.80, -0.01, fx));
          const tier3 = this._entityBox(0.24, 0.24, 0.24, 0x1d1b24, 0, 1.02, -0.05, fx);
          tier3.rotation.set(-0.15, 0, 0.06);
          const tier4 = this._entityBox(0.11, 0.18, 0.11, 0x1d1b24, 0.02, 1.20, -0.11, fx);
          tier4.rotation.set(-0.30, 0, 0.12);
          humHead.add(tier3, tier4);
        }
      }
      if (swingLimbs.length) grp.userData.swingLimbs = swingLimbs;
      if (fire) {
        // W19-GL3: Route burning-mob flames onto `_dynMobCutoutAtlasMesh` via entityAtlas `'fire_0'` + `aEmissive` (0 extra DC)!
        const fm = new THREE.Mesh(this._getCrossedFireGeo(), this._makeEntityAtlasMat({ cutout: true, side: THREE.DoubleSide, useVertexEmissive: true }));
        fm.userData._mergeSpec = { type: 'fire_crossed' };
        grp.add(fm);
      }
      // W14-GL1 + W19-GL3: Merge static parts & idle limbs (respecting paused GT 0 speed > 0.25 guard!)
      const velChk = ent.vel || ent.velocity;
      const spdMob = Array.isArray(velChk) ? Math.hypot(Number(velChk[0]) || 0, Number(velChk[1]) || 0, Number(velChk[2]) || 0) : 0;
      const isMovingMob = !!(ent._moving || (ent._forInstancedBatch && !ent._mergeStaticLimbs) || (!this._isPlaying ? spdMob > 0.25 : spdMob > 0.003));
      const mergeIdle = !!ent._mergeStaticLimbs || !isMovingMob;
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: mergeIdle, convertSingletons: !ent._forInstancedBatch });
      // Track 2.1: Vanilla Spectral/Bell Glowing Outline (1 BackSide white-gold silhouette hull, depthWrite: false)
      if (glowing) {
        const outline = this._buildGlowingOutlineMesh(grp, 0.035);
        if (outline) grp.add(outline);
      }
      return grp;
    }

    if (et === 'boat' || et === 'chest_boat') {
      // W19-GL3: Convert Boat & Chest Boat boxes to `_entityTexBox` -> folds into `_staticMobAtlasMesh` / `_dynMobAtlasMesh`!
      grp.position.set(ex, ey, ez);
      const wTex = ent.wood ? `${ent.wood}_planks` : 'oak_planks';
      grp.add(this._entityTexBox(1.26, 0.10, 0.92, wTex, 0, 0.08, 0));
      grp.add(this._entityTexBox(1.26, 0.34, 0.10, wTex, 0, 0.26, 0.41));
      grp.add(this._entityTexBox(1.26, 0.34, 0.10, wTex, 0, 0.26, -0.41));
      grp.add(this._entityTexBox(0.10, 0.34, 0.72, wTex, 0.58, 0.26, 0));
      grp.add(this._entityTexBox(0.10, 0.34, 0.72, wTex, -0.58, 0.26, 0));
      if (et === 'chest_boat' || ent.inventory) {
        grp.add(this._entityTexBox(
          0.56, 0.56, 0.56,
          ['chest_front', 'chest_side', 'chest_top', 'chest_bottom', 'chest_side', 'chest_side'],
          -0.18, 0.41, 0,
        ));
        grp.add(this._entityTexBox(0.05, 0.14, 0.09, 'chest_latch', 0.115, 0.46, 0));
      }
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    if (et === 'end_crystal') {
      grp.position.set(ex, ey, ez);
      const showBase = ent.show_bottom !== false && ent.base !== false;
      if (showBase) {
        // W16-GL3: Build bedrock pedestal via _entityTexBox -> merges into shared _staticMobAtlasMesh!
        grp.add(this._entityTexBox(0.75, 0.25, 0.75, 'bedrock', 0, 0.125, 0));
        this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      }
      // W17-GL1: Shells, cores, and healing beams are driven by global InstancedMesh pools (2 DC idle, 4 DC active across ALL crystals!)
      grp.userData.endCrystalPooled = {
        baseY: showBase ? 1.15 : 0.95,
        beamTarget: (Array.isArray(ent.beam_target) && ent.beam_target.length >= 3)
          ? [Number(ent.beam_target[0]) || 0, Number(ent.beam_target[1]) || 0, Number(ent.beam_target[2]) || 0]
          : null,
      };
      return grp;
    }

    if (et === 'item_frame' || et === 'glow_item_frame') {
      grp.position.set(ex, ey, ez);
      const isGlow = et === 'glow_item_frame' || !!ent.glow;
      const frame = this._buildItemFrameAssembly(isGlow, ent.has_item !== false, ent.item || 'diamond', ent.rotation | 0, 1.0);
      grp.add(frame);
      const f = ent.facing || 'south';
      if (f === 'up') grp.rotation.x = -Math.PI / 2;
      else if (f === 'down') grp.rotation.x = Math.PI / 2;
      else if (f === 'north') grp.rotation.y = Math.PI;
      else if (f === 'east') grp.rotation.y = Math.PI / 2;
      else if (f === 'west') grp.rotation.y = -Math.PI / 2;
      else grp.rotation.y = 0;
      return grp;
    }

    if (et === 'armor_stand') {
      // W19-GL3 + W19-V2: Convert Armor Stand to `_entityTexBox` + official 1.21.4 humanoid armor textures -> folds into `_staticMobAtlasMesh`!
      grp.position.set(ex, ey, ez);
      grp.rotation.y = -((Number(ent.yaw || 0) * Math.PI) / 180);
      if (ent.small) grp.scale.setScalar(0.5);
      const isInvisible = !!ent.invisible;
      const noBase = !!ent.no_base_plate;
      const pose = ent.pose && typeof ent.pose === 'object' ? ent.pose : null;
      const armorItems = Array.isArray(ent.armor_items) ? ent.armor_items : [];
      const handItems = Array.isArray(ent.hand_items) ? ent.hand_items : [];
      const d2r = Math.PI / 180;
      const applyPoseRot = (obj, key) => {
        const arr = pose?.[key] || pose?.[key.toLowerCase()];
        if (Array.isArray(arr) && arr.length >= 3) {
          obj.rotation.set((Number(arr[0]) || 0) * d2r, (Number(arr[1]) || 0) * d2r, (Number(arr[2]) || 0) * d2r, 'XYZ');
        }
      };
      const asBoots = armorItems[0]?.item || armorItems[0] || ent.boots || '';
      const asLegs = armorItems[1]?.item || armorItems[1] || ent.leggings || '';
      const asChest = armorItems[2]?.item || armorItems[2] || ent.chestplate || '';
      const asHelm = armorItems[3]?.item || armorItems[3] || ent.helmet || '';
      const asGlint = Number(ent.frost_walker_level || 0) > 0 ? { emissive: 0xa855f7, emissiveIntensity: 0.25 } : null;

      if (!isInvisible && !noBase) {
        grp.add(this._entityTexBox(0.74, 0.08, 0.74, 'smooth_stone', 0, 0.04, 0));
      }
      const legPivs = [];
      for (const [side, key] of [[-1, 'LeftLeg'], [1, 'RightLeg']]) {
        const legPiv = new THREE.Group();
        legPiv.position.set(side * 0.12, 0.76, 0);
        applyPoseRot(legPiv, key);
        if (!isInvisible) legPiv.add(this._entityTexBox(0.10, 0.68, 0.10, 'armor_stand_wood', 0, -0.34, 0));
        if (asBoots) this._addMobBoot(legPiv, asBoots, -0.58, 0.18, 0.18, {}, asGlint);
        grp.add(legPiv);
        legPivs.push(legPiv);
      }
      if (asLegs) {
        this._addMobLeggings(grp, legPivs[0], legPivs[1], asLegs, 0.78, -0.22, 0.18, 0.18, {}, asGlint);
      }
      const bodyPiv = new THREE.Group();
      bodyPiv.position.set(0, 1.44, 0);
      applyPoseRot(bodyPiv, 'Body');
      if (!isInvisible) {
        bodyPiv.add(this._entityTexBox(0.46, 0.12, 0.14, 'armor_stand_wood', 0, -0.64, 0));
        bodyPiv.add(this._entityTexBox(0.10, 0.56, 0.10, 'armor_stand_wood', -0.12, -0.32, 0));
        bodyPiv.add(this._entityTexBox(0.10, 0.56, 0.10, 'armor_stand_wood', 0.12, -0.32, 0));
        bodyPiv.add(this._entityTexBox(0.78, 0.12, 0.14, 'armor_stand_wood', 0, 0, 0));
      }
      if (asChest) {
        this._addMobChestplate(bodyPiv, asChest, -0.34, 0.48, 0.68, 0.28, 0.34, -0.12, 0.18, {}, asGlint);
      }
      grp.add(bodyPiv);
      const armDefs = [[-1, 'LeftArm', handItems[1]], [1, 'RightArm', handItems[0]]];
      for (const [side, key, heldIt] of armDefs) {
        const armPiv = new THREE.Group();
        armPiv.position.set(side * 0.34, 1.42, 0);
        applyPoseRot(armPiv, key);
        if (!isInvisible) armPiv.add(this._entityTexBox(0.10, 0.62, 0.10, 'armor_stand_wood', 0, -0.30, 0));
        const hName = String(heldIt?.item || heldIt || '').toLowerCase().replace(/^minecraft:/, '');
        if (hName) {
          const itemMat = this._makeStdMat(`item_${hName}`, 1.0, { cutout: true, side: THREE.DoubleSide });
          const iq = new THREE.Mesh(this.geoItemFramePlane, itemMat);
          iq.scale.set(0.56, 0.56, 1);
          iq.position.set(0, -0.58, 0.18);
          iq.rotation.y = Math.PI / 2;
          armPiv.add(iq);
        }
        grp.add(armPiv);
      }
      const headPiv = new THREE.Group();
      headPiv.position.set(0, 1.50, 0);
      applyPoseRot(headPiv, 'Head');
      if (!isInvisible) headPiv.add(this._entityTexBox(0.14, 0.44, 0.14, 'armor_stand_wood', 0, 0.22, 0));
      if (asHelm) this._addMobHelmet(headPiv, asHelm, 0.24, 0.46, 0.46, 0.46, {}, asGlint);
      grp.add(headPiv);
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    if (et === 'wind_charge') {
      grp.position.set(ex, ey + 0.18, ez);
      const bwRes = this._getBreezeWindResources();
      const shell = new THREE.Mesh(this.geoCube, bwRes.windMat);
      shell.scale.set(0.42, 0.42, 0.42);
      shell.renderOrder = 3;
      const core = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xe0f2fe, { transparent: true, opacity: 0.90 }));
      core.scale.set(0.20, 0.20, 0.20);
      grp.add(shell, core);
      grp.userData.windCharge = { shell, core };
      return grp;
    }

    if (et === 'splash_potion' || et === 'lingering_potion' || et === 'experience_bottle') {
      grp.position.set(ex, ey + 0.18, ez);
      const eff = String(ent.potion || ent.effect || ent.potion_effect || (et === 'experience_bottle' ? 'xp' : 'water')).toLowerCase().replace(/^minecraft:/, '');
      const potColors = {
        wind_charged: 0xa5b4fc,
        oozing: 0x84cc16,
        weaving: 0xe2e8f0,
        infested: 0x64748b,
        weakness: 0x6b7280,
        harming: 0x7f1d1d,
        healing: 0xf43f5e,
        swiftness: 0x38bdf8,
        water: 0x3b82f6,
        poison: 0x22c55e,
        regeneration: 0xf472b6,
        fire_resistance: 0xf97316,
        strength: 0xb91c1c,
        invisibility: 0xcbd5e1,
        xp: 0xa3e635,
      };
      const liqHex = potColors[eff] ?? (eff.includes('wind') ? 0xa5b4fc : (eff.includes('weak') ? 0x6b7280 : (eff.includes('heal') ? 0xf43f5e : (eff.includes('harm') ? 0x7f1d1d : 0x3b82f6))));
      const isLing = et === 'lingering_potion';
      const isXp = et === 'experience_bottle';
      const glassMat = this._makeColorMat(0xdbeafe, { transparent: true, opacity: 0.42, roughness: 0.15, depthWrite: false });
      const body = new THREE.Mesh(this.geoCube, glassMat);
      body.scale.set(isLing ? 0.32 : 0.26, 0.26, isLing ? 0.32 : 0.26);
      body.renderOrder = 3;
      const neck = new THREE.Mesh(this.geoCube, glassMat);
      neck.scale.set(0.11, 0.12, 0.11);
      neck.position.set(0, 0.18, 0);
      neck.renderOrder = 3;
      const core = this._entityBox(isLing ? 0.23 : 0.19, 0.19, isLing ? 0.23 : 0.19, liqHex, 0, -0.01, 0, {
        emissive: isXp ? 0xfacc15 : liqHex,
        emissiveIntensity: isXp ? 0.85 : 0.55,
        roughness: 0.25,
      });
      const cork = this._entityBox(0.09, 0.06, 0.09, 0x9a6b3e, 0, 0.25, 0);
      grp.add(core, body, neck, cork);
      return grp;
    }

    if (et === 'arrow' || et === 'spectral_arrow' || et === 'trident') {
      // W19-V8: Official 1.21.4 Textured Trident, Arrow, Spectral Arrow & Potion-Tinted Tipped Arrows batched onto entityAtlas!
      grp.position.set(ex, ey + (et === 'trident' ? 0.35 : 0.18), ez);
      const isTri = et === 'trident';
      const isSpectral = et === 'spectral_arrow';
      const vel = ent.vel || ent.velocity;
      const proj = new THREE.Group();
      if (isTri) {
        proj.add(this._entityTexBox(0.06, 0.06, 1.08, 'proj_trident_shaft', 0, 0, -0.04));
        proj.add(this._entityTexBox(0.28, 0.06, 0.07, 'proj_trident_shaft', 0, 0, 0.44));
        proj.add(this._entityTexBox(0.26, 0.05, 0.30, 'proj_trident_head', 0, 0, 0.60, { cutout: true, side: THREE.DoubleSide, emissive: 0x14b8a6, emissiveIntensity: 0.25 }));
        proj.add(this._entityTexBox(0.05, 0.26, 0.30, 'proj_trident_head', 0, 0, 0.60, { cutout: true, side: THREE.DoubleSide, emissive: 0x14b8a6, emissiveIntensity: 0.25 }));
      } else {
        const arrowOnFire = !!(ent.arrow_on_fire || Number(ent.on_fire || 0) > 0 || ent.flaming);
        const potRaw = String(ent.potion_effect || ent.potion || ent.arrow_effect || '').toLowerCase().replace(/^minecraft:/, '');
        const hasTipped = !!potRaw && potRaw !== 'water' && potRaw !== 'none';
        const tipHex = hasTipped ? resolvePotionColorHex(potRaw, 0x22c55e) : 0xffffff;
        const shaftTex = isSpectral ? 'proj_spectral_arrow_shaft' : 'proj_arrow_shaft';
        const fletchTex = isSpectral ? 'proj_spectral_arrow_fletch' : 'proj_arrow_fletch';
        const arrFx = isSpectral
          ? { cutout: true, side: THREE.DoubleSide, emissive: 0xfacc15, emissiveIntensity: 0.72 }
          : { cutout: true, side: THREE.DoubleSide };
        proj.add(this._entityTexBox(0.05, 0.05, 0.68, shaftTex, 0, 0, 0, arrFx));
        proj.add(this._entityTexBox(0.22, 0.02, 0.22, fletchTex, 0, 0, -0.25, arrFx));
        proj.add(this._entityTexBox(0.02, 0.22, 0.22, fletchTex, 0, 0, -0.25, arrFx));
        if (hasTipped) {
          proj.add(this._entityBox(0.095, 0.095, 0.14, tipHex, 0, 0, 0.34, { emissive: tipHex, emissiveIntensity: 0.55 }));
        } else if (arrowOnFire) {
          proj.add(this._entityBox(0.09, 0.09, 0.13, 0xf97316, 0, 0, 0.34, { emissive: 0xff6b00, emissiveIntensity: 0.75 }));
        }
        if (arrowOnFire) {
          const sparkTip = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xfef08a));
          sparkTip.scale.set(0.11, 0.11, 0.11);
          sparkTip.position.set(0, 0, 0.37);
          sparkTip.userData._mergeSpec = { type: 'basic', colorHex: 0xfef08a, opacity: 1.0, transparent: false, depthWrite: true };
          proj.add(sparkTip);
          const fm = new THREE.Mesh(this._getCrossedFireGeo(), this._makeEntityAtlasMat({ cutout: true, side: THREE.DoubleSide, useVertexEmissive: true }));
          fm.scale.set(0.42, 0.38, 0.42);
          fm.position.set(0, -0.14, 0.14);
          fm.userData._mergeSpec = { type: 'fire_crossed' };
          proj.add(fm);
        }
      }
      if (Array.isArray(vel) && vel.length >= 3) {
        const vx = Number(vel[0]) || 0, vy = Number(vel[1]) || 0, vz = Number(vel[2]) || 0;
        if (vx * vx + vy * vy + vz * vz > 1e-5) {
          const dir = this._tmpVec3.set(vx, vy, vz).normalize();
          proj.quaternion.setFromUnitVectors(this._tmpVec3b.set(0, 0, 1), dir);
        }
      }
      grp.add(proj);
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    if (et === 'firework_rocket') {
      grp.position.set(ex, ey + 0.18, ez);
      grp.add(this._entityBox(0.14, 0.32, 0.14, 0xdc2626, 0, 0.10, 0));
      grp.add(this._entityBox(0.15, 0.07, 0.15, 0xf8fafc, 0, 0.14, 0));
      grp.add(this._entityBox(0.10, 0.12, 0.10, 0x991b1b, 0, 0.31, 0));
      grp.add(this._entityBox(0.07, 0.09, 0.07, 0xfacc15, 0, -0.10, 0, { emissive: 0xff8c1a, emissiveIntensity: 0.95 }));
      this._mergeEntityBoxesByMat(grp);
      return grp;
    }

    if (et === 'fishing_bobber') {
      grp.position.set(ex, ey + 0.18, ez);
      grp.add(this._entityBox(0.18, 0.10, 0.18, 0xef4444, 0, 0.06, 0));
      grp.add(this._entityBox(0.18, 0.10, 0.18, 0xf8fafc, 0, -0.04, 0));
      grp.add(this._entityBox(0.04, 0.14, 0.04, 0x334155, 0, -0.15, 0));
      grp.add(this._entityBox(0.10, 0.04, 0.04, 0x334155, 0.04, -0.21, 0));
      this._mergeEntityBoxesByMat(grp);
      return grp;
    }

    if (et === 'wither_skull') {
      grp.position.set(ex, ey + 0.18, ez);
      const isBlue = !!(ent.dangerous || ent.charged || ent.blue || ent.wither_skull_charged);
      const wFaces = ['mob_wither_head', 'mob_wither_head', 'mob_wither_head', 'mob_wither_head', 'mob_wither_face', 'mob_wither_head'];
      grp.add(this._entityTexBox(0.34, 0.34, 0.34, wFaces, 0, 0, 0, isBlue ? { emissive: 0x38bdf8, emissiveIntensity: 0.65 } : {}));
      if (isBlue) {
        const aura = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0x60a5fa, { transparent: true, opacity: 0.38, depthWrite: false }));
        aura.scale.set(0.44, 0.44, 0.44);
        aura.renderOrder = 3;
        grp.add(aura);
      }
      return grp;
    }

    if (et === 'large_fireball' || et === 'fireball') {
      // W18-GL4: Collapse LargeFireball from 2-3 DC down to 1 DC with cached composited SpriteMaterial (bright gold/white flare when reflected)!
      grp.position.set(ex, ey + 0.42, ez);
      const reflected = !!(ent.fireball_reflected || ent.reflected);
      const sp = new THREE.Sprite(this._getFireballSpriteMat(reflected));
      sp.scale.set(reflected ? 1.18 : 1.04, reflected ? 1.18 : 1.04, 1);
      sp.renderOrder = 3;
      grp.add(sp);
      return grp;
    }

    if (et === 'shulker_bullet') {
      // W18-V3: 2 counter-rotating glowing cubes with official entity/shulker/spark.png (coalesced into _dynMobAtlasMesh + _dynMobBasicMesh -> 0 extra DC!)
      grp.position.set(ex, ey + 0.25, ez);
      const sbOuter = new THREE.Group();
      sbOuter.add(this._entityTexBox(0.32, 0.32, 0.32, 'shulker_spark', 0, 0, 0));
      const sbInner = new THREE.Group();
      sbInner.add(this._entityTexBox(0.24, 0.24, 0.24, 'shulker_spark_alt', 0, 0, 0));
      const coreGlow = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xfef9c3));
      coreGlow.scale.set(0.14, 0.14, 0.14);
      coreGlow.userData._mergeSpec = { type: 'basic', colorHex: 0xfef9c3, opacity: 1.0, transparent: false, depthWrite: true };
      sbInner.add(coreGlow);
      grp.add(sbOuter, sbInner);
      grp.userData.shulkerBullet = { outer: sbOuter, inner: sbInner };
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: false, convertSingletons: true });
      return grp;
    }

    if (et === 'egg' || et === 'snowball' || et === 'ender_pearl') {
      grp.position.set(ex, ey + 0.18, ez);
      const spriteMap = {
        egg: 'item_egg',
        snowball: 'item_snowball',
        ender_pearl: 'item_ender_pearl',
      };
      const sp = new THREE.Sprite(this._makeItemSpriteMat(spriteMap[et] || 'item_snowball'));
      sp.scale.set(0.46, 0.46, 1);
      grp.add(sp);
      return grp;
    }

    if (et === 'small_fireball') {
      // W19-V8: Small Fireball (Blaze / Dispenser Fire Charge) using official `particle/flame.png` + glowing core on entityAtlas!
      grp.position.set(ex, ey + 0.26, ez);
      grp.userData.isDroppedItem = true;
      grp.add(this._entityTexBox(0.36, 0.36, 0.04, 'particle_flame', 0, 0, 0, { cutout: true, side: THREE.DoubleSide, emissive: 0xff8c1a, emissiveIntensity: 0.85 }));
      grp.add(this._entityTexBox(0.04, 0.36, 0.36, 'particle_flame', 0, 0, 0, { cutout: true, side: THREE.DoubleSide, emissive: 0xff8c1a, emissiveIntensity: 0.85 }));
      const core = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xfef08a));
      core.scale.set(0.18, 0.18, 0.18);
      core.userData._mergeSpec = { type: 'basic', colorHex: 0xfef08a, opacity: 1.0, transparent: false, depthWrite: true };
      grp.add(core);
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    if (et === 'dragon_fireball') {
      // W19-V8: Purple Ender Dragon Fireball orb batched on entityAtlas!
      grp.position.set(ex, ey + 0.42, ez);
      grp.userData.isDroppedItem = true;
      grp.add(this._entityBox(0.56, 0.56, 0.56, 0x9333ea, 0, 0, 0, { emissive: 0xa855f7, emissiveIntensity: 0.72 }));
      const core = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(0xf5d0fe));
      core.scale.set(0.34, 0.34, 0.34);
      core.userData._mergeSpec = { type: 'basic', colorHex: 0xf5d0fe, opacity: 1.0, transparent: false, depthWrite: true };
      grp.add(core);
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    if (et === 'area_effect_cloud') {
      // W19-V10: Translucent potion-colored ground ring scaled to `radius` (purple-magenta when `is_dragon_breath`)!
      grp.position.set(ex, ey + 0.04, ez);
      const rad = Math.max(0.4, Math.min(8.0, Number(ent.radius ?? 3.0) || 3.0));
      const isDragon = !!(ent.is_dragon_breath || String(ent.potion_effect || ent.potion || '').toLowerCase().includes('dragon'));
      const cloudHex = isDragon
        ? 0xd946ef
        : resolvePotionColorHex(ent.color ?? ent.potion_effect ?? ent.potion ?? ent.effect ?? 'healing', 0xc026d3);
      const ringGeo = new THREE.RingGeometry(rad * 0.25, rad, 24);
      ringGeo.rotateX(-Math.PI / 2);
      ringGeo.userData.disposeGeo = true;
      const ringMat = new THREE.MeshBasicMaterial({
        color: cloudHex,
        transparent: true,
        opacity: isDragon ? 0.52 : 0.42,
        side: THREE.DoubleSide,
        depthWrite: false,
      });
      const ring = new THREE.Mesh(ringGeo, ringMat);
      ring.renderOrder = 3;
      grp.add(ring);
      grp.userData.areaEffectCloud = { ring };
      return grp;
    }

    if (et === 'evoker_fangs') {
      // W19-V10: Evoker Fangs snapping hinged jaws (`entity/illager/evoker_fangs.png`) batched onto entityAtlas!
      grp.position.set(ex, ey, ez);
      grp.rotation.y = -((Number(ent.yaw || 0) * Math.PI) / 180);
      grp.add(this._entityTexBox(
        0.52, 0.48, 0.52,
        ['entity_evoker_fangs_base', 'entity_evoker_fangs_base', 'entity_evoker_fangs_top', 'entity_evoker_fangs_top', 'entity_evoker_fangs_base', 'entity_evoker_fangs_base'],
        0, 0.24, 0,
      ));
      const jawL = new THREE.Group();
      jawL.position.set(-0.20, 0.44, 0);
      jawL.rotation.z = 0.32;
      jawL.add(this._entityTexBox(0.18, 0.54, 0.46, 'entity_evoker_fangs_jaw', 0.08, 0.24, 0, { cutout: true, side: THREE.DoubleSide }));
      const jawR = new THREE.Group();
      jawR.position.set(0.20, 0.44, 0);
      jawR.rotation.z = -0.32;
      jawR.add(this._entityTexBox(0.18, 0.54, 0.46, 'entity_evoker_fangs_jaw', -0.08, 0.24, 0, { cutout: true, side: THREE.DoubleSide }));
      grp.add(jawL, jawR);
      grp.userData.evokerFangs = { jawL, jawR };
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: false, convertSingletons: true });
      return grp;
    }

    if (et === 'xp_orb' || et === 'experience_orb') {
      // W19-V8: Official 1.21.4 `entity/experience_orb.png` glowing orb batched onto entityAtlas!
      grp.position.set(ex, ey + 0.22, ez);
      grp.userData.isDroppedItem = true;
      grp.add(this._entityTexBox(0.30, 0.30, 0.04, 'entity_experience_orb', 0, 0, 0, {
        cutout: true, side: THREE.DoubleSide, emissive: 0x84cc16, emissiveIntensity: 0.72,
      }));
      grp.add(this._entityTexBox(0.04, 0.30, 0.30, 'entity_experience_orb', 0, 0, 0, {
        cutout: true, side: THREE.DoubleSide, emissive: 0x84cc16, emissiveIntensity: 0.72,
      }));
      this._mergeEntityBoxesByMat(grp, { includeSwingLimbs: true, convertSingletons: true });
      return grp;
    }

    grp.position.set(ex, ey + 0.28, ez);
    grp.add(this._entityBox(0.28, 0.28, 0.28, 0x94a3b8, 0, 0, 0));
    return grp;
  }

  _buildItemFrameAssembly(isGlow, hasItem, itemName = 'diamond', rotSteps = 0, opacity = 1.0) {
    const grp = new THREE.Group();
    const fx = isGlow ? { emissive: 0x38bdf8, emissiveIntensity: 0.35 } : {};
    const barTex = 'birch_planks';
    const barFaces = {
      up: { tex: barTex, opts: fx }, down: { tex: barTex, opts: fx },
      north: { tex: barTex, opts: fx }, south: { tex: barTex, opts: fx },
      east: { tex: barTex, opts: fx }, west: { tex: barTex, opts: fx },
    };
    const backTex = isGlow ? 'glow_item_frame_back' : 'item_frame_back';
    // 4-bar recessed birch outer border + leather/map backing merged into 1 mesh!
    grp.add(this._makeMcElementsMerged([
      { from: [2, 13, 7.5], to: [14, 14, 8.5], faces: barFaces },
      { from: [2, 2, 7.5],  to: [14, 3, 8.5],  faces: barFaces },
      { from: [2, 3, 7.5],  to: [3, 13, 8.5],  faces: barFaces },
      { from: [13, 3, 7.5], to: [14, 13, 8.5], faces: barFaces },
      {
        from: [3, 3, 7.5], to: [13, 13, 8.0],
        faces: {
          south: { tex: backTex, uv: [3, 3, 13, 13], opts: fx },
          north: { tex: barTex, uv: [3, 3, 13, 13], opts: fx },
        },
      },
    ], opacity));
    if (hasItem) {
      const rot = (((rotSteps | 0) % 8) + 8) % 8 * (Math.PI / 4);
      const clean = String(itemName || 'diamond').toLowerCase().replace(/^minecraft:/, '');
      const catIt = getCatalogEntry(clean);
      const itemTex = catIt && clean !== 'redstone' && clean !== 'bamboo' && clean !== 'item_frame' && clean !== 'glow_item_frame'
        ? this._catalogSixFaces(clean, clean)[0]
        : `item_${clean}`;
      const itemMat = this._makeStdMat(itemTex, opacity, {
        cutout: true,
        side: THREE.DoubleSide,
        ...fx,
      });
      const itemMesh = new THREE.Mesh(this.geoItemFramePlane, itemMat);
      itemMesh.position.set(0, 0, 0.045);
      itemMesh.rotation.z = -rot;
      grp.add(itemMesh);
    }
    return grp;
  }

  _buildTorchAssembly(lit, isDiode = false, opacity = 1.0) {
    const grp = new THREE.Group();
    const pegFaces = {
      up: { tex: 'torch_wood', uv: [7, 6, 9, 8] },
      down: { tex: 'torch_wood', uv: [7, 14, 9, 16] },
      north: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      south: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      east: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      west: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
    };
    const tipTex = lit ? 'torch_head_on' : 'torch_head_off';
    const tipOpts = {
      emissive: lit ? 0xd91810 : 0x000000,
      emissiveIntensity: lit ? 0.55 : 0,
    };
    const tipFaces = {
      up: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
      down: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
      north: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
      south: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
      east: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
      west: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
    };
    const peg = isDiode
      ? this._makeMcElem([7, 8, 7], [9, 11, 9], pegFaces, opacity, null, { castShadow: false, receiveShadow: true })
      : this._makeMcElem([7, 0, 7], [9, 8, 9], pegFaces, opacity);
    const tip = isDiode
      ? this._makeMcElem([7, 11, 7], [9, 13, 9], tipFaces, opacity, null, { castShadow: false, receiveShadow: false })
      : this._makeMcElem([7, 8, 7], [9, 10, 9], tipFaces, opacity, null, { castShadow: false, receiveShadow: false });
    tip.userData.isTorchTip = true;
    grp.add(peg, tip);
    // Tiny shared soft additive radial glow sprite on lit Redstone Torch tip
    const glow = new THREE.Sprite(this._getTorchGlowMat());
    glow.scale.set(isDiode ? 0.30 : 0.42, isDiode ? 0.30 : 0.42, 1);
    glow.position.set(0, isDiode ? 0.25 : 0.0625, 0);
    glow.visible = lit && opacity > 0.3;
    glow.userData.isTorchGlow = true;
    grp.add(glow);
    return grp;
  }

  _applyAttachPivot(pivot, att, facing = null) {
    pivot.rotation.order = 'YXZ';
    if (att === 'up') {
      pivot.rotation.set(Math.PI, facing ? (FACING_NORTH_YAW[facing] ?? 0) : 0, 0);
    } else if (att === 'north') {
      pivot.rotation.set(Math.PI / 2, 0, 0);
    } else if (att === 'south') {
      pivot.rotation.set(Math.PI / 2, Math.PI, 0);
    } else if (att === 'west') {
      pivot.rotation.set(Math.PI / 2, Math.PI / 2, 0);
    } else if (att === 'east') {
      pivot.rotation.set(Math.PI / 2, -Math.PI / 2, 0);
    } else if (facing) {
      pivot.rotation.set(0, FACING_NORTH_YAW[facing] ?? 0, 0);
    }
  }

  _makeRailMat(b, opacity) {
    const t = b.type;
    const isPow = !!b.powered || b.props?.powered === 'true';
    const rShape = b.props?.shape || b.axis || 'north_south';
    const isCorner = rShape === 'south_east' || rShape === 'south_west' || rShape === 'north_west' || rShape === 'north_east';
    let rTex = t;
    let isRedstoneRail = false;
    if (isCorner && (t === 'rail' && (!b.kind || b.kind === 'normal'))) {
      rTex = 'rail_corner';
    } else if (t === 'rail') {
      isRedstoneRail = b.kind === 'powered' || b.kind === 'detector' || b.kind === 'activator';
      rTex = b.kind === 'powered'
        ? (isPow ? 'powered_rail_on' : 'powered_rail')
        : (b.kind === 'detector' ? (isPow ? 'detector_rail_on' : 'detector_rail') : (b.kind === 'activator' ? (isPow ? 'activator_rail_on' : 'activator_rail') : 'rail'));
    } else {
      isRedstoneRail = t === 'powered_rail' || t === 'detector_rail' || t === 'activator_rail';
      if (isPow && isRedstoneRail) rTex = `${t}_on`;
    }
    return this._makeStdMat(rTex, opacity, {
      cutout: true,
      side: THREE.DoubleSide,
      ...(isPow && isRedstoneRail
        ? { emissive: 0xffffff, emissiveIntensity: 0.95, emissiveMap: `${rTex}_emissive` }
        : {}),
    });
  }

  _wrapWaterlogged(node, b, posLookup, opacity, isFullOpaqueAt) {
    this._usedNeighbor = true;
    const [bx, by, bz] = b.pos;
    const isWaterLikeAt = (x, y, z) => {
      if (!posLookup || x < this.xray.minX || x > this.xray.maxX || y < this.xray.minY || y > this.xray.maxY || z < this.xray.minZ || z > this.xray.maxZ) return false;
      const nb = posLookup.get(posKey(x, y, z));
      if (!nb) return false;
      return nb.type === 'water' || nb.type === 'bubble_column' || nb.waterlogged === true || nb.props?.waterlogged === 'true';
    };
    const aboveWater = isWaterLikeAt(bx, by + 1, bz);
    const y1 = aboveWater ? 15.92 : 13.92;
    const wFaces = {};
    if (!aboveWater && !(isFullOpaqueAt && isFullOpaqueAt(bx, by + 1, bz))) {
      wFaces.up = { tex: 'water' };
    }
    if (!isWaterLikeAt(bx, by - 1, bz) && !(isFullOpaqueAt && isFullOpaqueAt(bx, by - 1, bz))) {
      wFaces.down = { tex: 'water' };
    }
    if (!isWaterLikeAt(bx, by, bz - 1) && !(isFullOpaqueAt && isFullOpaqueAt(bx, by, bz - 1))) {
      wFaces.north = { tex: 'water' };
    }
    if (!isWaterLikeAt(bx, by, bz + 1) && !(isFullOpaqueAt && isFullOpaqueAt(bx, by, bz + 1))) {
      wFaces.south = { tex: 'water' };
    }
    if (!isWaterLikeAt(bx + 1, by, bz) && !(isFullOpaqueAt && isFullOpaqueAt(bx + 1, by, bz))) {
      wFaces.east = { tex: 'water' };
    }
    if (!isWaterLikeAt(bx - 1, by, bz) && !(isFullOpaqueAt && isFullOpaqueAt(bx - 1, by, bz))) {
      wFaces.west = { tex: 'water' };
    }
    if (!Object.keys(wFaces).length) return node;
    // Slightly inset [0.08..15.92] so water never coplanarly Z-fights with trapdoors, slabs, chests, rails, or sensors
    const waterMesh = this._makeMcElem(
      [0.08, 0.08, 0.08],
      [15.92, y1, 15.92],
      wFaces,
      opacity,
      null,
      { castShadow: false, receiveShadow: false },
    );
    waterMesh.renderOrder = 2;
    const outer = new THREE.Group();
    outer.add(node, waterMesh);
    return outer;
  }

  _buildBlockMesh(b, posLookup, isSolidAt, opacity, isFullOpaqueAt = null) {
    const node = this._buildBlockMeshCore(b, posLookup, isSolidAt, opacity, isFullOpaqueAt);
    if (!node) return null;
    const t = b.type;
    if (
      (b.waterlogged === true || b.props?.waterlogged === 'true') &&
      t !== 'water' && t !== 'lava' && t !== 'bubble_column' && t !== 'moving_piston' &&
      !this._isOccluderBlock(b)
    ) {
      return this._wrapWaterlogged(node, b, posLookup, opacity, isFullOpaqueAt);
    }
    return node;
  }

  _buildBlockMeshCore(b, posLookup, isSolidAt, opacity, isFullOpaqueAt = null) {
    const t = b.type;
    const [bx, by, bz] = b.pos;
    const cullFn = opacity >= 0.99 ? isFullOpaqueAt : null;
    const buildAo = (rotY = 0, rotZ = 0, rotX = 0, slotRemap = null) => {
      this._usedNeighbor = true;
      return buildAoCubeGeometry(bx, by, bz, isSolidAt, rotY, rotZ, rotX, cullFn, slotRemap);
    };

    // 0. Technical Block 36 (Moving Piston) — Opaque Gliding Block + Dynamic Connecting Piston Rod + Subtle Wireframe!
    if (t === 'moving_piston') {
      const grp = new THREE.Group();
      const mover = new THREE.Group();
      const dv = DIR_VEC[b.facing || 'east'] || [1, 0, 0];
      const prog = Number(b.progress || 0);
      // Rust sim stores facing = actual travel direction (src -> dst) on both extend and retract
      const offset = prog / 3.0 - 1.0;
      mover.position.set(dv[0] * offset, dv[1] * offset, dv[2] * offset);

      const b36Op = opacity;
      const moved = b.moved;
      let inner = null;
      let rodMesh = null;
      if (moved && moved.type === 'piston_head') {
        // Render gliding piston head plate + dynamic connecting rod bridging continuously to stationary piston base!
        const headGrp = new THREE.Group();
        const isSticky = !!moved.sticky || moved.props?.type === 'sticky';
        const plate = this._makeMcElem(
          [12, 0, 0],
          [16, 16, 16],
          {
            east: { tex: isSticky ? 'sticky_piston_face' : 'piston_face', uv: [0, 0, 16, 16] },
            west: { tex: 'piston_face', uv: [0, 0, 16, 16] },
            up: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
            down: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
            south: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
            north: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 270 },
          },
          b36Op,
        );
        headGrp.add(plate);
        const hf = moved.facing || b.facing || 'east';
        if (hf === 'up') headGrp.rotation.z = Math.PI / 2;
        else if (hf === 'down') headGrp.rotation.z = -Math.PI / 2;
        else headGrp.rotation.y = DIR_YAW[hf] ?? 0;
        inner = headGrp;

        // Authentic wooden piston shaft UV [0, 0, 12, 4] matching piston_head (oriented along travel axis!)
        rodMesh = this._makeMcElem(
          [0, 6, 6],
          [16, 10, 10],
          {
            up: { tex: 'piston_side', uv: [0, 0, 12, 4] },
            down: { tex: 'piston_side', uv: [0, 0, 12, 4] },
            south: { tex: 'piston_side', uv: [0, 0, 12, 4] },
            north: { tex: 'piston_side', uv: [0, 0, 12, 4] },
            west: { tex: 'piston_face', uv: [6, 6, 10, 10] },
            east: { tex: 'piston_face', uv: [6, 6, 10, 10] },
          },
          b36Op,
        );
        const rf = b.facing || 'east';
        if (rf === 'up') rodMesh.rotation.z = Math.PI / 2;
        else if (rf === 'down') rodMesh.rotation.z = -Math.PI / 2;
        else rodMesh.rotation.y = DIR_YAW[rf] ?? 0;
        grp.add(rodMesh);
      } else if (moved && moved.type && moved.type !== 'air' && moved.type !== 'moving_piston') {
        const prevNeighbor = this._usedNeighbor;
        inner = this._buildBlockMesh({ ...moved, pos: b.pos }, posLookup, () => false, b36Op, null);
        this._usedNeighbor = prevNeighbor;
      }
      if (inner) {
        mover.add(inner);
      } else {
        const techMesh = new THREE.Mesh(
          this.geoCube,
          this._makeColorMat(0xf97316, { transparent: true, opacity: Math.min(opacity, 0.32), roughness: 0.55, depthWrite: false }),
        );
        mover.add(techMesh);
      }
      const wire = new THREE.LineSegments(this.geoCausalRingEdges, this._b36WireMat);
      mover.add(wire);
      grp.add(mover);
      grp.userData.b36Mover = mover;
      grp.userData.b36Dv = dv;
      grp.userData.b36PrevOffset = offset;
      grp.userData.b36CurOffset = offset;
      if (rodMesh) {
        grp.userData.b36Rod = rodMesh;
        this._updateB36Rod(grp.userData, offset);
      }
      return grp;
    }

    // 1. Pixel-Art Redstone Dust (1-draw-call cached merged geometry + Java 1.16+ Dot Mode!)
    if (t === 'dust') {
      this._usedNeighbor = true;
      const power = b.power | 0;
      const dirs = [
        { name: 'east',  dx: 1,  dz: 0,  opp: 1 },
        { name: 'west',  dx: -1, dz: 0,  opp: 0 },
        { name: 'south', dx: 0,  dz: 1,  opp: 3 },
        { name: 'north', dx: 0,  dz: -1, opp: 2 },
      ];
      const aboveOpaque = isSolidAt(bx, by + 1, bz);
      const canDustClimb = (nb) => {
        if (!nb) return false;
        if (
          nb.type === 'glass' || nb.type === 'tinted_glass' || nb.type.includes('stained_glass') ||
          nb.type === 'glowstone' || nb.type === 'sea_lantern' || nb.type === 'top_slab'
        ) return true;
        const ncat = getCatalogEntry(nb.type);
        return ncat?.shape === 'slab' && (nb.props?.type === 'top' || nb.props?.type === 'double');
      };
      const connectsToNeighbor = (same, d) => {
        if (!same) return false;
        const st = same.type;
        if (DUST_CONNECTORS.has(st)) return true;
        if (st === 'container' && (same.kind === 'trapped_chest' || same.kind === 'lectern')) return true;
        if (st === 'rail' && same.kind === 'detector') return true;
        if (st === 'repeater') {
          const rf = same.facing || same.props?.facing || 'east';
          return d.dx !== 0 ? (rf === 'east' || rf === 'west') : (rf === 'north' || rf === 'south');
        }
        if (st === 'observer') {
          const of = same.facing || same.props?.facing || 'west';
          const ov = DIR_VEC[of];
          return !!ov && ov[0] === d.dx && ov[2] === d.dz;
        }
        return false;
      };

      const active = [false, false, false, false];
      const climbs = [false, false, false, false];
      let connected = 0;

      for (let i = 0; i < 4; i++) {
        const d = dirs[i];
        const nx = bx + d.dx, nz = bz + d.dz;
        const same = posLookup.get(posKey(nx, by, nz));
        const up = !aboveOpaque ? posLookup.get(posKey(nx, by + 1, nz)) : null;
        const down = !isSolidAt(nx, by, nz) ? posLookup.get(posKey(nx, by - 1, nz)) : null;

        const connSame = connectsToNeighbor(same, d);
        const connUp = !!(up && up.type === 'dust' && (isSolidAt(nx, by, nz) || canDustClimb(same)));
        const connDown = !!(down && down.type === 'dust');

        if (connSame || connUp || connDown) {
          active[i] = true;
          climbs[i] = connUp;
          connected++;
        }
      }

      // Vanilla Java: 1-connection dust extends straight across to opposite side
      if (connected === 1) {
        for (let i = 0; i < 4; i++) {
          if (active[i]) {
            active[dirs[i].opp] = true;
            break;
          }
        }
      }

      // Java 1.16+ Dot Mode: when b.dot === true or all 4 explicit directions are 'none', render ONLY center dot!
      const explicitNone = !!(
        b.props &&
        b.props.north === 'none' &&
        b.props.south === 'none' &&
        b.props.east === 'none' &&
        b.props.west === 'none'
      );
      const isDotMode = b.dot === true || explicitNone;

      const isStraightEW = active[0] && active[1] && !active[2] && !active[3];
      const isStraightNS = active[2] && active[3] && !active[0] && !active[1];
      const showDot = !isStraightEW && !isStraightNS;
      let armMask = 0;
      let climbMask = 0;
      for (let i = 0; i < 4; i++) {
        if ((connected === 0 && !isDotMode) || active[i]) {
          armMask |= (1 << i);
          if (climbs[i]) climbMask |= (1 << i);
        }
      }

      const geo = this._getDustMergedGeo(showDot, armMask, climbMask);
      const mat = this._getDustSheetMat(power, opacity);
      const mesh = new THREE.Mesh(geo, mat);
      mesh.receiveShadow = true;
      mesh.userData.isMergedDust = true;
      return mesh;
    }

    // 2. Redstone Torch (Standing or Wall-Mounted)
    if (t === 'torch') {
      const grp = new THREE.Group();
      const lit = b.lit !== false;
      const torch = this._buildTorchAssembly(lit, false, opacity);
      const att = b.attached || 'down';
      if (att !== 'down' && att !== 'up') {
        const v = DIR_VEC[att] || [-1, 0, 0];
        torch.position.set(v[0] * 0.28, 0.16, v[2] * 0.28);
        torch.rotation.z = v[0] * 0.3927;
        torch.rotation.x = -v[2] * 0.3927;
      }
      grp.add(torch);
      return grp;
    }

    // 3. Repeater (<= 4 draw calls: 1 atlas static base+pegs+lock, 1 top face, 1 merged torch tips, optional glow)
    if (t === 'repeater') {
      const grp = new THREE.Group();
      const lit = !!b.powered;
      const delay = Math.max(1, Math.min(4, b.delay || 1));
      const locked = !!b.locked;
      const topTex = lit ? 'repeater_top_on' : 'repeater_top_off';
      const pegFaces = {
        up: { tex: 'torch_wood', uv: [7, 6, 9, 8] },
        down: { tex: 'torch_wood', uv: [7, 14, 9, 16] },
        north: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
        south: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
        east: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
        west: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      };
      const rearPx = 9 - (delay - 1) * 2; // center pixel: delay=1 -> 9 (0.0625), 2 -> 7, 3 -> 5, 4 -> 3
      const staticElems = [
        {
          from: [0, 0, 0], to: [16, 2, 16],
          faces: {
            down: { tex: 'diode_side', uv: [0, 0, 16, 16] },
            north: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            south: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            east: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            west: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          },
        },
        // Front torch peg at x=0.3125 -> [12..14], y=2..5, z=7..9
        { from: [12, 2, 7], to: [14, 5, 9], faces: pegFaces },
      ];
      if (locked) {
        const bdFaces = {
          up: { tex: 'bedrock' }, down: { tex: 'bedrock' },
          north: { tex: 'bedrock' }, south: { tex: 'bedrock' },
          east: { tex: 'bedrock' }, west: { tex: 'bedrock' },
        };
        staticElems.push({ from: [rearPx - 1, 2, 2], to: [rearPx + 1, 4, 14], faces: bdFaces });
      } else {
        staticElems.push({ from: [rearPx - 1, 2, 7], to: [rearPx + 1, 5, 9], faces: pegFaces });
      }
      const atlasGeo = this._buildAtlasMcElemsGeo(`rep_static|${delay}|${locked ? 1 : 0}`, staticElems);
      if (atlasGeo) {
        const sm = new THREE.Mesh(atlasGeo, this._makeAtlasMat(1, opacity));
        sm.castShadow = opacity > 0.4;
        sm.receiveShadow = true;
        grp.add(sm);
      } else {
        grp.add(this._makeMcElementsMerged(staticElems, opacity));
      }

      const topMesh = this._makeMcElem([0, 0, 0], [16, 2, 16], {
        up: { tex: topTex, uv: [0, 0, 16, 16] },
      }, opacity, null, { castShadow: false, receiveShadow: true });
      grp.add(topMesh);

      const tipTex = lit ? 'torch_head_on' : 'torch_head_off';
      const tipOpts = { emissive: lit ? 0xd91810 : 0x000000, emissiveIntensity: lit ? 0.55 : 0 };
      const tipFaces = {
        up: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
        down: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
        north: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
        south: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
        east: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
        west: { tex: tipTex, uv: [7, 6, 9, 8], opts: tipOpts },
      };
      const tipElems = [{ from: [12, 5, 7], to: [14, 7, 9], faces: tipFaces }];
      if (!locked) tipElems.push({ from: [rearPx - 1, 5, 7], to: [rearPx + 1, 7, 9], faces: tipFaces });
      const tipMesh = this._makeMcElementsMerged(tipElems, opacity, { castShadow: false, receiveShadow: false });
      tipMesh.userData.isTorchTip = true;
      grp.add(tipMesh);

      const glowGrp = new THREE.Group();
      glowGrp.visible = lit && opacity > 0.3;
      const g1 = new THREE.Sprite(this._getTorchGlowMat());
      g1.scale.set(0.30, 0.30, 1);
      g1.position.set(0.3125, -0.125, 0);
      glowGrp.add(g1);
      if (!locked) {
        const g2 = new THREE.Sprite(this._getTorchGlowMat());
        g2.scale.set(0.30, 0.30, 1);
        g2.position.set(0.0625 - (delay - 1) * 0.125, -0.125, 0);
        glowGrp.add(g2);
      }
      grp.add(glowGrp);
      grp.userData.diodeTopMesh = topMesh;
      grp.userData.diodeTipMesh = tipMesh;
      grp.userData.diodeGlowGroup = glowGrp;

      grp.rotation.y = DIR_YAW[b.facing || 'east'] ?? 0;
      return grp;
    }

    // 4. Comparator (3 draws unlit / 4 draws lit: 1 atlas static base+pegs+stub, 1 top face, 1 merged rear tips, optional front tip/glow)
    if (t === 'comparator') {
      const grp = new THREE.Group();
      const outLit = (b.output | 0) > 0;
      const subLit = b.mode === 'subtract';
      const topTex = outLit ? 'comparator_top_on' : 'comparator_top_off';
      const pegFaces = {
        up: { tex: 'torch_wood', uv: [7, 6, 9, 8] },
        down: { tex: 'torch_wood', uv: [7, 14, 9, 16] },
        north: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
        south: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
        east: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
        west: { tex: 'torch_wood', uv: [7, 8, 9, 16] },
      };
      const staticElems = [
        {
          from: [0, 0, 0], to: [16, 2, 16],
          faces: {
            down: { tex: 'diode_side', uv: [0, 0, 16, 16] },
            north: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            south: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            east: { tex: 'diode_side', uv: [0, 14, 16, 16] },
            west: { tex: 'diode_side', uv: [0, 14, 16, 16] },
          },
        },
        // 2 rear torch pegs at x=-0.25 -> [3..5], z=-0.1875/+0.1875 -> [4..6] and [10..12]
        { from: [3, 2, 4],  to: [5, 5, 6],  faces: pegFaces },
        { from: [3, 2, 10], to: [5, 5, 12], faces: pegFaces },
      ];
      if (subLit) {
        staticElems.push({ from: [12, 2, 7], to: [14, 5, 9], faces: pegFaces });
      } else {
        const stubFaces = {
          up: { tex: 'torch_head_off', uv: [7, 6, 9, 8] },
          down: { tex: 'torch_head_off', uv: [7, 6, 9, 8] },
          north: { tex: 'torch_head_off', uv: [7, 6, 9, 8] },
          south: { tex: 'torch_head_off', uv: [7, 6, 9, 8] },
          east: { tex: 'torch_head_off', uv: [7, 6, 9, 8] },
          west: { tex: 'torch_head_off', uv: [7, 6, 9, 8] },
        };
        staticElems.push({ from: [12, 2, 7], to: [14, 4, 9], faces: stubFaces });
      }
      const atlasGeo = this._buildAtlasMcElemsGeo(`cmp_static|${subLit ? 1 : 0}`, staticElems);
      if (atlasGeo) {
        const sm = new THREE.Mesh(atlasGeo, this._makeAtlasMat(1, opacity));
        sm.castShadow = opacity > 0.4;
        sm.receiveShadow = true;
        grp.add(sm);
      } else {
        grp.add(this._makeMcElementsMerged(staticElems, opacity));
      }

      const topMesh = this._makeMcElem([0, 0, 0], [16, 2, 16], {
        up: { tex: topTex, uv: [0, 0, 16, 16] },
      }, opacity, null, { castShadow: false, receiveShadow: true });
      grp.add(topMesh);

      const rearTipTex = outLit ? 'torch_head_on' : 'torch_head_off';
      const rearTipOpts = { emissive: outLit ? 0xd91810 : 0x000000, emissiveIntensity: outLit ? 0.55 : 0 };
      const rearTipFaces = {
        up: { tex: rearTipTex, uv: [7, 6, 9, 8], opts: rearTipOpts },
        down: { tex: rearTipTex, uv: [7, 6, 9, 8], opts: rearTipOpts },
        north: { tex: rearTipTex, uv: [7, 6, 9, 8], opts: rearTipOpts },
        south: { tex: rearTipTex, uv: [7, 6, 9, 8], opts: rearTipOpts },
        east: { tex: rearTipTex, uv: [7, 6, 9, 8], opts: rearTipOpts },
        west: { tex: rearTipTex, uv: [7, 6, 9, 8], opts: rearTipOpts },
      };
      const rearTipMesh = this._makeMcElementsMerged([
        { from: [3, 5, 4],  to: [5, 7, 6],  faces: rearTipFaces },
        { from: [3, 5, 10], to: [5, 7, 12], faces: rearTipFaces },
      ], opacity, { castShadow: false, receiveShadow: false });
      rearTipMesh.userData.isComparatorRear = true;
      rearTipMesh.userData.isTorchTip = true;
      grp.add(rearTipMesh);

      const rearGlowGrp = new THREE.Group();
      rearGlowGrp.visible = outLit && opacity > 0.3;
      for (const zOff of [-0.1875, 0.1875]) {
        const rg = new THREE.Sprite(this._getTorchGlowMat());
        rg.scale.set(0.30, 0.30, 1);
        rg.position.set(-0.25, -0.125, zOff);
        rearGlowGrp.add(rg);
      }
      grp.add(rearGlowGrp);

      if (subLit) {
        const subTipOpts = { emissive: 0xd91810, emissiveIntensity: 0.55 };
        const subTipFaces = {
          up: { tex: 'torch_head_on', uv: [7, 6, 9, 8], opts: subTipOpts },
          down: { tex: 'torch_head_on', uv: [7, 6, 9, 8], opts: subTipOpts },
          north: { tex: 'torch_head_on', uv: [7, 6, 9, 8], opts: subTipOpts },
          south: { tex: 'torch_head_on', uv: [7, 6, 9, 8], opts: subTipOpts },
          east: { tex: 'torch_head_on', uv: [7, 6, 9, 8], opts: subTipOpts },
          west: { tex: 'torch_head_on', uv: [7, 6, 9, 8], opts: subTipOpts },
        };
        grp.add(this._makeMcElem([12, 5, 7], [14, 7, 9], subTipFaces, opacity, null, { castShadow: false, receiveShadow: false }));
        if (opacity > 0.3) {
          const fg = new THREE.Sprite(this._getTorchGlowMat());
          fg.scale.set(0.30, 0.30, 1);
          fg.position.set(0.3125, -0.125, 0);
          grp.add(fg);
        }
      }

      grp.userData.diodeTopMesh = topMesh;
      grp.userData.diodeTipMesh = rearTipMesh;
      grp.userData.diodeGlowGroup = rearGlowGrp;
      grp.rotation.y = DIR_YAW[b.facing || 'east'] ?? 0;
      return grp;
    }

    // 5. Lever (Floor, Ceiling, Wall — pixel-exact _makeMcElem cobblestone base + in-place rotatable handle pivot!)
    if (t === 'lever') {
      const grp = new THREE.Group();
      const pivot = new THREE.Group();
      const cobbleFaces = {
        up: { tex: 'cobblestone' }, down: { tex: 'cobblestone' },
        north: { tex: 'cobblestone' }, south: { tex: 'cobblestone' },
        east: { tex: 'cobblestone' }, west: { tex: 'cobblestone' },
      };
      const stickFaces = {
        up: { tex: 'torch_wood' }, down: { tex: 'torch_wood' },
        north: { tex: 'torch_wood' }, south: { tex: 'torch_wood' },
        east: { tex: 'torch_wood' }, west: { tex: 'torch_wood' },
      };
      pivot.add(this._makeMcElem([5, 0, 4], [11, 3, 12], cobbleFaces, opacity));
      const handlePivot = new THREE.Group();
      handlePivot.position.set(0, -0.375, 0);
      const stickMesh = this._makeMcElem([7, 7, 7], [9, 17, 9], stickFaces, opacity);
      stickMesh.position.set(0, 0, 0);
      handlePivot.add(stickMesh);
      handlePivot.rotation.x = (b.powered || b.props?.powered === 'true') ? Math.PI / 4 : -Math.PI / 4;
      pivot.add(handlePivot);

      const opp = { north: 'south', south: 'north', east: 'west', west: 'east' };
      const att = b.attached || (b.props?.face === 'ceiling' ? 'up' : (b.props?.face === 'wall' ? (opp[b.props?.facing] || 'north') : 'down'));
      this._applyAttachPivot(pivot, att, b.props?.facing || null);
      grp.add(pivot);
      grp.userData.leverHandlePivot = handlePivot;
      return grp;
    }

    // 6. Button (pixel-exact _makeMcElem with in-place press scaling!)
    if (t === 'button') {
      const grp = new THREE.Group();
      const bTex = b.wood ? 'oak_planks' : 'stone';
      const btnPivot = new THREE.Group();
      btnPivot.position.set(0, -0.5, 0);
      const mesh = this._makeMcElem([5, 8, 6], [11, 10, 10], {
        up: { tex: bTex }, down: { tex: bTex },
        north: { tex: bTex }, south: { tex: bTex },
        east: { tex: bTex }, west: { tex: bTex },
      }, opacity);
      btnPivot.add(mesh);
      btnPivot.scale.y = (b.powered || b.props?.powered === 'true') ? 0.5 : 1.0;
      const pivot = new THREE.Group();
      pivot.add(btnPivot);
      const opp = { north: 'south', south: 'north', east: 'west', west: 'east' };
      const att = b.attached || (b.props?.face === 'ceiling' ? 'up' : (b.props?.face === 'wall' ? (opp[b.props?.facing] || 'north') : 'down'));
      this._applyAttachPivot(pivot, att, b.props?.facing || null);
      grp.add(pivot);
      grp.userData.buttonMesh = btnPivot;
      return grp;
    }

    // 7. Tapered Iron Hopper (Merged 7 Mojang boxes -> 1 multi-group mesh, 3 draw calls max!)
    if (t === 'hopper') {
      const grp = new THREE.Group();
      const hSide = 'hopper';
      const hTop = 'hopper_top';
      const hIn = 'hopper_inside';
      const rimFaces = {
        up: { tex: hTop }, down: { tex: hSide },
        north: { tex: hSide }, south: { tex: hSide },
        east: { tex: hSide }, west: { tex: hSide },
      };
      const f = b.facing || b.props?.facing || 'down';
      let spFrom = [6, 0, 6], spTo = [10, 4, 10];
      const spFaces = {
        up: { tex: hSide }, down: { tex: hSide },
        north: { tex: hSide }, south: { tex: hSide },
        east: { tex: hSide }, west: { tex: hSide },
      };
      if (f === 'east') { spFrom = [12, 4, 6]; spTo = [16, 8, 10]; delete spFaces.west; }
      else if (f === 'west') { spFrom = [0, 4, 6]; spTo = [4, 8, 10]; delete spFaces.east; }
      else if (f === 'south') { spFrom = [6, 4, 12]; spTo = [10, 8, 16]; delete spFaces.north; }
      else if (f === 'north') { spFrom = [6, 4, 0]; spTo = [10, 8, 4]; delete spFaces.south; }
      else { delete spFaces.up; }
      grp.add(this._makeMcElementsMerged([
        { from: [2, 10, 2], to: [14, 11, 14], faces: { up: { tex: hIn, uv: [2, 2, 14, 14] }, down: { tex: hSide } } },
        { from: [0, 10, 0], to: [16, 16, 2], faces: rimFaces },
        { from: [0, 10, 14], to: [16, 16, 16], faces: rimFaces },
        { from: [0, 10, 2], to: [2, 16, 14], faces: rimFaces },
        { from: [14, 10, 2], to: [16, 16, 14], faces: rimFaces },
        { from: [4, 4, 4], to: [12, 10, 12], faces: { down: { tex: hSide }, north: { tex: hSide }, south: { tex: hSide }, east: { tex: hSide }, west: { tex: hSide } } },
        { from: spFrom, to: spTo, faces: spFaces },
      ], opacity));

      const ring = new THREE.LineSegments(this.geoHopperLockEdges, this._hopperLockMat);
      ring.position.y = 0.3125;
      ring.visible = !!b.locked;
      grp.add(ring);
      grp.userData.hopperLockRing = ring;
      return grp;
    }

    // 8. Piston & Sticky Piston (Retracted full cube OR Extended 12px recessed cobblestone base with inner cavity!)
    if (t === 'piston' || t === 'sticky_piston') {
      const f = b.facing || b.props?.facing || 'east';
      const isExt = !!b.extended || b.props?.extended === 'true';
      const rotY = (f === 'up' || f === 'down') ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);

      if (isExt) {
        // Exact vanilla piston_extended.json merged into 1 Mesh (12px cobble+iron body + 4px rod stub)
        const extElems = [
          {
            from: [0, 0, 0], to: [12, 16, 16],
            faces: {
              east: { tex: 'piston_inner', uv: [0, 0, 16, 16] },
              west: { tex: 'piston_back', uv: [0, 0, 16, 16] },
              up: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
              down: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
              south: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 90 },
              north: { tex: 'piston_side', uv: [0, 4, 16, 16], rot: 270 },
            },
          },
          {
            from: [12, 6, 6], to: [16, 10, 10],
            faces: {
              up: { tex: 'piston_side', uv: [0, 0, 4, 4] },
              down: { tex: 'piston_side', uv: [0, 0, 4, 4] },
              south: { tex: 'piston_side', uv: [0, 0, 4, 4] },
              north: { tex: 'piston_side', uv: [0, 0, 4, 4] },
            },
          },
        ];
        const extAtlasGeo = this._buildAtlasMcElemsGeo('piston_extended_base', extElems);
        const mesh = extAtlasGeo
          ? new THREE.Mesh(extAtlasGeo, this._makeAtlasMat(1, opacity))
          : this._makeMcElementsMerged(extElems, opacity);
        mesh.castShadow = opacity > 0.4;
        mesh.receiveShadow = true;
        mesh.rotation.y = rotY;
        mesh.rotation.z = rotZ;
        return mesh;
      }

      const sideMat = this._makeStdMat('piston_side_x', opacity, { vertexColors: true });
      const sideFlipMat = this._makeStdMat('piston_side_x_flip', opacity, { vertexColors: true });
      const backMat = this._makeStdMat('piston_back', opacity, { vertexColors: true });
      const faceTex = t === 'sticky_piston' ? 'sticky_piston_face' : 'piston_face';
      const faceMat = this._makeStdMat(faceTex, opacity, { vertexColors: true });
      const mesh = this._makeAoCubeMesh([faceMat, backMat, sideMat, sideMat, sideMat, sideFlipMat], bx, by, bz, isSolidAt, rotY, rotZ, 0, cullFn);
      if (!mesh) return null;
      mesh.rotation.y = rotY;
      mesh.rotation.z = rotZ;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      return mesh;
    }

    // 9. Piston Head (1-Draw Chunk Atlas Mesh + exact vanilla short=true rod trim!)
    if (t === 'piston_head') {
      const isSticky = !!b.sticky || b.props?.type === 'sticky';
      const isShort = !!b.short || b.props?.short === 'true';
      const rodX0 = isShort ? 4 : 0;
      const rodUvLen = isShort ? 8 : 12;
      const headElems = [
        {
          from: [12, 0, 0], to: [16, 16, 16],
          faces: {
            east: { tex: isSticky ? 'sticky_piston_face' : 'piston_face', uv: [0, 0, 16, 16] },
            west: { tex: 'piston_face', uv: [0, 0, 16, 16] },
            up: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
            down: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
            south: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 90 },
            north: { tex: 'piston_side', uv: [0, 0, 16, 4], rot: 270 },
          },
        },
        {
          from: [rodX0, 6, 6], to: [12, 10, 10],
          faces: {
            up: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
            down: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
            south: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
            north: { tex: 'piston_side', uv: [0, 0, rodUvLen, 4] },
            west: { tex: 'piston_face', uv: [6, 6, 10, 10] },
          },
        },
      ];
      const headAtlasGeo = this._buildAtlasMcElemsGeo(`piston_head|${isSticky ? 1 : 0}|${isShort ? 1 : 0}`, headElems);
      const mesh = headAtlasGeo
        ? new THREE.Mesh(headAtlasGeo, this._makeAtlasMat(1, opacity))
        : this._makeMcElementsMerged(headElems, opacity);
      mesh.castShadow = opacity > 0.4;
      mesh.receiveShadow = true;
      const f = b.facing || b.props?.facing || 'east';
      if (f === 'up') mesh.rotation.z = Math.PI / 2;
      else if (f === 'down') mesh.rotation.z = -Math.PI / 2;
      else mesh.rotation.y = DIR_YAW[f] ?? 0;
      return mesh;
    }

    // 10. Observer (AO Cube + Deduped Material Slots + Oriented Grumpy Face)
    if (t === 'observer') {
      const f = b.facing || 'west';
      const isVert = f === 'up' || f === 'down';
      const rotX = f === 'up' ? -Math.PI / 2 : (f === 'down' ? Math.PI / 2 : 0);
      const rotY = isVert ? -Math.PI / 2 : (DIR_YAW[f] ?? 0);
      const faceMat = this._makeStdMat('observer_face', opacity, { vertexColors: true });
      const backMat = this._makeStdMat(b.powered ? 'observer_back_on' : 'observer_back_off', opacity, {
        emissive: b.powered ? 0xff2218 : 0,
        emissiveIntensity: b.powered ? 0.45 : 0,
        vertexColors: true,
      });
      const topMat = this._makeStdMat('observer_top', opacity, { vertexColors: true });
      const sideMat = this._makeStdMat('observer_side', opacity, { vertexColors: true });
      const mesh = this._makeAoCubeMesh([faceMat, backMat, topMat, topMat, sideMat, sideMat], bx, by, bz, isSolidAt, rotY, 0, rotX, cullFn);
      if (!mesh) return null;
      mesh.rotation.set(rotX, rotY, 0);
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      return mesh;
    }

    // 11. Dropper & Dispenser (Exact vanilla horizontal + vertical front/side/top faces!)
    if (t === 'dropper' || t === 'dispenser') {
      const f = b.facing || 'east';
      const isVert = f === 'up' || f === 'down';
      const rotY = isVert ? 0 : (DIR_YAW[f] ?? 0);
      const rotZ = f === 'up' ? Math.PI / 2 : (f === 'down' ? -Math.PI / 2 : 0);
      const frontMat = this._makeStdMat(isVert ? `${t}_vertical` : t, opacity, { vertexColors: true });
      const topMat = this._makeStdMat('furnace_top', opacity, { vertexColors: true });
      const sideMat = isVert ? topMat : this._makeStdMat('furnace_side', opacity, { vertexColors: true });
      const geo = buildAo(rotY, rotZ);
      if (!geo) return null;
      const mesh = new THREE.Mesh(geo, [frontMat, sideMat, topMat, topMat, sideMat, sideMat]);
      mesh.rotation.y = rotY;
      mesh.rotation.z = rotZ;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      return mesh;
    }

    // 12. Top Slab
    if (t === 'top_slab') {
      return this._makeMcElem([0, 8, 0], [16, 16, 16], {
        up:    { tex: 'smooth_stone' },
        down:  { tex: 'smooth_stone' },
        north: { tex: 'smooth_stone' },
        south: { tex: 'smooth_stone' },
        east:  { tex: 'smooth_stone' },
        west:  { tex: 'smooth_stone' },
      }, opacity);
    }

    // 13. Redstone Lamp & Copper Bulb
    if (t === 'lamp') {
      const lit = !!b.lit;
      const geo = buildAo(0, 0, 0, SINGLE_MAT_SLOT);
      if (!geo) return null;
      const mat = this._makeStdMat(lit ? 'lamp_on' : 'lamp_off', opacity, {
        emissive: lit ? 0xffb347 : 0,
        emissiveIntensity: lit ? 0.48 : 0,
        vertexColors: true,
      });
      const m = new THREE.Mesh(geo, mat);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }
    if (isCopperBulbType(t)) {
      const lit = !!b.lit || b.props?.lit === 'true';
      const texKey = resolveCopperBulbTex(b);
      const geo = buildAo(0, 0, 0, SINGLE_MAT_SLOT);
      if (!geo) return null;
      const mat = this._makeStdMat(texKey, opacity, {
        emissive: lit ? 0xff9e33 : 0,
        emissiveIntensity: lit ? 0.52 : 0,
        vertexColors: true,
      });
      const m = new THREE.Mesh(geo, mat);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }

    // 14. Containers (Lectern, Barrel, Chest/EnderChest, Shulker Boxes, Crafter, Furnace/Smoker, Composter, Cauldron!)
    // Note: Rust/WASM serializes Block::Container with type === kind (e.g. 'lectern', 'shulker_box', 'barrel', ...),
    // while client/NBT inputs may use type === 'container' with kind set. Handle BOTH seamlessly!
    const isShulkerType = t === 'shulker_box' || t.endsWith('_shulker_box') || (t === 'container' && b.kind === 'shulker_box');
    const isShelfType = t === 'shelf' || t.endsWith('_shelf') || (t === 'container' && b.kind === 'shelf');
    const isContainerBlock = t === 'container' || CONTAINER_KINDS.has(t) || isShulkerType || isShelfType;
    if (isContainerBlock) {
      const ck = t === 'container' ? (b.kind || 'barrel') : t;
      const props = b.props || {};
      const facing = b.facing || props.facing;

      // 14a. Pixel-Exact Vanilla 1.21.4 3D Lectern (merged plinth + pillar + slanted -22.5 deg desk + open book!)
      if (ck === 'lectern') {
        const grp = new THREE.Group();
        const deskRot = { angle: -22.5, axis: 'x', origin: [8, 8, 8] };
        grp.add(this._makeMcElementsMerged([
          {
            from: [0, 0, 0], to: [16, 2, 16],
            faces: {
              north: { tex: 'lectern_base', uv: [0, 14, 16, 16] },
              east:  { tex: 'lectern_base', uv: [0, 6, 16, 8] },
              south: { tex: 'lectern_base', uv: [0, 6, 16, 8] },
              west:  { tex: 'lectern_base', uv: [0, 6, 16, 8] },
              up:    { tex: 'lectern_base', uv: [0, 0, 16, 16], rot: 180 },
              down:  { tex: 'oak_planks', uv: [0, 0, 16, 16] },
            },
          },
          {
            from: [4, 2, 4], to: [12, 14, 12],
            faces: {
              north: { tex: 'lectern_front', uv: [0, 0, 8, 12] },
              south: { tex: 'lectern_front', uv: [8, 4, 16, 16] },
              east:  { tex: 'lectern_sides', uv: [2, 8, 14, 16], rot: 90 },
              west:  { tex: 'lectern_sides', uv: [2, 8, 14, 16], rot: 90 },
            },
          },
          {
            from: [0.05, 12, 3], to: [15.95, 16, 16], elemRot: deskRot,
            faces: {
              north: { tex: 'lectern_sides', uv: [0, 0, 16, 4] },
              east:  { tex: 'lectern_sides', uv: [0, 4, 13, 8] },
              south: { tex: 'lectern_sides', uv: [0, 4, 16, 8] },
              west:  { tex: 'lectern_sides', uv: [0, 4, 13, 8] },
              up:    { tex: 'lectern_top', uv: [0, 1, 16, 14], rot: 180 },
              down:  { tex: 'oak_planks', uv: [0, 0, 16, 13] },
            },
          },
        ], opacity));
        // Open leather & lined parchment book on the slanted desk (only shown when has_book or signal > 0; merged + patchable in-place!)
        const hasBook = props.has_book === 'true' || props.has_book === true || !!b.has_book || (b.signal | 0) > 0;
        const coverFaces = {
          up: { tex: 'lectern_book_cover' }, down: { tex: 'lectern_book_cover' },
          north: { tex: 'lectern_book_cover' }, south: { tex: 'lectern_book_cover' },
          east: { tex: 'lectern_book_cover' }, west: { tex: 'lectern_book_cover' },
        };
        const pageFaces = {
          up: { tex: 'lectern_book_page' }, down: { tex: 'lectern_book_page' },
          north: { tex: 'lectern_book_page' }, south: { tex: 'lectern_book_page' },
          east: { tex: 'lectern_book_page' }, west: { tex: 'lectern_book_page' },
        };
        const bookMesh = this._makeMcElementsMerged([
          { from: [2.6, 16.0, 5.6], to: [13.4, 16.6, 13.2], elemRot: deskRot, faces: coverFaces },
          { from: [3.1, 16.6, 6.1], to: [7.8, 17.3, 12.7],  elemRot: deskRot, faces: pageFaces },
          { from: [8.2, 16.6, 6.1], to: [12.9, 17.3, 12.7], elemRot: deskRot, faces: pageFaces },
          { from: [7.6, 16.3, 5.6], to: [8.4, 17.1, 13.2],  elemRot: deskRot, faces: coverFaces },
        ], opacity);
        bookMesh.visible = hasBook;
        grp.add(bookMesh);
        grp.userData.lecternBook = bookMesh;
        // Default to facing south (toward viewer) when engine Block::Container omits facing; honor explicit facing!
        grp.rotation.y = FACING_NORTH_YAW[facing || 'south'] ?? Math.PI;
        return grp;
      }

      // 14b. Authentic Single & Seamless Double 3D Chest / Trapped Chest / Ender Chest / Copper Chest!
      if (ck === 'chest' || ck === 'trapped_chest' || ck === 'ender_chest' || ck === 'copper_chest') {
        const grp = new THREE.Group();
        const cf = facing || 'south';
        const effectiveCk = (ck === 'chest' && getMcId(b) === 'trapped_chest') ? 'trapped_chest' : ck;
        const pfx = effectiveCk === 'ender_chest' ? 'ender_chest' : (effectiveCk === 'trapped_chest' ? 'trapped_chest' : (effectiveCk === 'copper_chest' ? 'copper_chest' : 'chest'));
        let chestType = props.type || 'single';
        if (effectiveCk !== 'ender_chest' && chestType === 'single' && posLookup) {
          this._usedNeighbor = true;
          // Local +X (CW from facing) -> 'left' extends to x=16; local -X (CCW) -> 'right' extends to x=0
          const cwMap = { north: [1, 0], south: [-1, 0], east: [0, 1], west: [0, -1] };
          const [cdx, cdz] = cwMap[cf] || [-1, 0];
          const isMatch = (nx, nz) => {
            const nb = posLookup.get(posKey(nx, by, nz));
            if (!nb) return false;
            const rawNck = nb.type === 'container' ? (nb.kind || 'barrel') : nb.type;
            const nck = (rawNck === 'chest' && getMcId(nb) === 'trapped_chest') ? 'trapped_chest' : rawNck;
            if (nck !== effectiveCk) return false;
            return (nb.facing || nb.props?.facing || 'south') === cf;
          };
          if (isMatch(bx + cdx, bz + cdz)) chestType = 'left';
          else if (isMatch(bx - cdx, bz - cdz)) chestType = 'right';
        }
        const x0 = chestType === 'right' ? 0 : 1;
        const x1 = chestType === 'left' ? 16 : 15;
        // Seamless left/right double chest textures omit the 1px dark border along the center join!
        const isDblLeft = chestType === 'left';
        const isDblRight = chestType === 'right';
        const bodyFaces = {
          north: { tex: isDblLeft ? `${pfx}_front_open_left` : (isDblRight ? `${pfx}_front_open_right` : `${pfx}_front`), uv: [0, 0, 16, 16] },
          south: { tex: isDblLeft ? `${pfx}_side_open_right` : (isDblRight ? `${pfx}_side_open_left` : `${pfx}_side`), uv: [0, 0, 16, 16] },
          east:  { tex: `${pfx}_side`, uv: [0, 0, 16, 16] },
          west:  { tex: `${pfx}_side`, uv: [0, 0, 16, 16] },
          up:    { tex: isDblLeft ? `${pfx}_top_open_right` : (isDblRight ? `${pfx}_top_open_left` : `${pfx}_top`), uv: [0, 0, 16, 16] },
          down:  { tex: isDblLeft ? `${pfx}_bottom_open_right` : (isDblRight ? `${pfx}_bottom_open_left` : `${pfx}_bottom`), uv: [0, 0, 16, 16] },
        };
        if (isDblLeft) delete bodyFaces.east;
        if (isDblRight) delete bodyFaces.west;
        const lx0 = isDblLeft ? 15 : (isDblRight ? 0 : 7);
        const lx1 = isDblLeft ? 16 : (isDblRight ? 1 : 9);
        const latchFaces = {
          north: { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          east:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          west:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          up:    { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
          down:  { tex: `${pfx}_latch`, uv: [0, 0, 16, 16] },
        };
        if (isDblLeft) delete latchFaces.east;
        if (isDblRight) delete latchFaces.west;
        const isOpen = b.open === true || props.open === 'true';
        if (isOpen) {
          // Open Chest: lower basin + dark interior + hinged lid & latch tilted back ~55 deg!
          const darkInner = { up: { tex: 'dark_oak_planks' }, down: { tex: 'dark_oak_planks' }, north: { tex: 'dark_oak_planks' }, south: { tex: 'dark_oak_planks' }, east: { tex: 'dark_oak_planks' }, west: { tex: 'dark_oak_planks' } };
          grp.add(this._makeMcElementsMerged([
            { from: [x0, 0, 1], to: [x1, 9, 15], faces: bodyFaces },
            { from: [x0 + 0.6, 8.6, 1.6], to: [x1 - 0.6, 9.1, 14.4], faces: darkInner },
          ], opacity));
          const lidPivot = new THREE.Group();
          const hz = 15 / 16 - 0.5;
          const hy = 9 / 16 - 0.5;
          lidPivot.position.set(0, hy, hz);
          const lidMesh = this._makeMcElementsMerged([
            { from: [x0, 9, 1], to: [x1, 14, 15], faces: bodyFaces },
            { from: [lx0, 7, 0], to: [lx1, 11, 1], faces: latchFaces },
          ], opacity);
          lidMesh.position.set(0, -hy, -hz);
          lidPivot.add(lidMesh);
          lidPivot.rotation.x = 0.96; // open lid tilted back ~55 deg!
          grp.add(lidPivot);
          grp.rotation.y = FACING_NORTH_YAW[cf] ?? Math.PI;
          return grp;
        }
        const mergedChest = this._makeMcElementsMerged([
          { from: [x0, 0, 1], to: [x1, 14, 15], faces: bodyFaces },
          { from: [lx0, 7, 0], to: [lx1, 11, 1], faces: latchFaces },
        ], opacity);
        mergedChest.rotation.y = FACING_NORTH_YAW[cf] ?? Math.PI;
        return mergedChest;
      }

      // 14b2. Java 1.21.9+ / 26.1 Recessed 3-Bay Wooden Wall Shelf with Real 16x16 Pixel-Art Item Icons!
      if (ck === 'shelf' || ck.endsWith('_shelf')) {
        const grp = new THREE.Group();
        const woodTex = ck.endsWith('_shelf') ? `${ck.slice(0, -'_shelf'.length)}_planks` : 'shelf_side';
        const woodFaces = {
          north: { tex: woodTex }, south: { tex: woodTex },
          east:  { tex: woodTex }, west:  { tex: woodTex },
          up:    { tex: woodTex }, down:  { tex: woodTex },
        };
        // Recessed 3-bay wooden frame: back wall + top/bottom ledges + 4 vertical bay dividers
        grp.add(this._makeMcElementsMerged([
          { from: [0, 0, 13], to: [16, 16, 16], faces: { ...woodFaces, north: { tex: 'shelf_front', uv: [0, 0, 16, 16] } } },
          { from: [0, 14, 8], to: [16, 16, 13], faces: woodFaces },
          { from: [0, 0, 8],  to: [16, 2, 13],  faces: woodFaces },
          { from: [0, 2, 8],  to: [1.2, 14, 13], faces: woodFaces },
          { from: [5.2, 2, 8], to: [6.0, 14, 13], faces: woodFaces },
          { from: [10.0, 2, 8], to: [10.8, 14, 13], faces: woodFaces },
          { from: [14.8, 2, 8], to: [16, 14, 13], faces: woodFaces },
        ], opacity));

        const inv = this._invByPos.get(posKey(bx, by, bz));
        const slotItemMap = new Map();
        if (inv && Array.isArray(inv.slots)) {
          for (let i = 0; i < inv.slots.length; i++) {
            const st = inv.slots[i];
            if (st && st.item && (st.count || 0) > 0) {
              const sIdx = st.slot !== undefined ? Number(st.slot) : i;
              if (sIdx >= 0 && sIdx < 3) slotItemMap.set(sIdx, String(st.item).toLowerCase().replace(/^minecraft:/, ''));
            }
          }
        }
        const sig = Math.max(0, Math.min(7, Number(b.signal ?? 0)));
        const bayX = [-0.30, 0.0, 0.30];
        const fallbackIcons = ['item_diamond', 'item_iron_ingot', 'item_gold_ingot'];
        for (let si = 0; si < 3; si++) {
          const itemName = slotItemMap.get(si);
          const occupied = !!itemName || (((sig >> si) & 1) !== 0);
          if (!occupied) continue;
          let texKey = fallbackIcons[si];
          if (itemName) {
            const catIt = getCatalogEntry(itemName);
            texKey = (catIt && itemName !== 'redstone' && itemName !== 'bamboo' && itemName !== 'item_frame')
              ? this._catalogSixFaces(itemName, itemName)[0]
              : `item_${itemName}`;
          }
          const iconMat = this._makeStdMat(texKey, opacity, { cutout: true, side: THREE.DoubleSide });
          const quad = new THREE.Mesh(this.geoItemFramePlane, iconMat);
          quad.scale.set(0.56, 0.56, 1);
          quad.position.set(bayX[si], 0.0, 0.14);
          quad.rotation.y = Math.PI;
          grp.add(quad);
        }
        grp.rotation.y = FACING_NORTH_YAW[facing || 'south'] ?? Math.PI;
        return grp;
      }

      // 14c. Authentic Entity-Textured Shulker Box (Default + ALL 16 Dye Colors with Lid Seam & Spiral Bottom!)
      if (isShulkerType || ck === 'shulker_box' || ck.endsWith('_shulker_box')) {
        const mcSh = getMcId(b);
        const shId = (mcSh && mcSh.endsWith('_shulker_box')) ? mcSh : ck;
        const pfx = shId === 'shulker_box' ? 'shulker' : `shulker_${shId.slice(0, -'_shulker_box'.length)}`;
        const sf = facing || 'up';
        let rotX = 0, rotY = 0, rotZ = 0;
        if (sf === 'down') rotZ = Math.PI;
        else if (sf === 'east') rotZ = -Math.PI / 2;
        else if (sf === 'west') rotZ = Math.PI / 2;
        else if (sf === 'south') rotX = Math.PI / 2;
        else if (sf === 'north') rotX = -Math.PI / 2;
        if (b.open === true || props.open === 'true') {
          const grp = new THREE.Group();
          const shFaces = {
            east: { tex: `${pfx}_side` }, west: { tex: `${pfx}_side` },
            south: { tex: `${pfx}_side` }, north: { tex: `${pfx}_side` },
            up: { tex: `${pfx}_top` }, down: { tex: `${pfx}_bottom` },
          };
          const baseBox = this._makeMcElem([0, 0, 0], [16, 8, 16], shFaces, opacity);
          const lidBox = this._makeMcElem([0, 8, 0], [16, 16, 16], shFaces, opacity);
          lidBox.position.y = 0.24;
          lidBox.rotation.y = 0.36;
          grp.add(baseBox, lidBox);
          grp.rotation.set(rotX, rotY, rotZ);
          return grp;
        }
        const geo = buildAo(rotY, rotZ, rotX);
        if (!geo) return null;
        const side = this._makeStdMat(`${pfx}_side`, opacity, { vertexColors: true });
        const top = this._makeStdMat(`${pfx}_top`, opacity, { vertexColors: true });
        const bot = this._makeStdMat(`${pfx}_bottom`, opacity, { vertexColors: true });
        const m = new THREE.Mesh(geo, [side, side, top, bot, side, side]);
        m.rotation.set(rotX, rotY, rotZ);
        m.castShadow = true;
        m.receiveShadow = true;
        return m;
      }

      // 14d. Hollow 3D Composter (merged walls + bottom -> 1 mesh + in-place patchable fill plane!)
      if (ck === 'composter') {
        const grp = new THREE.Group();
        const wallFaces = {
          up: { tex: 'composter_top' }, down: { tex: 'composter_bottom' },
          north: { tex: 'composter_side' }, south: { tex: 'composter_side' },
          east: { tex: 'composter_side' }, west: { tex: 'composter_side' },
        };
        grp.add(this._makeMcElementsMerged([
          { from: [0, 0, 0],  to: [16, 16, 2],  faces: wallFaces },
          { from: [0, 0, 14], to: [16, 16, 16], faces: wallFaces },
          { from: [0, 0, 2],  to: [2, 16, 14],  faces: wallFaces },
          { from: [14, 0, 2], to: [16, 16, 14], faces: wallFaces },
          { from: [2, 0, 2],  to: [14, 2, 14],  faces: { up: { tex: 'composter_bottom' }, down: { tex: 'composter_bottom' } } },
        ], opacity));
        const lvl = Math.min(8, Math.max(0, Number(b.signal ?? props.level ?? 0)));
        const fillY = lvl > 0 ? Math.min(15, 1 + lvl * 2) : 2;
        const fillTex = lvl >= 8 ? 'composter_ready' : 'composter_compost';
        const fillMesh = this._makeMcElem([2, 2, 2], [14, 15, 14], {
          up: { tex: fillTex, uv: [2, 2, 14, 14] },
        }, opacity);
        fillMesh.visible = lvl > 0;
        fillMesh.position.y = (fillY - 15) / 16;
        grp.add(fillMesh);
        grp.userData.composterFill = fillMesh;
        return grp;
      }

      // 14e. Hollow 3D Cauldron (merged walls + bottom + 4 feet -> 1 mesh; supports lava & powder_snow via _mc_id!)
      if (ck === 'cauldron' || ck === 'water_cauldron' || ck === 'lava_cauldron' || ck === 'powder_snow_cauldron') {
        const grp = new THREE.Group();
        const mcCauldron = getMcId(b) || ck;
        const wallFaces = {
          up: { tex: 'cauldron_top' }, down: { tex: 'cauldron_bottom' },
          north: { tex: 'cauldron_side' }, south: { tex: 'cauldron_side' },
          east: { tex: 'cauldron_side' }, west: { tex: 'cauldron_side' },
        };
        const footFaces = {
          north: { tex: 'cauldron_side' }, south: { tex: 'cauldron_side' },
          east: { tex: 'cauldron_side' }, west: { tex: 'cauldron_side' },
          down: { tex: 'cauldron_bottom' },
        };
        grp.add(this._makeMcElementsMerged([
          { from: [0, 3, 0],  to: [16, 16, 2],  faces: wallFaces },
          { from: [0, 3, 14], to: [16, 16, 16], faces: wallFaces },
          { from: [0, 3, 2],  to: [2, 16, 14],  faces: wallFaces },
          { from: [14, 3, 2], to: [16, 16, 14], faces: wallFaces },
          { from: [2, 3, 2],  to: [14, 4, 14],  faces: { up: { tex: 'cauldron_inner' }, down: { tex: 'cauldron_bottom' } } },
          { from: [0, 0, 0],   to: [4, 3, 4],   faces: footFaces },
          { from: [12, 0, 0],  to: [16, 3, 4],  faces: footFaces },
          { from: [0, 0, 12],  to: [4, 3, 16],  faces: footFaces },
          { from: [12, 0, 12], to: [16, 3, 16], faces: footFaces },
        ], opacity));
        const lvl = Number(b.signal ?? props.level ?? (mcCauldron === 'lava_cauldron' ? 3 : 0));
        const hasFill = mcCauldron === 'lava_cauldron' || lvl > 0;
        const fy = mcCauldron === 'lava_cauldron' ? 15 : (6 + Math.min(3, Math.max(1, lvl)) * 3);
        const ftex = mcCauldron === 'lava_cauldron' ? 'lava' : (mcCauldron === 'powder_snow_cauldron' ? 'powder_snow' : 'water');
        const fillMesh = this._makeMcElem([2, 4, 2], [14, 15, 14], {
          up: {
            tex: ftex,
            uv: [2, 2, 14, 14],
            opts: mcCauldron === 'lava_cauldron' ? { emissive: 0xff6a00, emissiveIntensity: 0.35 } : {},
          },
        }, opacity, null, { castShadow: false, receiveShadow: ftex !== 'water' });
        fillMesh.visible = hasFill;
        fillMesh.position.y = (fy - 15) / 16;
        if (ftex === 'water') fillMesh.renderOrder = 2;
        grp.add(fillMesh);
        grp.userData.cauldronFill = fillMesh;
        return grp;
      }

      // 14f. Multi-Face Barrel (6-direction facing + open lid + distinct bottom!)
      if (ck === 'barrel') {
        const bf = facing || 'up';
        let rotX = 0, rotY = 0, rotZ = 0;
        if (bf === 'down') rotZ = Math.PI;
        else if (bf === 'east') rotZ = -Math.PI / 2;
        else if (bf === 'west') rotZ = Math.PI / 2;
        else if (bf === 'south') rotX = Math.PI / 2;
        else if (bf === 'north') rotX = -Math.PI / 2;
        const geo = buildAo(rotY, rotZ, rotX);
        if (!geo) return null;
        const side = this._makeStdMat('barrel', opacity, { vertexColors: true });
        const top = this._makeStdMat(props.open === 'true' ? 'barrel_top_open' : 'barrel_top', opacity, { vertexColors: true });
        const bot = this._makeStdMat('barrel_bottom', opacity, { vertexColors: true });
        const m = new THREE.Mesh(geo, [side, side, top, bot, side, side]);
        m.rotation.set(rotX, rotY, rotZ);
        m.castShadow = true; m.receiveShadow = true;
        return m;
      }

      // 14g. Multi-Face Crafter (All 6 official faces: crafter_{east,west,top,bottom,south,north}!)
      if (ck === 'crafter') {
        const rotY = FACING_NORTH_YAW[facing || 'south'] ?? Math.PI;
        const geo = buildAo(rotY, 0, 0);
        if (!geo) return null;
        const mats = this._makeSixFaceMats([
          'crafter_east', 'crafter_west',
          (b.triggered || props.triggered === 'true') ? 'crafter_top_triggered' : 'crafter_top',
          'crafter_bottom', 'crafter_south', 'crafter_north',
        ], opacity, { vertexColors: true });
        const m = new THREE.Mesh(geo, mats);
        m.rotation.y = rotY;
        m.castShadow = true; m.receiveShadow = true;
        return m;
      }

      // 14h. Multi-Face Furnace / Blast Furnace / Smoker (Front on -Z rotated by facing + lit emissive ONLY on front!)
      const rotY = FACING_NORTH_YAW[facing || 'south'] ?? Math.PI;
      const geo = buildAo(rotY, 0, 0);
      if (!geo) return null;
      const isLit = b.lit || props.lit === 'true';
      const furnMc = getMcId(b);
      const furnId = (furnMc === 'blast_furnace' || furnMc === 'smoker') ? furnMc : ck;
      const prefix = (furnId === 'blast_furnace' || furnId === 'smoker') ? furnId : 'furnace';
      const frontKey = isLit ? `${prefix}_front_on` : `${prefix}_front`;
      const sideKey = `${prefix}_side`;
      const topKey = `${prefix}_top`;
      const botKey = prefix === 'smoker' ? 'smoker_bottom' : topKey;
      const sideMat = this._makeStdMat(sideKey, opacity, { vertexColors: true });
      const topMat = this._makeStdMat(topKey, opacity, { vertexColors: true });
      const botMat = botKey === topKey ? topMat : this._makeStdMat(botKey, opacity, { vertexColors: true });
      const frontMat = this._makeStdMat(frontKey, opacity, {
        vertexColors: true,
        emissive: isLit ? 0xff7722 : 0,
        emissiveIntensity: isLit ? 0.35 : 0,
      });
      const m = new THREE.Mesh(geo, [sideMat, sideMat, topMat, botMat, sideMat, frontMat]);
      m.rotation.y = rotY;
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }

    // 14i. Chiseled Bookshelf (Per-Slot 6-Bit Occupied/Empty Books ONLY on Front Face; Inventory fallback + Deduped AO!)
    if (t === 'chiseled_bookshelf') {
      const props = b.props || {};
      const facing = b.facing || props.facing || 'north';
      const rotY = FACING_NORTH_YAW[facing] ?? 0;
      const bits = this._getChiseledBookshelfBits(b, bx, by, bz);
      const frontKey = bits === '000000'
        ? 'chiseled_bookshelf_empty'
        : (bits === '111111' ? 'chiseled_bookshelf_occupied' : `chiseled_bookshelf_slots_${bits}`);
      const sideMat = this._makeStdMat('chiseled_bookshelf_side', opacity, { vertexColors: true });
      const topMat = this._makeStdMat('chiseled_bookshelf_top', opacity, { vertexColors: true });
      const frontMat = this._makeStdMat(frontKey, opacity, { vertexColors: true });
      const m = this._makeAoCubeMesh([sideMat, sideMat, topMat, topMat, sideMat, frontMat], bx, by, bz, isSolidAt, rotY, 0, 0, cullFn);
      if (!m) return null;
      m.rotation.y = rotY;
      m.castShadow = true;
      m.receiveShadow = true;
      return m;
    }

    // 15. Thin Interactive Plates / Trapdoors / Doors / Fence Gates / Rails / Sculk / Target / TNT
    if (t === 'trapdoor' || t.endsWith('_trapdoor')) {
      const grp = new THREE.Group();
      const props = b.props || {};
      const texKey = (getMcId(b) || (t === 'trapdoor' ? 'oak_trapdoor' : t)).replace(/^waxed_/, '');
      const isOpen = !!b.open || props.open === 'true';
      const isTop = props.half === 'top';
      // Hinge pivot at (y = 1.5px or 14.5px, z = 14.5px): rotating ±90° swings cleanly into [0,0,13]->[16,16,16] in-place!
      const hinge = new THREE.Group();
      const hy = isTop ? 0.40625 : -0.40625;
      hinge.position.set(0, hy, 0.40625);
      const y0 = isTop ? 13 : 0;
      const y1 = isTop ? 16 : 3;
      const mesh = this._makeMcElem([0, y0, 0], [16, y1, 16], {
        up:    { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
        down:  { tex: texKey, uv: [0, 0, 16, 16], opts: { cutout: true } },
        north: { tex: texKey, uv: [0, 0, 16, 3], opts: { cutout: true } },
        south: { tex: texKey, uv: [0, 13, 16, 16], opts: { cutout: true } },
        east:  { tex: texKey, uv: [13, 0, 16, 16], rot: 90, opts: { cutout: true } },
        west:  { tex: texKey, uv: [0, 0, 3, 16], rot: 270, opts: { cutout: true } },
      }, opacity);
      mesh.position.set(0, -hy, -0.40625);
      hinge.add(mesh);
      hinge.rotation.x = isOpen ? (isTop ? -Math.PI / 2 : Math.PI / 2) : 0;
      grp.add(hinge);
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      grp.userData.trapdoorHinge = hinge;
      return grp;
    }
    if (t === 'iron_door' || t === 'oak_door' || t.endsWith('_door')) {
      const grp = new THREE.Group();
      const props = b.props || {};
      const baseId = t.replace(/^waxed_/, '');
      const isUpper = props.half === 'upper';
      const texKey = `${baseId}_${isUpper ? 'top' : 'bottom'}`;
      const isOpen = !!b.open || props.open === 'true';
      const isRight = props.hinge === 'right';
      const co = { cutout: true };
      const faceUv = isRight ? [16, 0, 0, 16] : [0, 0, 16, 16];
      // Corner hinge pivot at (x = 1.5px or 14.5px, z = 14.5px): swings ±90° in-place without rebuilding geometry!
      const hinge = new THREE.Group();
      const hx = isRight ? 0.40625 : -0.40625;
      hinge.position.set(hx, 0, 0.40625);
      const mesh = this._makeMcElem([0, 0, 13], [16, 16, 16], {
        north: { tex: texKey, uv: faceUv, opts: co },
        south: { tex: texKey, uv: faceUv, opts: co },
        east:  { tex: texKey, uv: [0, 0, 3, 16], opts: co },
        west:  { tex: texKey, uv: [0, 0, 3, 16], opts: co },
        up:    { tex: texKey, uv: [0, 0, 16, 3], opts: co },
        down:  { tex: texKey, uv: [0, 13, 16, 16], opts: co },
      }, opacity);
      mesh.position.set(-hx, 0, -0.40625);
      hinge.add(mesh);
      hinge.rotation.y = isOpen ? (isRight ? -Math.PI / 2 : Math.PI / 2) : 0;
      grp.add(hinge);
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      grp.userData.doorHinge = hinge;
      return grp;
    }
    if (t === 'oak_fence_gate' || t.endsWith('_fence_gate')) {
      const props = b.props || {};
      const fTex = this._catalogSixFaces(t, 'oak_planks')[0];
      const fgFaces = {
        up: { tex: fTex }, down: { tex: fTex },
        north: { tex: fTex }, south: { tex: fTex },
        east: { tex: fTex }, west: { tex: fTex },
      };
      const yOff = props.in_wall === 'true' ? -3 : 0;
      const isOpen = !!b.open || props.open === 'true';
      const elems = [
        { from: [0, 5 + yOff, 7],  to: [2, 16 + yOff, 9],  faces: fgFaces },
        { from: [14, 5 + yOff, 7], to: [16, 16 + yOff, 9], faces: fgFaces },
      ];
      if (isOpen) {
        elems.push(
          { from: [2, 5 + yOff, 7],  to: [4, 15 + yOff, 15],  faces: fgFaces },
          { from: [12, 5 + yOff, 7], to: [14, 15 + yOff, 15], faces: fgFaces },
        );
      } else {
        elems.push(
          { from: [6, 6 + yOff, 7],  to: [10, 15 + yOff, 9], faces: fgFaces },
          { from: [2, 6 + yOff, 7],  to: [6, 9 + yOff, 9],   faces: fgFaces },
          { from: [2, 12 + yOff, 7], to: [6, 15 + yOff, 9],  faces: fgFaces },
          { from: [10, 6 + yOff, 7], to: [14, 9 + yOff, 9],  faces: fgFaces },
          { from: [10, 12 + yOff, 7], to: [14, 15 + yOff, 9], faces: fgFaces },
        );
      }
      const mesh = this._makeMcElementsMerged(elems, opacity);
      mesh.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return mesh;
    }
    if (t.endsWith('_pressure_plate')) {
      const pressed = (b.power | 0) > 0 || !!b.powered || b.props?.powered === 'true';
      const h = pressed ? 0.5 : 1.0;
      const tex = this._catalogSixFaces(t, t.includes('oak') ? 'oak_planks' : (t.includes('light_weighted') ? 'gold_block' : (t.includes('heavy_weighted') ? 'iron_block' : 'stone')))[0];
      return this._makeMcElem([1, 0, 1], [15, h, 15], {
        up: { tex, uv: [1, 1, 15, 15] },
        down: { tex, uv: [1, 1, 15, 15] },
        north: { tex, uv: [1, 15, 15, 16] },
        south: { tex, uv: [1, 15, 15, 16] },
        east: { tex, uv: [1, 15, 15, 16] },
        west: { tex, uv: [1, 15, 15, 16] },
      }, opacity, null, { castShadow: false, receiveShadow: true });
    }
    if (t === 'rail' || t.endsWith('_rail')) {
      const rShape = b.props?.shape || b.axis || 'north_south';
      const isAsc = rShape.startsWith('ascending_');
      const mat = this._makeRailMat(b, opacity);
      const grp = new THREE.Group();
      if (isAsc) {
        const m = new THREE.Mesh(this.geoRailSlope, mat);
        m.userData.isRailMesh = true;
        m.position.y = 0.015;
        if (rShape === 'ascending_west') m.rotation.y = Math.PI / 2;
        else if (rShape === 'ascending_south') m.rotation.y = Math.PI;
        else if (rShape === 'ascending_east') m.rotation.y = -Math.PI / 2;
        grp.add(m);
        return grp;
      }
      const m = new THREE.Mesh(this.geoDustPlane, mat);
      m.userData.isRailMesh = true;
      m.position.y = -0.485;
      if (rShape === 'east_west') m.rotation.y = Math.PI / 2;
      else if (rShape === 'south_west') m.rotation.y = -Math.PI / 2;
      else if (rShape === 'north_west') m.rotation.y = Math.PI;
      else if (rShape === 'north_east') m.rotation.y = Math.PI / 2;
      grp.add(m);
      return grp;
    }
    if (t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') {
      const grp = new THREE.Group();
      const isCal = t === 'calibrated_sculk_sensor';
      // Exact vanilla 8px base [0,0,0]->[16,8,16] packed into 1-draw Chunk Atlas mesh!
      const baseElem = {
        from: [0, 0, 0], to: [16, 8, 16],
        faces: {
          up:    { tex: isCal ? 'calibrated_sculk_sensor_top' : 'sculk_sensor_top', uv: [0, 0, 16, 16] },
          down:  { tex: 'sculk_sensor_bottom', uv: [0, 0, 16, 16] },
          north: { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
          east:  { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
          west:  { tex: 'sculk_sensor_side', uv: [0, 8, 16, 16] },
          south: { tex: isCal ? 'calibrated_sculk_sensor_input_side' : 'sculk_sensor_side', uv: [0, 8, 16, 16] },
        },
      };
      const baseAtlasGeo = this._buildAtlasMcElemsGeo(isCal ? 'sculk_cal_base' : 'sculk_base', [baseElem]);
      const baseMesh = baseAtlasGeo
        ? new THREE.Mesh(baseAtlasGeo, this._makeAtlasMat(opacity < 0.99 ? 3 : 1, opacity))
        : this._makeMcElem(baseElem.from, baseElem.to, baseElem.faces, opacity);
      baseMesh.castShadow = opacity > 0.4;
      baseMesh.receiveShadow = true;
      grp.add(baseMesh);

      const lit = (b.power | 0) > 0;
      const tendrilTex = lit ? 'sculk_sensor_tendril_active' : 'sculk_sensor_tendril_inactive';
      const tendrilOpts = {
        cutout: true, side: THREE.DoubleSide,
        emissive: lit ? 0x22d3ee : 0, emissiveIntensity: lit ? 0.45 : 0,
      };
      const tendrilSpecs = [
        { ox: 3, oz: 3, angle: 45 },
        { ox: 13, oz: 3, angle: -45 },
        { ox: 13, oz: 13, angle: 45 },
        { ox: 3, oz: 13, angle: -45 },
      ];
      if (!lit) {
        // W14-GL3: Idle tendrils merged into ONE single mesh (7 -> 2 draw calls for sculk_sensor!)
        const staticElems = tendrilSpecs.map((ts) => ({
          from: [ts.ox - 4, 8, ts.oz],
          to: [ts.ox + 4, 16, ts.oz],
          elemRot: { angle: ts.angle, axis: 'y', origin: [ts.ox, 8, ts.oz] },
          faces: { north: { tex: tendrilTex, uv: [4, 8, 12, 16], opts: tendrilOpts } },
        }));
        grp.add(this._makeMcElementsMerged(staticElems, opacity, { castShadow: false, receiveShadow: false }));
        grp.userData.sculkStaticTendrils = true;
      } else {
        // W17-GL4: Pack all 4 active animated tendrils into ONE InstancedMesh (4 DC -> 1 DC)!
        if (!this._sculkTendrilGeo) {
          this._sculkTendrilGeo = buildMcElementGeometry([4, 8, 8], [12, 16, 8], {
            north: { tex: 'sculk_sensor_tendril_active', uv: [4, 8, 12, 16], opts: tendrilOpts },
          }).geo;
        }
        const tMat = this._makeStdMat(tendrilTex, opacity, { ...tendrilOpts, vertexColors: true });
        const tIM = new THREE.InstancedMesh(this._sculkTendrilGeo, tMat, 4);
        tIM.castShadow = false;
        tIM.receiveShadow = false;
        tIM.frustumCulled = false;
        const tPos = new THREE.Vector3();
        const tSc = new THREE.Vector3(1, 1, 1);
        const tQ = new THREE.Quaternion();
        const tE = new THREE.Euler(0, 0, 0, 'YXZ');
        const tM = new THREE.Matrix4();
        for (let ti = 0; ti < tendrilSpecs.length; ti++) {
          const ts = tendrilSpecs[ti];
          tPos.set(ts.ox / 16 - 0.5, 0, ts.oz / 16 - 0.5);
          tE.set(0, (ts.angle * Math.PI) / 180, 0, 'YXZ');
          tQ.setFromEuler(tE);
          tM.compose(tPos, tQ, tSc);
          tIM.setMatrixAt(ti, tM);
        }
        tIM.instanceMatrix.needsUpdate = true;
        grp.add(tIM);
        grp.userData.sculkTendrilInstanced = tIM;
        grp.userData.sculkTendrilSpecs = tendrilSpecs;
        grp.userData.animated = true;
      }
      grp.userData.sculkLit = lit;
      if (isCal) {
        // W14-GL3: Merge the 2 crossed purple amethyst planes into 1 single mesh (10 -> 3 draw calls!)
        const amOpts = { cutout: true, side: THREE.DoubleSide, emissive: 0x9b5de5, emissiveIntensity: lit ? 0.72 : 0.25 };
        const amRot = { angle: 45, axis: 'y', origin: [8, 9, 8] };
        const amMesh = this._makeMcElementsMerged([
          { from: [8, 8, 1], to: [8, 20, 15], elemRot: amRot, faces: { east: { tex: 'calibrated_sculk_sensor_amethyst', uv: [0, 4, 16, 16], opts: amOpts } } },
          { from: [1, 8, 8], to: [15, 20, 8], elemRot: amRot, faces: { north: { tex: 'calibrated_sculk_sensor_amethyst', uv: [0, 4, 16, 16], opts: amOpts } } },
        ], opacity, { castShadow: false, receiveShadow: false });
        grp.add(amMesh);
        grp.userData.sculkAmethyst = [amMesh];
        grp.rotation.y = FACING_NORTH_YAW[b.facing || b.props?.facing || 'north'] ?? 0;
      }
      return grp;
    }
    if (t === 'daylight_detector') {
      const inv = !!b.inverted || b.props?.inverted === 'true';
      return this._makeMcElem([0, 0, 0], [16, 6, 16], {
        up:    { tex: inv ? 'daylight_detector_inverted_top' : 'daylight_detector_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'daylight_detector_side', uv: [0, 0, 16, 16] },
        north: { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
        south: { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
        east:  { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
        west:  { tex: 'daylight_detector_side', uv: [0, 10, 16, 16] },
      }, opacity);
    }
    if (t === 'target') {
      const geo = buildAo();
      if (!geo) return null;
      const side = this._makeStdMat('target_side', opacity, { vertexColors: true });
      const top = this._makeStdMat('target_top', opacity, { vertexColors: true });
      const m = new THREE.Mesh(geo, [side, side, top, top, side, side]);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }
    if (t === 'tnt') {
      const geo = buildAo();
      if (!geo) return null;
      const side = this._makeStdMat('tnt_side', opacity, { vertexColors: true });
      const top = this._makeStdMat('tnt_top', opacity, { vertexColors: true });
      const bot = this._makeStdMat('tnt_bottom', opacity, { vertexColors: true });
      const m = new THREE.Mesh(geo, [side, side, top, bot, side, side]);
      m.castShadow = true; m.receiveShadow = true;
      return m;
    }

    // 16. Universal Renderer for ALL 1,087 Minecraft 1.21.4 Blocks (Catalog Shapes + 6-Face Textures + Props!)
    let blockId = t;
    if (t === 'solid') {
      const colors = [
        'smooth_stone', 'white_wool', 'orange_wool', 'magenta_wool', 'light_blue_wool',
        'yellow_wool', 'lime_wool', 'pink_wool', 'gray_wool', 'light_gray_wool',
        'cyan_wool', 'purple_wool', 'blue_wool', 'brown_wool', 'green_wool', 'red_wool', 'black_wool',
      ];
      blockId = colors[(b.color | 0) % colors.length];
    } else if (t === 'slime') {
      blockId = 'slime_block';
    } else if (t === 'honey') {
      blockId = 'honey_block';
    } else if (t === 'glazed_terracotta') {
      blockId = 'cyan_glazed_terracotta';
    }

    const cat = getCatalogEntry(blockId);
    const shape = cat?.shape || 'cube';
    const props = b.props || {};
    const faces = this._catalogSixFaces(blockId, blockId);

    // 16a. Slabs (bottom / top / double — pixel-exact Mojang UVs via _makeMcElem!)
    if (shape === 'slab') {
      if (props.type === 'double') {
        const geo = buildAo();
        if (!geo) return null;
        const m = new THREE.Mesh(geo, this._makeSixFaceMats(faces, opacity, { vertexColors: true }));
        m.castShadow = true; m.receiveShadow = true;
        return m;
      }
      const y0 = props.type === 'top' ? 8 : 0;
      const y1 = props.type === 'top' ? 16 : 8;
      return this._makeMcElem([0, y0, 0], [16, y1, 16], {
        east:  { tex: faces[0] },
        west:  { tex: faces[1] },
        up:    { tex: faces[2] },
        down:  { tex: faces[3] },
        south: { tex: faces[4] },
        north: { tex: faces[5] },
      }, opacity);
    }

    // 16b. Stairs (pixel-exact _makeMcElem with facing, half, & inner/outer corner auto-join!)
    if (shape === 'stairs') {
      this._usedNeighbor = true;
      const grp = new THREE.Group();
      const sFaces = {
        east:  { tex: faces[0] }, west:  { tex: faces[1] },
        up:    { tex: faces[2] }, down:  { tex: faces[3] },
        south: { tex: faces[4] }, north: { tex: faces[5] },
      };
      const facing = b.facing || props.facing || 'east';
      const half = props.half || 'bottom';
      const isTop = half === 'top';
      const leftOf = { north: 'west', east: 'north', south: 'east', west: 'south' };
      const rightOf = { north: 'east', east: 'south', south: 'west', west: 'north' };
      const getStairAt = (nx, ny, nz) => {
        if (!posLookup) return null;
        const nb = posLookup.get(posKey(nx, ny, nz));
        if (!nb) return null;
        const ncat = getCatalogEntry(nb.type);
        if (ncat?.shape !== 'stairs') return null;
        return { facing: nb.facing || nb.props?.facing || 'east', half: nb.props?.half || 'bottom' };
      };

      let sShape = props.shape || 'straight';
      if (!props.shape && posLookup && DIR_VEC[facing]) {
        const dv = DIR_VEC[facing];
        const lDir = leftOf[facing];
        const rDir = rightOf[facing];
        const lv = DIR_VEC[lDir];
        const rv = DIR_VEC[rDir];
        const behind = getStairAt(bx + dv[0], by, bz + dv[2]);
        if (behind && behind.half === half) {
          if (behind.facing === lDir) {
            const sideR = getStairAt(bx + rv[0], by, bz + rv[2]);
            if (!sideR || sideR.facing !== facing || sideR.half !== half) sShape = 'outer_left';
          } else if (behind.facing === rDir) {
            const sideL = getStairAt(bx + lv[0], by, bz + lv[2]);
            if (!sideL || sideL.facing !== facing || sideL.half !== half) sShape = 'outer_right';
          }
        }
        if (sShape === 'straight') {
          const front = getStairAt(bx - dv[0], by, bz - dv[2]);
          if (front && front.half === half) {
            if (front.facing === lDir) {
              const sideL = getStairAt(bx + lv[0], by, bz + lv[2]);
              if (!sideL || sideL.facing !== facing || sideL.half !== half) sShape = 'inner_left';
            } else if (front.facing === rDir) {
              const sideR = getStairAt(bx + rv[0], by, bz + rv[2]);
              if (!sideR || sideR.facing !== facing || sideR.half !== half) sShape = 'inner_right';
            }
          }
        }
      }

      const by0 = isTop ? 8 : 0, by1 = isTop ? 16 : 8;
      const sy0 = isTop ? 0 : 8, sy1 = isTop ? 8 : 16;
      grp.add(this._makeMcElem([0, by0, 0], [16, by1, 16], sFaces, opacity));
      if (sShape === 'outer_left') {
        grp.add(this._makeMcElem([8, sy0, 0], [16, sy1, 8], sFaces, opacity));
      } else if (sShape === 'outer_right') {
        grp.add(this._makeMcElem([8, sy0, 8], [16, sy1, 16], sFaces, opacity));
      } else if (sShape === 'inner_left') {
        grp.add(this._makeMcElem([8, sy0, 0], [16, sy1, 16], sFaces, opacity));
        grp.add(this._makeMcElem([0, sy0, 0], [8, sy1, 8], sFaces, opacity));
      } else if (sShape === 'inner_right') {
        grp.add(this._makeMcElem([8, sy0, 0], [16, sy1, 16], sFaces, opacity));
        grp.add(this._makeMcElem([0, sy0, 8], [8, sy1, 16], sFaces, opacity));
      } else {
        grp.add(this._makeMcElem([8, sy0, 0], [16, sy1, 16], sFaces, opacity));
      }
      // Local +X is the tall back half, -Z is left, +Z is right
      grp.rotation.y = DIR_YAW[facing] ?? 0;
      return grp;
    }

    // 16c. Fences (non-overlapping _makeMcElem center post [6..10] + neighbor rails at y=6..9 & 12..15!)
    if (shape === 'fence') {
      this._usedNeighbor = true;
      const grp = new THREE.Group();
      const fFaces = {
        east:  { tex: faces[0] }, west:  { tex: faces[1] },
        up:    { tex: faces[2] }, down:  { tex: faces[3] },
        south: { tex: faces[4] }, north: { tex: faces[5] },
      };
      grp.add(this._makeMcElem([6, 0, 6], [10, 16, 10], fFaces, opacity));
      const fenceConnects = (dirName, dx, dz) => {
        if (props[dirName] === 'true') return true;
        if (props[dirName] === 'false') return false;
        const nb = posLookup.get(posKey(bx + dx, by, bz + dz));
        if (!nb) return false;
        const ncat = getCatalogEntry(nb.type);
        return ncat?.shape === 'fence' || ncat?.shape === 'gate' || nb.type === 'oak_fence_gate' || nb.type.endsWith('_fence_gate') || isSolidAt(bx + dx, by, bz + dz);
      };
      const addFenceBar = (from, to, omitFace) => {
        const bf = { ...fFaces };
        delete bf[omitFace];
        grp.add(this._makeMcElem(from, to, bf, opacity));
      };
      if (fenceConnects('east', 1, 0)) {
        addFenceBar([10, 6, 7], [16, 9, 9], 'west');
        addFenceBar([10, 12, 7], [16, 15, 9], 'west');
      }
      if (fenceConnects('west', -1, 0)) {
        addFenceBar([0, 6, 7], [6, 9, 9], 'east');
        addFenceBar([0, 12, 7], [6, 15, 9], 'east');
      }
      if (fenceConnects('south', 0, 1)) {
        addFenceBar([7, 6, 10], [9, 9, 16], 'north');
        addFenceBar([7, 12, 10], [9, 15, 16], 'north');
      }
      if (fenceConnects('north', 0, -1)) {
        addFenceBar([7, 6, 0], [9, 9, 6], 'south');
        addFenceBar([7, 12, 0], [9, 15, 6], 'south');
      }
      return grp;
    }

    // 16d. Stone Walls (non-overlapping _makeMcElem center post + stacked tall-auto-upgrade neighbor wall arms!)
    if (shape === 'wall') {
      this._usedNeighbor = true;
      const grp = new THREE.Group();
      const wFaces = {
        east:  { tex: faces[0] }, west:  { tex: faces[1] },
        up:    { tex: faces[2] }, down:  { tex: faces[3] },
        south: { tex: faces[4] }, north: { tex: faces[5] },
      };
      const aboveNb = posLookup.get(posKey(bx, by + 1, bz));
      const aboveWallOrSolid = !!(aboveNb && (getCatalogEntry(aboveNb.type)?.shape === 'wall' || isSolidAt(bx, by + 1, bz)));
      const wallConnects = (dirName, dx, dz) => {
        if (props[dirName] === 'none') return null;
        if (props[dirName] === 'tall') return 'tall';
        if (props[dirName] === 'low') return 'low';
        const nb = posLookup.get(posKey(bx + dx, by, bz + dz));
        if (nb && (getCatalogEntry(nb.type)?.shape === 'wall' || getCatalogEntry(nb.type)?.shape === 'gate' || nb.type === 'oak_fence_gate' || nb.type.endsWith('_fence_gate') || isSolidAt(bx + dx, by, bz + dz))) {
          return aboveWallOrSolid ? 'tall' : 'low';
        }
        return null;
      };
      const connE = wallConnects('east', 1, 0);
      const connW = wallConnects('west', -1, 0);
      const connS = wallConnects('south', 0, 1);
      const connN = wallConnects('north', 0, -1);
      const straightEW = !!connE && !!connW && !connN && !connS;
      const straightNS = !!connN && !!connS && !connE && !connW;
      const hidePost = props.up === 'false' || (props.up !== 'true' && (straightEW || straightNS) && !aboveNb);
      if (hidePost) {
        const isTall = (straightEW ? (connE === 'tall' && connW === 'tall') : (connN === 'tall' && connS === 'tall'));
        const hPx = isTall ? 16 : 14;
        if (straightEW) grp.add(this._makeMcElem([0, 0, 5], [16, hPx, 11], wFaces, opacity));
        else grp.add(this._makeMcElem([5, 0, 0], [11, hPx, 16], wFaces, opacity));
        return grp;
      }
      grp.add(this._makeMcElem([4, 0, 4], [12, 16, 12], wFaces, opacity));
      if (connE) grp.add(this._makeMcElem([12, 0, 5], [16, connE === 'tall' ? 16 : 14, 11], wFaces, opacity));
      if (connW) grp.add(this._makeMcElem([0, 0, 5], [4, connW === 'tall' ? 16 : 14, 11], wFaces, opacity));
      if (connS) grp.add(this._makeMcElem([5, 0, 12], [11, connS === 'tall' ? 16 : 14, 16], wFaces, opacity));
      if (connN) grp.add(this._makeMcElem([5, 0, 0], [11, connN === 'tall' ? 16 : 14, 4], wFaces, opacity));
      return grp;
    }

    // 16e. Glass Panes & Iron Bars (explicit props, pane_top edge UVs, & interior seam face culling!)
    if (shape === 'pane') {
      this._usedNeighbor = true;
      const grp = new THREE.Group();
      const isStained = blockId.includes('stained_glass');
      const isGlassPane = blockId === 'glass_pane' || blockId.endsWith('_stained_glass_pane');
      const topTex = isGlassPane ? `${blockId}_top` : faces[2];
      const pOpts = { cutout: !isStained };
      const shOpts = { castShadow: !isStained, receiveShadow: !isStained };
      const paneConn = (dirName, dx, dz) => {
        if (props[dirName] === 'true') return true;
        if (props[dirName] === 'false') return false;
        const nb = posLookup.get(posKey(bx + dx, by, bz + dz));
        return !!(nb && (getCatalogEntry(nb.type)?.shape === 'pane' || isSolidAt(bx + dx, by, bz + dz)));
      };
      const cE = paneConn('east', 1, 0);
      const cW = paneConn('west', -1, 0);
      const cS = paneConn('south', 0, 1);
      const cN = paneConn('north', 0, -1);

      const addPanePart = (from, to, omitFaces) => {
        const pf = {
          east:  { tex: faces[0], opts: pOpts },
          west:  { tex: faces[1], opts: pOpts },
          up:    { tex: topTex,   opts: pOpts },
          down:  { tex: topTex,   opts: pOpts },
          south: { tex: faces[4], opts: pOpts },
          north: { tex: faces[5], opts: pOpts },
        };
        for (let i = 0; i < omitFaces.length; i++) delete pf[omitFaces[i]];
        const pm = this._makeMcElem(from, to, pf, opacity, null, shOpts);
        if (isStained) pm.renderOrder = 2;
        grp.add(pm);
      };
      const centerOmit = [];
      if (cE) centerOmit.push('east');
      if (cW) centerOmit.push('west');
      if (cS) centerOmit.push('south');
      if (cN) centerOmit.push('north');
      addPanePart([7, 0, 7], [9, 16, 9], centerOmit);
      if (cE) addPanePart([9, 0, 7], [16, 16, 9], ['west']);
      if (cW) addPanePart([0, 0, 7], [7, 16, 9], ['east']);
      if (cS) addPanePart([7, 0, 9], [9, 16, 16], ['north']);
      if (cN) addPanePart([7, 0, 0], [9, 16, 7], ['south']);
      return grp;
    }

    // 16e2. Track 2.8: Pointed Dripstone (Authentic Mojang crossed cutout planes!)
    if (blockId === 'pointed_dripstone') {
      const dir = (props.vertical_direction || b.vertical_direction) === 'up' ? 'up' : 'down';
      const rawTh = String(props.thickness || b.thickness || 'tip');
      const th = (rawTh === 'base' || rawTh === 'middle' || rawTh === 'frustum' || rawTh === 'tip_merge' || rawTh === 'tip') ? rawTh : 'tip';
      const dTex = `pointed_dripstone_${dir}_${th}`;
      const dMat = this._makeStdMat(dTex, opacity, { cutout: true, side: THREE.DoubleSide });
      const m = new THREE.Mesh(this._getCrossedFireGeo(), dMat);
      m.castShadow = false;
      m.receiveShadow = false;
      return m;
    }

    // 16e3. Amethyst Cluster & Buds (6-direction facing crystal spires — full 1.0 planes!)
    if (blockId === 'amethyst_cluster' || blockId.endsWith('_amethyst_bud')) {
      const grp = new THREE.Group();
      const mat = this._makeStdMat(faces[0], opacity, {
        cutout: true,
        side: THREE.DoubleSide,
        emissive: 0x9b5de5,
        emissiveIntensity: 0.22,
      });
      for (const ang of [Math.PI / 4, -Math.PI / 4]) {
        const pm = new THREE.Mesh(this.geoFirePlane, mat);
        pm.rotation.y = ang;
        grp.add(pm);
      }
      const f = b.facing || props.facing || 'up';
      if (f === 'down') grp.rotation.z = Math.PI;
      else if (f === 'east') grp.rotation.z = -Math.PI / 2;
      else if (f === 'west') grp.rotation.z = Math.PI / 2;
      else if (f === 'south') grp.rotation.x = Math.PI / 2;
      else if (f === 'north') grp.rotation.x = -Math.PI / 2;
      return grp;
    }

    // 16e4. 3D Angled Wall & Floor Coral Fans (anchored cleanly to wall/floor at +/-22.5 deg)
    if (blockId.endsWith('_coral_wall_fan')) {
      const grp = new THREE.Group();
      const fanTex = faces[0] || blockId.replace(/_wall_fan$/, '_fan');
      const fOpts = { cutout: true, side: THREE.DoubleSide };
      for (const deg of [-22.5, 22.5]) {
        grp.add(this._makeMcElem(
          [0, 8, 0],
          [16, 8, 16],
          { up: { tex: fanTex, uv: [0, 0, 16, 16], opts: fOpts } },
          opacity,
          { angle: deg, axis: 'x', origin: [8, 8, 16] },
          { castShadow: false, receiveShadow: false },
        ));
      }
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (blockId.endsWith('_coral_fan')) {
      const grp = new THREE.Group();
      const fanTex = faces[0] || blockId;
      const fOpts = { cutout: true, side: THREE.DoubleSide };
      for (const deg of [-22.5, 22.5]) {
        grp.add(this._makeMcElem(
          [0, 3.5, 0],
          [16, 3.5, 16],
          { up: { tex: fanTex, uv: [0, 0, 16, 16], opts: fOpts } },
          opacity,
          { angle: deg, axis: 'x', origin: [8, 3.5, 8] },
          { castShadow: false, receiveShadow: false },
        ));
      }
      return grp;
    }

    // 16e5. Azalea Bushes & Big Dripleaf (authentic 3D foliage silhouettes instead of flat cross!)
    if (blockId === 'azalea' || blockId === 'flowering_azalea') {
      const grp = new THREE.Group();
      const topTex = blockId === 'flowering_azalea' ? 'flowering_azalea_top' : 'azalea_top';
      const sideTex = blockId === 'flowering_azalea' ? 'flowering_azalea_side' : 'azalea_side';
      const co = { cutout: true };
      grp.add(this._makeMcElem([0, 4, 0], [16, 16, 16], {
        up: { tex: topTex, opts: co }, down: { tex: topTex, opts: co },
        north: { tex: sideTex, uv: [0, 0, 16, 12], opts: co },
        south: { tex: sideTex, uv: [0, 0, 16, 12], opts: co },
        east:  { tex: sideTex, uv: [0, 0, 16, 12], opts: co },
        west:  { tex: sideTex, uv: [0, 0, 16, 12], opts: co },
      }, opacity));
      const stemFaces = {
        north: { tex: 'oak_log' }, south: { tex: 'oak_log' },
        east:  { tex: 'oak_log' }, west:  { tex: 'oak_log' },
        down:  { tex: 'oak_log' },
      };
      grp.add(this._makeMcElem([6, 0, 6], [10, 4, 10], stemFaces, opacity));
      return grp;
    }
    if (blockId === 'big_dripleaf') {
      const grp = new THREE.Group();
      const co = { cutout: true, side: THREE.DoubleSide };
      const tilt = props.tilt === 'full' ? -67.5 : (props.tilt === 'partial' ? -22.5 : 0);
      const leafRot = tilt ? { angle: tilt, axis: 'x', origin: [8, 15, 13] } : null;
      grp.add(this._makeMcElem([0, 11, 0], [16, 15, 16], {
        up: { tex: 'big_dripleaf_top', opts: co },
        down: { tex: 'big_dripleaf_top', opts: co },
        north: { tex: 'big_dripleaf_side', uv: [0, 0, 16, 4], opts: co },
        east:  { tex: 'big_dripleaf_side', uv: [0, 0, 16, 4], opts: co },
        west:  { tex: 'big_dripleaf_side', uv: [0, 0, 16, 4], opts: co },
      }, opacity, leafRot));
      grp.add(this._makeMcElem([5, 0, 10], [11, 11, 16], {
        north: { tex: 'big_dripleaf_stem', uv: [5, 5, 11, 16], opts: co },
        south: { tex: 'big_dripleaf_stem', uv: [5, 5, 11, 16], opts: co },
        east:  { tex: 'big_dripleaf_stem', uv: [5, 5, 11, 16], opts: co },
        west:  { tex: 'big_dripleaf_stem', uv: [5, 5, 11, 16], opts: co },
      }, opacity));
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (blockId === 'big_dripleaf_stem') {
      const co = { cutout: true, side: THREE.DoubleSide };
      const sf = { tex: 'big_dripleaf_stem', uv: [5, 0, 11, 16], opts: co };
      const m = this._makeMcElem([5, 0, 10], [11, 16, 16], { north: sf, south: sf, east: sf, west: sf }, opacity);
      m.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return m;
    }

    // 16f. Cross Plants, Flowers, Saplings, Grass, Ferns, Cobweb, Kelp, Seagrass, Cave Vines, Eyeblossom, Pale Hanging Moss!
    if (shape === 'cross' || blockId === 'cobweb' || blockId === 'kelp' || blockId === 'kelp_plant' || blockId === 'seagrass' || blockId === 'tall_seagrass' || blockId === 'cave_vines' || blockId === 'cave_vines_plant') {
      const grp = new THREE.Group();
      let plantTex = blockId === 'tall_seagrass'
        ? (props.half === 'upper' ? 'tall_seagrass_top' : 'tall_seagrass_bottom')
        : (blockId === 'kelp' || blockId === 'kelp_plant' || blockId === 'seagrass' || blockId === 'cave_vines' || blockId === 'cave_vines_plant' ? blockId : faces[0]);
      const hasBerries = (blockId === 'cave_vines' || blockId === 'cave_vines_plant') && (props.berries === 'true' || props.berries === true || !!b.berries);
      if (hasBerries) {
        plantTex = `${blockId}_lit`;
      } else if (blockId === 'pale_hanging_moss') {
        this._usedNeighbor = true;
        const below = posLookup ? posLookup.get(posKey(bx, by - 1, bz)) : null;
        plantTex = (props.tip === 'true' || !below || below.type !== 'pale_hanging_moss')
          ? 'pale_hanging_moss_tip'
          : 'pale_hanging_moss';
      } else if (props.half === 'upper' && plantTex.includes('_bottom')) {
        plantTex = plantTex.replace('_bottom', '_top');
      }
      const isOpenEye = blockId === 'open_eyeblossom';
      const mat = this._makeStdMat(plantTex, opacity, {
        cutout: true,
        side: THREE.DoubleSide,
        ...(hasBerries ? { emissive: 0xf59e0b, emissiveIntensity: 0.42 } : (isOpenEye ? { emissive: 0xff8c1a, emissiveIntensity: 0.65 } : {})),
      });
      grp.add(new THREE.Mesh(this._getCrossedFireGeo(), mat));
      return grp;
    }

    // 16f2. Wall-Mounted Ladder, Vine & Tripwire Hook (vertical planes/brackets honoring facing!)
    if (blockId === 'ladder') {
      const grp = new THREE.Group();
      grp.add(this._makeMcElem([0, 0, 15.2], [16, 16, 15.2], {
        north: { tex: 'ladder', uv: [0, 0, 16, 16], opts: { cutout: true, side: THREE.DoubleSide } },
      }, opacity, null, { castShadow: false, receiveShadow: true }));
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (blockId === 'vine') {
      this._usedNeighbor = true;
      const grp = new THREE.Group();
      const vOpts = { cutout: true, side: THREE.DoubleSide };
      let added = 0;
      if (props.south === 'true') {
        grp.add(this._makeMcElem([0, 0, 15.2], [16, 16, 15.2], { north: { tex: 'vine', uv: [0, 0, 16, 16], opts: vOpts } }, opacity, null, { castShadow: false, receiveShadow: false }));
        added++;
      }
      if (props.north === 'true') {
        grp.add(this._makeMcElem([0, 0, 0.8], [16, 16, 0.8], { south: { tex: 'vine', uv: [0, 0, 16, 16], opts: vOpts } }, opacity, null, { castShadow: false, receiveShadow: false }));
        added++;
      }
      if (props.east === 'true') {
        grp.add(this._makeMcElem([15.2, 0, 0], [15.2, 16, 16], { west: { tex: 'vine', uv: [0, 0, 16, 16], opts: vOpts } }, opacity, null, { castShadow: false, receiveShadow: false }));
        added++;
      }
      if (props.west === 'true') {
        grp.add(this._makeMcElem([0.8, 0, 0], [0.8, 16, 16], { east: { tex: 'vine', uv: [0, 0, 16, 16], opts: vOpts } }, opacity, null, { castShadow: false, receiveShadow: false }));
        added++;
      }
      if (props.up === 'true') {
        grp.add(this._makeMcElem([0, 15.2, 0], [16, 15.2, 16], { down: { tex: 'vine', uv: [0, 0, 16, 16], opts: vOpts } }, opacity, null, { castShadow: false, receiveShadow: false }));
        added++;
      }
      if (added === 0) {
        grp.add(this._makeMcElem([0, 0, 15.2], [16, 16, 15.2], {
          north: { tex: 'vine', uv: [0, 0, 16, 16], opts: vOpts },
        }, opacity, null, { castShadow: false, receiveShadow: false }));
        let f = b.facing || props.facing;
        if (!f) {
          if (isSolidAt(bx, by, bz + 1)) f = 'north';
          else if (isSolidAt(bx, by, bz - 1)) f = 'south';
          else if (isSolidAt(bx + 1, by, bz)) f = 'west';
          else if (isSolidAt(bx - 1, by, bz)) f = 'east';
          else f = 'north';
        }
        grp.rotation.y = FACING_NORTH_YAW[f] ?? 0;
      }
      return grp;
    }
    if (blockId === 'tripwire_hook') {
      const grp = new THREE.Group();
      const woodFaces = {
        up: { tex: 'oak_planks' }, down: { tex: 'oak_planks' },
        north: { tex: 'oak_planks' }, south: { tex: 'oak_planks' },
        east: { tex: 'oak_planks' }, west: { tex: 'oak_planks' },
      };
      // Wall-mounted wooden base plate
      grp.add(this._makeMcElem([6, 1, 14], [10, 9, 16], woodFaces, opacity));
      const isAttached = props.attached === 'true' || !!b.powered || props.powered === 'true';
      const ironMat = this._makeColorMat(isAttached ? 0xd2d6de : 0xa4aab6, {
        roughness: 0.45, metalness: 0.45, transparent: opacity < 0.99, opacity,
      });
      const hookPivot = new THREE.Group();
      hookPivot.position.set(0, -0.18, 0.36);
      hookPivot.rotation.x = isAttached ? 0.35 : -0.35;
      const bar = new THREE.Mesh(this.geoCube, ironMat);
      bar.scale.set(0.11, 0.11, 0.36);
      bar.position.set(0, 0, -0.16);
      const ring = new THREE.Mesh(this.geoCube, ironMat);
      ring.scale.set(0.22, 0.08, 0.18);
      ring.position.set(0, 0, -0.34);
      hookPivot.add(bar, ring);
      grp.add(hookPivot);
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }

    // 16g. Flat Decals, Carpets & Snow Layers (cutout flat planes for decals, snow layers 1..8, pixel-exact carpets!)
    if (shape === 'carpet' || shape === 'snow_layer') {
      if (
        blockId === 'tripwire' || blockId === 'lily_pad' || blockId === 'frogspawn' ||
        blockId === 'glow_lichen' || blockId === 'sculk_vein' || blockId === 'resin_clump'
      ) {
        const grp = new THREE.Group();
        const dOpts = { cutout: true, side: THREE.DoubleSide };
        const isMultiFace = blockId === 'glow_lichen' || blockId === 'sculk_vein' || blockId === 'resin_clump';
        let added = 0;
        if (isMultiFace) {
          if (props.north === 'true') { grp.add(this._makeMcElem([0, 0, 0.4], [16, 16, 0.4], { south: { tex: faces[0], uv: [0, 0, 16, 16], opts: dOpts } }, opacity, null, { castShadow: false, receiveShadow: true })); added++; }
          if (props.south === 'true') { grp.add(this._makeMcElem([0, 0, 15.6], [16, 16, 15.6], { north: { tex: faces[0], uv: [0, 0, 16, 16], opts: dOpts } }, opacity, null, { castShadow: false, receiveShadow: true })); added++; }
          if (props.west === 'true')  { grp.add(this._makeMcElem([0.4, 0, 0], [0.4, 16, 16], { east: { tex: faces[0], uv: [0, 0, 16, 16], opts: dOpts } }, opacity, null, { castShadow: false, receiveShadow: true })); added++; }
          if (props.east === 'true')  { grp.add(this._makeMcElem([15.6, 0, 0], [15.6, 16, 16], { west: { tex: faces[0], uv: [0, 0, 16, 16], opts: dOpts } }, opacity, null, { castShadow: false, receiveShadow: true })); added++; }
          if (props.up === 'true')    { grp.add(this._makeMcElem([0, 15.6, 0], [16, 15.6, 16], { down: { tex: faces[0], uv: [0, 0, 16, 16], opts: dOpts } }, opacity, null, { castShadow: false, receiveShadow: true })); added++; }
          if (props.down === 'true')  { grp.add(this._makeMcElem([0, 0.4, 0], [16, 0.4, 16], { up: { tex: faces[0], uv: [0, 0, 16, 16], opts: dOpts } }, opacity, null, { castShadow: false, receiveShadow: true })); added++; }
        }
        if (added === 0) {
          const mat = this._makeStdMat(faces[0], opacity, dOpts);
          const pm = new THREE.Mesh(this.geoDustPlane, mat);
          pm.position.y = blockId === 'tripwire' ? -0.4375 : -0.49;
          pm.receiveShadow = true;
          grp.add(pm);
        }
        return grp;
      }
      const hPx = shape === 'snow_layer'
        ? Math.max(1, Math.min(8, Number(props.layers ?? 1))) * 2
        : 1;
      return this._makeMcElem([0, 0, 0], [16, hPx, 16], {
        east:  { tex: faces[0] }, west:  { tex: faces[1] },
        up:    { tex: faces[2] }, down:  { tex: faces[3] },
        south: { tex: faces[4] }, north: { tex: faces[5] },
      }, opacity, null, { castShadow: hPx >= 4, receiveShadow: true });
    }

    // 16h. Lanterns (official textured _makeMcElem lantern / soul_lantern + hanging chain!)
    if (shape === 'lantern') {
      const grp = new THREE.Group();
      const isSoul = blockId.includes('soul');
      const isHanging = props.hanging === 'true';
      const lTex = isSoul ? 'soul_lantern' : 'lantern';
      const y0 = isHanging ? 1 : 0;
      const glowOpts = {
        cutout: true,
        emissive: isSoul ? 0x22d3ee : 0xff8c1a,
        emissiveIntensity: 0.42,
      };
      const ironOpts = { cutout: true };
      grp.add(this._makeMcElem([5, y0, 5], [11, y0 + 7, 11], {
        north: { tex: lTex, uv: [0, 2, 6, 9], opts: glowOpts },
        south: { tex: lTex, uv: [0, 2, 6, 9], opts: glowOpts },
        east:  { tex: lTex, uv: [0, 2, 6, 9], opts: glowOpts },
        west:  { tex: lTex, uv: [0, 2, 6, 9], opts: glowOpts },
        up:    { tex: lTex, uv: [0, 9, 6, 15], opts: ironOpts },
        down:  { tex: lTex, uv: [0, 9, 6, 15], opts: ironOpts },
      }, opacity));
      grp.add(this._makeMcElem([6, y0 + 7, 6], [10, y0 + 9, 10], {
        north: { tex: lTex, uv: [1, 0, 5, 2], opts: ironOpts },
        south: { tex: lTex, uv: [1, 0, 5, 2], opts: ironOpts },
        east:  { tex: lTex, uv: [1, 0, 5, 2], opts: ironOpts },
        west:  { tex: lTex, uv: [1, 0, 5, 2], opts: ironOpts },
        up:    { tex: lTex, uv: [1, 10, 5, 14], opts: ironOpts },
      }, opacity));
      const chOpts = { cutout: true, side: THREE.DoubleSide };
      const chTop = isHanging ? 16 : y0 + 11;
      for (const ang of [45, -45]) {
        grp.add(this._makeMcElem([6.5, y0 + 9, 8], [9.5, chTop, 8], {
          north: { tex: lTex, uv: [11, 1, 14, isHanging ? 12 : 4], opts: chOpts },
        }, opacity, { angle: ang, axis: 'y', origin: [8, 8, 8] }, { castShadow: false, receiveShadow: false }));
      }
      return grp;
    }

    // 16i. Chains, End Rods, Lightning Rods (+ Oxidized/Waxed Copper Variants), Regular Torches, Multi-Candle Clusters
    if (blockId === 'lightning_rod' || blockId.endsWith('_lightning_rod')) {
      const grp = new THREE.Group();
      const pow = !!b.powered || props.powered === 'true';
      const baseTex = blockId;
      const rodTex = pow ? 'lightning_rod_on' : baseTex;
      const opts = pow ? { emissive: 0xd8f8ff, emissiveIntensity: 0.85 } : {};
      const rodMesh = this._makeMcElementsMerged([
        {
          from: [7, 0, 7], to: [9, 12, 9],
          faces: {
            down:  { tex: rodTex, uv: [0, 4, 2, 6], opts },
            north: { tex: rodTex, uv: [0, 4, 2, 16], opts },
            south: { tex: rodTex, uv: [0, 4, 2, 16], opts },
            east:  { tex: rodTex, uv: [0, 4, 2, 16], opts },
            west:  { tex: rodTex, uv: [0, 4, 2, 16], opts },
          },
        },
        {
          from: [6, 12, 6], to: [10, 16, 10],
          faces: {
            up:    { tex: rodTex, uv: [0, 0, 4, 4], opts },
            down:  { tex: rodTex, uv: [0, 0, 4, 4], opts },
            north: { tex: rodTex, uv: [0, 0, 4, 4], opts },
            south: { tex: rodTex, uv: [0, 0, 4, 4], opts },
            east:  { tex: rodTex, uv: [0, 0, 4, 4], opts },
            west:  { tex: rodTex, uv: [0, 0, 4, 4], opts },
          },
        },
      ], opacity);
      grp.add(rodMesh);

      // Animated electric spark quads around the 4x4 copper bulb when powered!
      const sparksGrp = new THREE.Group();
      sparksGrp.position.set(0, 0.375, 0);
      sparksGrp.visible = pow && opacity > 0.3;
      const sparkMat = this._makeFullbrightMat(0xd8f8ff, { transparent: true, opacity: 0.92, depthWrite: false });
      const sparkOffsets = [
        [ 0.21,  0.04,  0.06],
        [-0.21, -0.02, -0.05],
        [ 0.05,  0.08, -0.21],
        [-0.06, -0.04,  0.21],
      ];
      for (let si = 0; si < sparkOffsets.length; si++) {
        const sp = new THREE.Mesh(this.geoCube, sparkMat);
        sp.scale.set(0.042, 0.11, 0.042);
        sp.position.set(sparkOffsets[si][0], sparkOffsets[si][1], sparkOffsets[si][2]);
        sp.userData.basePos = sparkOffsets[si];
        sp.renderOrder = 4;
        sparksGrp.add(sp);
      }
      grp.add(sparksGrp);
      grp.userData.lightningRodMesh = rodMesh;
      grp.userData.lightningRodBaseTex = baseTex;
      grp.userData.lightningSparks = sparksGrp;
      grp.userData.animated = pow;

      const f = b.facing || props.facing || 'up';
      if (f === 'down') grp.rotation.z = Math.PI;
      else if (f === 'east') grp.rotation.z = -Math.PI / 2;
      else if (f === 'west') grp.rotation.z = Math.PI / 2;
      else if (f === 'south') grp.rotation.x = Math.PI / 2;
      else if (f === 'north') grp.rotation.x = -Math.PI / 2;
      return grp;
    }
    if (blockId === 'end_rod') {
      const grp = new THREE.Group();
      const base = this._makeMcElem([6, 0, 6], [10, 1, 10], {
        up:    { tex: 'end_rod', uv: [2, 2, 6, 6] },
        down:  { tex: 'end_rod', uv: [2, 2, 6, 6] },
        north: { tex: 'end_rod', uv: [2, 6, 6, 7] },
        south: { tex: 'end_rod', uv: [2, 6, 6, 7] },
        east:  { tex: 'end_rod', uv: [2, 6, 6, 7] },
        west:  { tex: 'end_rod', uv: [2, 6, 6, 7] },
      }, opacity);
      const rodOpts = { emissive: 0xfff8e7, emissiveIntensity: 0.65 };
      const shaft = this._makeMcElem([7, 1, 7], [9, 16, 9], {
        up:    { tex: 'end_rod', uv: [2, 0, 4, 2], opts: rodOpts },
        down:  { tex: 'end_rod', uv: [2, 0, 4, 2], opts: rodOpts },
        north: { tex: 'end_rod', uv: [0, 0, 2, 15], opts: rodOpts },
        south: { tex: 'end_rod', uv: [0, 0, 2, 15], opts: rodOpts },
        east:  { tex: 'end_rod', uv: [0, 0, 2, 15], opts: rodOpts },
        west:  { tex: 'end_rod', uv: [0, 0, 2, 15], opts: rodOpts },
      }, opacity);
      grp.add(base, shaft);
      const f = b.facing || props.facing || 'up';
      if (f === 'down') grp.rotation.z = Math.PI;
      else if (f === 'east') grp.rotation.z = -Math.PI / 2;
      else if (f === 'west') grp.rotation.z = Math.PI / 2;
      else if (f === 'south') grp.rotation.x = Math.PI / 2;
      else if (f === 'north') grp.rotation.x = -Math.PI / 2;
      return grp;
    }
    if (shape === 'candle') {
      const grp = new THREE.Group();
      const cnt = Math.max(1, Math.min(4, Number(props.candles ?? 1)));
      const lit = props.lit === 'true' || !!b.lit;
      const cTex = faces[0] || blockId;
      const wickMat = this._makeColorMat(0x2a2420, { roughness: 0.95 });
      const flameMat = lit ? this._makeColorMat(0xffd166, { emissive: 0xff8c1a, emissiveIntensity: 1.0 }) : null;
      const layouts = {
        1: [[7, 7, 6]],
        2: [[5, 7, 6], [9, 6, 5]],
        3: [[5, 6, 5], [9, 6, 6], [7, 9, 3]],
        4: [[5, 5, 5], [9, 5, 6], [5, 9, 3], [9, 9, 5]],
      };
      const waxElems = [];
      const wickBoxes = [];
      const flameBoxes = [];
      for (const [cx, cz, ch] of layouts[cnt]) {
        waxElems.push({
          from: [cx, 0, cz], to: [cx + 2, ch, cz + 2],
          faces: {
            up:    { tex: cTex, uv: [0, 6, 2, 8] },
            down:  { tex: cTex, uv: [0, 14, 2, 16] },
            north: { tex: cTex, uv: [0, 14 - ch, 2, 14] },
            south: { tex: cTex, uv: [0, 14 - ch, 2, 14] },
            east:  { tex: cTex, uv: [0, 14 - ch, 2, 14] },
            west:  { tex: cTex, uv: [0, 14 - ch, 2, 14] },
          },
        });
        const x = (cx + 1) / 16 - 0.5;
        const z = (cz + 1) / 16 - 0.5;
        const h = ch / 16;
        wickBoxes.push({ w: 0.032, h: 0.075, d: 0.032, x, y: -0.5 + h + 0.035, z });
        if (lit) {
          flameBoxes.push({ w: 0.065, h: 0.11, d: 0.065, x, y: -0.5 + h + 0.12, z });
        }
      }
      // Merged 3-draw-call candle cluster: 1 wax mesh + 1 wick mesh + 1 optional flame mesh!
      grp.add(this._makeMcElementsMerged(waxElems, opacity));
      grp.add(new THREE.Mesh(this._mergeUnitBoxesGeo(wickBoxes, { cacheKey: `candle_wicks_${cnt}` }), wickMat));
      if (lit && flameMat && flameBoxes.length) {
        grp.add(new THREE.Mesh(this._mergeUnitBoxesGeo(flameBoxes, { cacheKey: `candle_flames_${cnt}` }), flameMat));
      }
      return grp;
    }
    if (shape === 'chain') {
      const grp = new THREE.Group();
      const chainOpts = { cutout: true, side: THREE.DoubleSide };
      grp.add(this._makeMcElem([6.5, 0, 8], [9.5, 16, 8], {
        north: { tex: 'chain', uv: [0, 0, 3, 16], opts: chainOpts },
      }, opacity, { angle: 45, axis: 'y', origin: [8, 8, 8] }, { castShadow: false, receiveShadow: false }));
      grp.add(this._makeMcElem([6.5, 0, 8], [9.5, 16, 8], {
        north: { tex: 'chain', uv: [3, 0, 6, 16], opts: chainOpts },
      }, opacity, { angle: -45, axis: 'y', origin: [8, 8, 8] }, { castShadow: false, receiveShadow: false }));
      if (props.axis === 'x') grp.rotation.z = Math.PI / 2;
      else if (props.axis === 'z') grp.rotation.x = Math.PI / 2;
      return grp;
    }
    if (shape === 'torch') {
      const grp = new THREE.Group();
      const isSoul = blockId.includes('soul');
      const isRs = blockId.includes('redstone');
      const lit = props.lit !== 'false' && b.lit !== false;
      const tTex = (isRs && !lit) ? 'redstone_torch_off' : faces[0];
      const tOpts = {
        cutout: true,
        ...(lit ? { emissive: isSoul ? 0x38bdf8 : (isRs ? 0xd91810 : 0xffa838), emissiveIntensity: 0.55 } : {}),
      };
      const torchMesh = this._makeMcElem([7, 0, 7], [9, 10, 9], {
        north: { tex: tTex, uv: [7, 6, 9, 16], opts: tOpts },
        south: { tex: tTex, uv: [7, 6, 9, 16], opts: tOpts },
        east:  { tex: tTex, uv: [7, 6, 9, 16], opts: tOpts },
        west:  { tex: tTex, uv: [7, 6, 9, 16], opts: tOpts },
        up:    { tex: tTex, uv: [7, 6, 9, 8],  opts: tOpts },
        down:  { tex: tTex, uv: [7, 14, 9, 16], opts: tOpts },
      }, opacity);
      if (blockId.includes('wall_')) {
        torchMesh.position.set(0, 0.22, 0.28);
        torchMesh.rotation.x = -Math.PI / 8;
        grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      }
      grp.add(torchMesh);
      return grp;
    }
    if (shape === 'rod') {
      return this._makeMcElem([6.5, 0, 6.5], [9.5, 16, 9.5], {
        up:    { tex: faces[0] }, down:  { tex: faces[0] },
        north: { tex: faces[0] }, south: { tex: faces[0] },
        east:  { tex: faces[0] }, west:  { tex: faces[0] },
      }, opacity);
    }

    // 16j. Anvil, Bed, Flower Pot, Skull, Cake, Sign, Campfire, Button, Enchanting Table, Stonecutter, End Portal Frame, Sculk Shrieker, Short Cubes, Cactus, Brewing Stand, Grindstone, Bell, Fluids!
    if (shape === 'anvil') {
      const grp = new THREE.Group();
      const topTex = blockId === 'chipped_anvil' ? 'chipped_anvil_top' : (blockId === 'damaged_anvil' ? 'damaged_anvil_top' : 'anvil_top');
      const aFaces = {
        up: { tex: 'anvil' }, down: { tex: 'anvil' },
        north: { tex: 'anvil' }, south: { tex: 'anvil' },
        east: { tex: 'anvil' }, west: { tex: 'anvil' },
      };
      grp.add(this._makeMcElem([2, 0, 2], [14, 4, 14], aFaces, opacity));
      grp.add(this._makeMcElem([3, 4, 4], [13, 5, 12], aFaces, opacity));
      grp.add(this._makeMcElem([4, 5, 6], [12, 10, 10], aFaces, opacity));
      grp.add(this._makeMcElem([0, 10, 3], [16, 16, 13], {
        ...aFaces,
        up: { tex: topTex, uv: [3, 0, 13, 16], rot: 90 },
      }, opacity));
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'button') {
      const grp = new THREE.Group();
      const bTex = faces[0];
      const btnPivot = new THREE.Group();
      btnPivot.position.set(0, -0.5, 0);
      const mesh = this._makeMcElem([5, 8, 6], [11, 10, 10], {
        up: { tex: bTex }, down: { tex: bTex },
        north: { tex: bTex }, south: { tex: bTex },
        east: { tex: bTex }, west: { tex: bTex },
      }, opacity);
      btnPivot.add(mesh);
      btnPivot.scale.y = (b.powered || props.powered === 'true') ? 0.5 : 1.0;
      const pivot = new THREE.Group();
      pivot.add(btnPivot);
      const opp = { north: 'south', south: 'north', east: 'west', west: 'east' };
      const att = b.attached || (props.face === 'ceiling' ? 'up' : (props.face === 'wall' ? (opp[props.facing] || 'north') : 'down'));
      this._applyAttachPivot(pivot, att, props.facing || null);
      grp.add(pivot);
      grp.userData.buttonMesh = btnPivot;
      return grp;
    }
    if (shape === 'item_frame' || blockId === 'item_frame' || blockId === 'glow_item_frame') {
      const grp = new THREE.Group();
      const isGlow = blockId === 'glow_item_frame';
      const hasItem = props.item !== undefined || props.has_item === 'true';
      const frame = this._buildItemFrameAssembly(isGlow, hasItem, props.item || 'diamond', Number(props.rotation || 0), opacity);
      frame.position.set(0, 0, -0.46875);
      grp.add(frame);
      const f = b.facing || props.facing || 'south';
      if (f === 'up') grp.rotation.x = -Math.PI / 2;
      else if (f === 'down') grp.rotation.x = Math.PI / 2;
      else if (f === 'north') grp.rotation.y = Math.PI;
      else if (f === 'east') grp.rotation.y = Math.PI / 2;
      else if (f === 'west') grp.rotation.y = -Math.PI / 2;
      else grp.rotation.y = 0;
      return grp;
    }
    if (shape === 'enchanting_table') {
      this._usedNeighbor = true;
      const grp = new THREE.Group();
      // W16-GL4: Single-draw-call Chunk Atlas base instead of 3-group _makeMcElem (3 -> 1 DC!)
      const etBaseElem = {
        from: [0, 0, 0], to: [16, 12, 16],
        faces: {
          up:    { tex: 'enchanting_table_top', uv: [0, 0, 16, 16] },
          down:  { tex: 'enchanting_table_bottom', uv: [0, 0, 16, 16] },
          north: { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
          south: { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
          east:  { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
          west:  { tex: 'enchanting_table_side', uv: [0, 4, 16, 16] },
        },
      };
      const etBaseGeo = this._buildAtlasMcElemsGeo('enchanting_table_base', [etBaseElem]);
      const etBaseMesh = etBaseGeo
        ? new THREE.Mesh(etBaseGeo, this._makeAtlasMat(opacity < 0.99 ? 3 : 1, opacity))
        : this._makeMcElem(etBaseElem.from, etBaseElem.to, etBaseElem.faces, opacity);
      etBaseMesh.castShadow = opacity > 0.4;
      etBaseMesh.receiveShadow = true;
      grp.add(etBaseMesh);
      // Track 2.5: Bobbing rotating open spellbook (Mojang entity/enchanting_table_book merged to 1 draw call!)
      const bookGrp = new THREE.Group();
      bookGrp.position.set(0, 0.56, 0);
      bookGrp.rotation.set(0.32, Math.PI / 4, 0);
      const bookInner = new THREE.Group();
      const opFx = opacity < 0.99 ? { transparent: true, opacity } : {};
      bookInner.add(this._entityTexBox(0.06, 0.04, 0.44, 'enchanting_book_spine', 0, 0, 0, opFx));
      const lCov = this._entityTexBox(0.28, 0.03, 0.44, 'enchanting_book_cover', -0.15, 0.03, 0, opFx);
      lCov.rotation.z = -0.22;
      const rCov = this._entityTexBox(0.28, 0.03, 0.44, 'enchanting_book_cover', 0.15, 0.03, 0, opFx);
      rCov.rotation.z = 0.22;
      const lPg = this._entityTexBox(0.24, 0.045, 0.38, 'enchanting_book_page', -0.135, 0.055, 0, opFx);
      lPg.rotation.z = -0.22;
      const rPg = this._entityTexBox(0.24, 0.045, 0.38, 'enchanting_book_page', 0.135, 0.055, 0, opFx);
      rPg.rotation.z = 0.22;
      bookInner.add(lCov, rCov, lPg, rPg);
      this._mergeEntityBoxesByMat(bookInner);
      bookGrp.add(bookInner);
      grp.add(bookGrp);
      grp.userData.enchantBook = bookGrp;

      // Check bookshelves within +/-2 XZ ring (dy 0..1) -> pooled cyan-white glyph particles (1 single Points draw call!)
      const shelfOffsets = [];
      if (posLookup) {
        for (let dx = -2; dx <= 2; dx++) {
          for (let dz = -2; dz <= 2; dz++) {
            if (Math.abs(dx) !== 2 && Math.abs(dz) !== 2) continue;
            for (let dy = 0; dy <= 1; dy++) {
              const nb = posLookup.get(posKey(bx + dx, by + dy, bz + dz));
              if (nb && (getMcId(nb) || nb.type) === 'bookshelf') {
                shelfOffsets.push([dx, dy + 0.2, dz]);
              }
            }
          }
        }
      }
      if (shelfOffsets.length > 0 && opacity > 0.3) {
        const count = Math.min(16, Math.max(6, shelfOffsets.length));
        const posArr = new Float32Array(count * 3);
        const seeds = [];
        for (let i = 0; i < count; i++) {
          const src = shelfOffsets[i % shelfOffsets.length];
          seeds.push({ sx: src[0], sy: src[1], sz: src[2], phase: i / count });
          posArr[i * 3] = src[0];
          posArr[i * 3 + 1] = src[1];
          posArr[i * 3 + 2] = src[2];
        }
        const gGeo = new THREE.BufferGeometry();
        gGeo.setAttribute('position', new THREE.BufferAttribute(posArr, 3));
        gGeo.userData.disposeGeo = true;
        let gMat = this._matCache.get('enchant_glyph_pts');
        if (!gMat) {
          gMat = new THREE.PointsMaterial({
            color: 0xa5f3fc,
            size: 0.14,
            sizeAttenuation: true,
            transparent: true,
            opacity: 0.92,
            depthWrite: false,
          });
          gMat.userData.shared = true;
          this._matCache.set('enchant_glyph_pts', gMat);
        }
        const pts = new THREE.Points(gGeo, gMat);
        pts.renderOrder = 4;
        grp.add(pts);
        grp.userData.enchantGlyphs = { points: pts, seeds };
      }
      grp.userData.animated = true;
      return grp;
    }
    if (shape === 'stonecutter') {
      const grp = new THREE.Group();
      grp.add(this._makeMcElem([0, 0, 0], [16, 9, 16], {
        up:    { tex: 'stonecutter_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'stonecutter_bottom', uv: [0, 0, 16, 16] },
        north: { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
        south: { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
        east:  { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
        west:  { tex: 'stonecutter_side', uv: [0, 7, 16, 16] },
      }, opacity));
      grp.add(this._makeMcElem([1, 9, 8], [15, 16, 8], {
        north: { tex: 'stonecutter_saw', uv: [1, 9, 15, 16], opts: { cutout: true, side: THREE.DoubleSide } },
      }, opacity, null, { castShadow: false, receiveShadow: false }));
      grp.rotation.y = FACING_NORTH_YAW[props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'end_portal_frame' || blockId === 'end_portal_frame') {
      const grp = new THREE.Group();
      const hasEye = props.eye === 'true' || props.eye === true || b.eye === true;
      grp.add(this._makeMcElem([0, 0, 0], [16, 13, 16], {
        up:    { tex: 'end_portal_frame_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'end_stone', uv: [0, 0, 16, 16] },
        north: { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
        south: { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
        east:  { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
        west:  { tex: 'end_portal_frame_side', uv: [0, 3, 16, 16] },
      }, opacity));
      if (hasEye) {
        grp.add(this._makeMcElem([4, 13, 4], [12, 16, 12], {
          up:    { tex: 'end_portal_frame_eye', uv: [0, 0, 16, 16] },
          north: { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
          south: { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
          east:  { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
          west:  { tex: 'end_portal_frame_eye', uv: [0, 10, 16, 16] },
        }, opacity));
      }
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'sculk_shrieker') {
      const canSummon = !!b.can_summon || props.can_summon === 'true';
      const shrieking = !!b.shrieking || props.shrieking === 'true';
      const innerTex = canSummon ? 'sculk_shrieker_can_summon_inner_top' : 'sculk_shrieker_inner_top';
      const em = shrieking ? { emissive: 0x06b6d4, emissiveIntensity: 0.36 } : {};
      const co = { cutout: true };
      const coEm = { cutout: true, ...em };
      const mesh = this._makeMcElementsMerged([
        {
          from: [0, 0, 0], to: [16, 8, 16],
          faces: {
            up:    { tex: 'sculk_shrieker_top', uv: [0, 0, 16, 16], opts: coEm },
            down:  { tex: 'sculk_shrieker_bottom', uv: [0, 0, 16, 16] },
            north: { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: co },
            south: { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: co },
            east:  { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: co },
            west:  { tex: 'sculk_shrieker_side', uv: [0, 8, 16, 16], opts: co },
          },
        },
        {
          from: [1, 8, 1], to: [15, 16, 15],
          faces: {
            up:    { tex: innerTex, uv: [1, 1, 15, 15], opts: coEm },
            north: { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: coEm },
            south: { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: coEm },
            east:  { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: coEm },
            west:  { tex: 'sculk_shrieker_side', uv: [1, 0, 15, 8], opts: coEm },
          },
        },
      ], opacity);
      if (!shrieking) return mesh;
      // Rising translucent cyan soul rings when shrieking === true!
      const grp = new THREE.Group();
      grp.add(mesh);
      const rings = [];
      for (let ri = 0; ri < 2; ri++) {
        const rGeo = new THREE.RingGeometry(0.18, 0.30, 16);
        rGeo.rotateX(-Math.PI / 2);
        rGeo.userData.disposeGeo = true;
        const rMat = new THREE.MeshBasicMaterial({
          color: 0x22d3ee,
          transparent: true,
          opacity: 0.72 * opacity,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const rm = new THREE.Mesh(rGeo, rMat);
        rm.position.set(0, 0.15 + ri * 0.45, 0);
        rm.renderOrder = 4;
        rm.userData.phase = ri * 0.5;
        grp.add(rm);
        rings.push(rm);
      }
      grp.userData.shriekerRings = rings;
      grp.userData.animated = true;
      return grp;
    }
    if (shape === 'short_cube') {
      const topTex = (blockId === 'farmland' && Number(props.moisture ?? 0) > 0) ? 'farmland_moist' : faces[2];
      return this._makeMcElem([0, 0, 0], [16, 15, 16], {
        up:    { tex: topTex, uv: [0, 0, 16, 16] },
        down:  { tex: faces[3], uv: [0, 0, 16, 16] },
        north: { tex: faces[5], uv: [0, 1, 16, 16] },
        south: { tex: faces[4], uv: [0, 1, 16, 16] },
        east:  { tex: faces[0], uv: [0, 1, 16, 16] },
        west:  { tex: faces[1], uv: [0, 1, 16, 16] },
      }, opacity);
    }
    if (shape === 'cactus') {
      return this._makeMcElem([1, 0, 1], [15, 16, 15], {
        up:    { tex: 'cactus_top', uv: [1, 1, 15, 15] },
        down:  { tex: 'cactus_bottom', uv: [1, 1, 15, 15] },
        north: { tex: 'cactus_side', uv: [1, 0, 15, 16] },
        south: { tex: 'cactus_side', uv: [1, 0, 15, 16] },
        east:  { tex: 'cactus_side', uv: [1, 0, 15, 16] },
        west:  { tex: 'cactus_side', uv: [1, 0, 15, 16] },
      }, opacity);
    }
    if (shape === 'brewing_stand') {
      const grp = new THREE.Group();
      const inv = this._invByPos.get(posKey(bx, by, bz));
      const isBrewActive = (b.brew_time | 0) > 0 || (b.fuel | 0) > 0 || (inv && ((inv.brew_time | 0) > 0 || (inv.fuel | 0) > 0));
      // Official Mojang 1.21.4 block/brewing_stand.json 3-pad tripod + rod + 3 arms merged into ONE mesh!
      const rodOpts = isBrewActive ? { cutout: true, emissive: 0xff8c1a, emissiveIntensity: 0.72 } : { cutout: true };
      const armOpts = { cutout: true, side: THREE.DoubleSide };
      const tripodPads = [
        { from: [9, 0, 5], to: [15, 2, 11], ud: [9, 5, 15, 11], ns: [9, 14, 15, 16], ew: [5, 14, 11, 16] },
        { from: [1, 0, 1], to: [7, 2, 7],   ud: [1, 1, 7, 7],   ns: [1, 14, 7, 16],  ew: [1, 14, 7, 16] },
        { from: [1, 0, 9], to: [7, 2, 15],  ud: [1, 9, 7, 15],  ns: [1, 14, 7, 16],  ew: [9, 14, 15, 16] },
      ];
      const elems = tripodPads.map((pad) => ({
        from: pad.from, to: pad.to,
        faces: {
          up:    { tex: 'brewing_stand_base', uv: pad.ud },
          down:  { tex: 'brewing_stand_base', uv: pad.ud },
          north: { tex: 'brewing_stand_base', uv: pad.ns },
          south: { tex: 'brewing_stand_base', uv: pad.ns },
          east:  { tex: 'brewing_stand_base', uv: pad.ew },
          west:  { tex: 'brewing_stand_base', uv: pad.ew },
        },
      }));
      elems.push({
        from: [7, 0, 7], to: [9, 14, 9],
        faces: {
          up:    { tex: 'brewing_stand', uv: [7, 7, 9, 9], opts: rodOpts },
          down:  { tex: 'brewing_stand', uv: [7, 7, 9, 9], opts: rodOpts },
          north: { tex: 'brewing_stand', uv: [7, 2, 9, 16], opts: rodOpts },
          south: { tex: 'brewing_stand', uv: [7, 2, 9, 16], opts: rodOpts },
          east:  { tex: 'brewing_stand', uv: [7, 2, 9, 16], opts: rodOpts },
          west:  { tex: 'brewing_stand', uv: [7, 2, 9, 16], opts: rodOpts },
        },
      });
      const armAngles = [0, 135, 225];
      for (let i = 0; i < 3; i++) {
        elems.push({
          from: [8, 0, 8], to: [16, 16, 8],
          elemRot: { angle: armAngles[i], axis: 'y', origin: [8, 8, 8] },
          faces: { south: { tex: 'brewing_stand', uv: [8, 0, 16, 16], opts: armOpts } },
        });
      }
      grp.add(this._makeMcElementsMerged(elems, opacity));

      // Potion bottles with translucent glass flask + colored liquid core + wooden cork!
      const slotItems = [null, null, null];
      if (inv && Array.isArray(inv.slots)) {
        for (let i = 0; i < inv.slots.length; i++) {
          const st = inv.slots[i];
          const si = st?.slot !== undefined ? Number(st.slot) : i;
          if (si >= 0 && si < 3 && (st?.count || 0) > 0) slotItems[si] = String(st.item || 'potion').toLowerCase();
        }
      }
      const bottleSlots = [
        { key: 'has_bottle_0', cx: 12, cz: 8, fallbackCol: 0x3b82f6 },
        { key: 'has_bottle_1', cx: 4,  cz: 4, fallbackCol: 0xec4899 },
        { key: 'has_bottle_2', cx: 4,  cz: 12, fallbackCol: 0x22d3ee },
      ];
      for (let i = 0; i < 3; i++) {
        const hasBottle = props[bottleSlots[i].key] === 'true' || !!slotItems[i];
        if (!hasBottle) continue;
        const { cx, cz, fallbackCol } = bottleSlots[i];
        const px = cx / 16 - 0.5, pz = cz / 16 - 0.5;
        const itemStr = slotItems[i] || '';
        const liqHex = itemStr.includes('glass_bottle') ? null
          : itemStr.includes('healing') || itemStr.includes('strength') ? 0xef4444
          : itemStr.includes('fire') ? 0xf97316
          : itemStr.includes('night') ? 0x3b82f6
          : itemStr.includes('swift') ? 0x38bdf8
          : itemStr.includes('poison') || itemStr.includes('leap') ? 0x22c55e
          : fallbackCol;
        if (liqHex !== null) {
          const core = new THREE.Mesh(this.geoCube, this._makeColorMat(liqHex, {
            emissive: liqHex, emissiveIntensity: 0.28, roughness: 0.35, opacity: Math.min(opacity, 0.92),
          }));
          core.scale.set(0.15, 0.18, 0.15);
          core.position.set(px, -0.24, pz);
          grp.add(core);
        }
        const bGlass = this._makeColorMat(0xdbeafe, { transparent: true, opacity: Math.min(opacity, 0.42), roughness: 0.18, depthWrite: false });
        const body = new THREE.Mesh(this.geoCube, bGlass);
        body.scale.set(0.22, 0.26, 0.22);
        body.position.set(px, -0.22, pz);
        body.renderOrder = 2;
        const neck = new THREE.Mesh(this.geoCube, bGlass);
        neck.scale.set(0.10, 0.12, 0.10);
        neck.position.set(px, -0.04, pz);
        neck.renderOrder = 2;
        const cork = new THREE.Mesh(this.geoCube, this._makeColorMat(0x9a6b3e, { roughness: 0.85, opacity }));
        cork.scale.set(0.08, 0.05, 0.08);
        cork.position.set(px, 0.04, pz);
        grp.add(body, neck, cork);
      }
      if (isBrewActive) {
        // Active Brewing Stand rising amber/cyan bubbles above glowing blaze rod!
        const bubbles = [];
        const bCols = [0xffa938, 0x38bdf8, 0xf59e0b];
        const bPos = [[-0.08, 0.06], [0.09, -0.05], [0.01, 0.08]];
        for (let bi = 0; bi < 3; bi++) {
          const bm = new THREE.Mesh(this.geoCube, this._makeFullbrightMat(bCols[bi], { transparent: true, opacity: 0.78 * opacity, depthWrite: false }));
          bm.scale.setScalar(0.065);
          bm.position.set(bPos[bi][0], 0.25 + bi * 0.14, bPos[bi][1]);
          bm.renderOrder = 4;
          bm.userData.phase = bi * 0.33;
          bm.userData.bx = bPos[bi][0];
          bm.userData.bz = bPos[bi][1];
          grp.add(bm);
          bubbles.push(bm);
        }
        grp.userData.brewBubbles = bubbles;
        grp.userData.animated = true;
      }
      return grp;
    }
    if (shape === 'grindstone') {
      const grp = new THREE.Group();
      const woodFaces = {
        up: { tex: 'dark_oak_planks' }, down: { tex: 'dark_oak_planks' },
        north: { tex: 'dark_oak_planks' }, south: { tex: 'dark_oak_planks' },
        east: { tex: 'dark_oak_planks' }, west: { tex: 'dark_oak_planks' },
      };
      const stoneFaces = {
        up: { tex: 'stone' }, down: { tex: 'stone' },
        north: { tex: 'stone' }, south: { tex: 'stone' },
        east: { tex: 'stone' }, west: { tex: 'stone' },
      };
      const inner = this._makeMcElementsMerged([
        {
          from: [4, 4, 2], to: [12, 16, 14],
          faces: {
            up:    { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
            down:  { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
            north: { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
            south: { tex: 'grindstone_round', uv: [0, 0, 8, 12] },
            east:  { tex: 'grindstone_side',  uv: [0, 0, 12, 12] },
            west:  { tex: 'grindstone_side',  uv: [0, 0, 12, 12] },
          },
        },
        { from: [2, 0, 6],  to: [4, 7, 10],   faces: stoneFaces },
        { from: [12, 0, 6], to: [14, 7, 10],  faces: stoneFaces },
        { from: [2, 7, 6],  to: [4, 12, 10],  faces: woodFaces },
        { from: [12, 7, 6], to: [14, 12, 10], faces: woodFaces },
      ], opacity);
      const face = props.face || 'floor';
      if (face === 'ceiling') inner.rotation.x = Math.PI;
      else if (face === 'wall') inner.rotation.x = Math.PI / 2;
      grp.add(inner);
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'bell') {
      const bellFaces = {
        up:    { tex: 'bell_top', uv: [0, 0, 16, 16] },
        down:  { tex: 'bell_bottom', uv: [0, 0, 16, 16] },
        north: { tex: 'bell_side', uv: [0, 0, 16, 16] },
        south: { tex: 'bell_side', uv: [0, 0, 16, 16] },
        east:  { tex: 'bell_side', uv: [0, 0, 16, 16] },
        west:  { tex: 'bell_side', uv: [0, 0, 16, 16] },
      };
      const stoneFaces = {
        up: { tex: 'stone' }, down: { tex: 'stone' },
        north: { tex: 'stone' }, south: { tex: 'stone' },
        east: { tex: 'stone' }, west: { tex: 'stone' },
      };
      const woodFaces = {
        up: { tex: 'dark_oak_planks' }, down: { tex: 'dark_oak_planks' },
        north: { tex: 'dark_oak_planks' }, south: { tex: 'dark_oak_planks' },
        east: { tex: 'dark_oak_planks' }, west: { tex: 'dark_oak_planks' },
      };
      const elems = [
        { from: [5, 4.5, 5], to: [11, 11.5, 11], faces: bellFaces },
        { from: [4, 2.5, 4], to: [12, 4.5, 12],  faces: bellFaces },
      ];
      const att = props.attachment || 'floor';
      if (att === 'ceiling') {
        elems.push({ from: [7, 11.5, 7], to: [9, 16, 9], faces: woodFaces });
      } else if (att === 'single_wall') {
        elems.push({ from: [0, 11.5, 7], to: [13, 13.5, 9], faces: woodFaces });
      } else if (att === 'double_wall') {
        elems.push({ from: [0, 11.5, 7], to: [16, 13.5, 9], faces: woodFaces });
      } else {
        elems.push(
          { from: [0, 11.5, 7],   to: [16, 13.5, 9],   faces: woodFaces },
          { from: [0, 0, 6.5],    to: [2.5, 13.5, 9.5], faces: stoneFaces },
          { from: [13.5, 0, 6.5], to: [16, 13.5, 9.5],  faces: stoneFaces },
        );
      }
      const isRinging = !!b.powered || props.powered === 'true' || !!b.ringing || props.ringing === 'true';
      if (isRinging) {
        const grp = new THREE.Group();
        const frameElems = elems.slice(2);
        if (frameElems.length) grp.add(this._makeMcElementsMerged(frameElems, opacity));
        const bellPivot = new THREE.Group();
        const py = 11.5 / 16 - 0.5;
        bellPivot.position.set(0, py, 0);
        const bellBody = this._makeMcElementsMerged(elems.slice(0, 2), opacity);
        bellBody.position.set(0, -py, 0);
        bellPivot.add(bellBody);
        grp.add(bellPivot);
        grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
        grp.userData.bellPivot = bellPivot;
        grp.userData.animated = true;
        return grp;
      }
      const mesh = this._makeMcElementsMerged(elems, opacity);
      mesh.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return mesh;
    }
    if (shape === 'camp') {
      const isSoul = blockId.includes('soul');
      const isLit = props.lit !== 'false' && b.lit !== false;
      const logTex = isLit ? (isSoul ? 'soul_campfire_log_lit' : 'campfire_log_lit') : 'campfire_log';
      const emberOpts = isLit ? { emissive: isSoul ? 0x06b6d4 : 0xea580c, emissiveIntensity: 0.28 } : {};
      const xLogFaces = {
        up:    { tex: logTex, uv: [0, 0, 16, 4], opts: emberOpts },
        down:  { tex: 'campfire_log', uv: [0, 0, 16, 4] },
        north: { tex: logTex, uv: [0, 0, 16, 4], opts: emberOpts },
        south: { tex: logTex, uv: [0, 0, 16, 4], opts: emberOpts },
        east:  { tex: 'campfire_log', uv: [0, 4, 4, 8] },
        west:  { tex: 'campfire_log', uv: [0, 4, 4, 8] },
      };
      const zLogFaces = {
        up:    { tex: logTex, uv: [0, 0, 16, 4], rot: 90, opts: emberOpts },
        down:  { tex: 'campfire_log', uv: [0, 0, 16, 4], rot: 90 },
        east:  { tex: logTex, uv: [0, 0, 16, 4], opts: emberOpts },
        west:  { tex: logTex, uv: [0, 0, 16, 4], opts: emberOpts },
        north: { tex: 'campfire_log', uv: [0, 4, 4, 8] },
        south: { tex: 'campfire_log', uv: [0, 4, 4, 8] },
      };
      const elems = [
        { from: [0, 0, 1],  to: [16, 4, 5],  faces: xLogFaces },
        { from: [0, 0, 11], to: [16, 4, 15], faces: xLogFaces },
        { from: [1, 3, 0],  to: [5, 7, 16],  faces: zLogFaces },
        { from: [11, 3, 0], to: [15, 7, 16], faces: zLogFaces },
      ];
      if (isLit) {
        const fTex = isSoul ? 'soul_campfire_fire' : 'campfire_fire';
        const fOpts = { cutout: true, side: THREE.DoubleSide, emissive: isSoul ? 0x22d3ee : 0xff7b1c, emissiveIntensity: 0.7 };
        elems.push(
          { from: [2, 3, 8], to: [14, 15.5, 8], elemRot: { angle: 45, axis: 'y', origin: [8, 9, 8] }, faces: { north: { tex: fTex, uv: [0, 0, 16, 16], opts: fOpts } } },
          { from: [2, 3, 8], to: [14, 15.5, 8], elemRot: { angle: -45, axis: 'y', origin: [8, 9, 8] }, faces: { north: { tex: fTex, uv: [0, 0, 16, 16], opts: fOpts } } },
        );
      }
      const mesh = this._makeMcElementsMerged(elems, opacity);
      mesh.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return mesh;
    }
    if (shape === 'sign') {
      const grp = new THREE.Group();
      const isBanner = blockId.endsWith('_banner');
      const isWall = blockId.includes('wall_');
      const isHanging = blockId.includes('hanging_sign');
      const wTex = faces[0] || 'oak_planks';
      const wFaces = {
        up: { tex: wTex }, down: { tex: wTex },
        north: { tex: wTex }, south: { tex: wTex },
        east: { tex: wTex }, west: { tex: wTex },
      };
      if (isBanner) {
        const col = blockId.replace(/_wall_banner$/, '').replace(/_banner$/, '');
        const cTex = `${col}_wool`;
        const oakFaces = {
          up: { tex: 'oak_planks' }, down: { tex: 'oak_planks' },
          north: { tex: 'oak_planks' }, south: { tex: 'oak_planks' },
          east: { tex: 'oak_planks' }, west: { tex: 'oak_planks' },
        };
        const rawPats = Array.isArray(b.block_entity?.patterns)
          ? b.block_entity.patterns
          : (Array.isArray(b.patterns) ? b.patterns : []);
        const effectivePats = (b.ominous || props.ominous === 'true') && !rawPats.length
          ? [{ pattern: 'border', color: 'gray' }, { pattern: 'ominous', color: 'black' }]
          : rawPats;

        if (isWall) {
          grp.add(this._makeMcElem([1, 12.5, 13.5], [15, 14.5, 15.5], oakFaces, opacity));
        } else {
          grp.add(this._makeMcElementsMerged([
            { from: [7.2, 0, 7.2], to: [8.8, 16, 8.8], faces: oakFaces },
            { from: [1, 14, 7.2],  to: [15, 15.6, 8.8], faces: oakFaces },
          ], opacity));
        }
        if (effectivePats.length > 0) {
          const patMat = this._getBannerPatternMat(col, effectivePats);
          const cloth = new THREE.Mesh(this.geoCube, patMat);
          if (isWall) {
            cloth.scale.set(13 / 16, 13.5 / 16, 1 / 16);
            cloth.position.set(0, 6.75 / 16 - 0.5, 14.5 / 16 - 0.5);
          } else {
            cloth.scale.set(13 / 16, 12.8 / 16, 1 / 16);
            cloth.position.set(0, 8.4 / 16 - 0.5, 9.3 / 16 - 0.5);
          }
          cloth.castShadow = opacity > 0.4;
          cloth.receiveShadow = true;
          grp.add(cloth);
        } else {
          const cFaces = {
            up: { tex: cTex }, down: { tex: cTex },
            north: { tex: cTex }, south: { tex: cTex },
            east: { tex: cTex }, west: { tex: cTex },
          };
          grp.add(this._makeMcElem(isWall ? [1.5, 0, 14] : [1.5, 2, 8.8], isWall ? [14.5, 13.5, 15] : [14.5, 14.8, 9.8], cFaces, opacity));
        }
      } else {
        const elems = [];
        let frontQuad = null;
        let backQuad = null;
        if (isHanging) {
          const chainFaces = {
            up: { tex: 'iron_block' }, down: { tex: 'iron_block' },
            north: { tex: 'iron_block' }, south: { tex: 'iron_block' },
            east: { tex: 'iron_block' }, west: { tex: 'iron_block' },
          };
          elems.push({ from: [1, 0, 7], to: [15, 10, 9], faces: wFaces });
          if (isWall) {
            elems.push(
              { from: [0, 14, 6], to: [16, 16, 10], faces: wFaces },
              { from: [2.5, 10, 7.4], to: [3.7, 14, 8.6], faces: chainFaces },
              { from: [12.3, 10, 7.4], to: [13.5, 14, 8.6], faces: chainFaces },
            );
          } else if (props.attached === 'true') {
            elems.push(
              { from: [5.2, 10, 7.4], to: [6.4, 16, 8.6], elemRot: { angle: -24, axis: 'z', origin: [8, 16, 8] }, faces: chainFaces },
              { from: [9.6, 10, 7.4], to: [10.8, 16, 8.6], elemRot: { angle: 24, axis: 'z', origin: [8, 16, 8] }, faces: chainFaces },
            );
          } else {
            elems.push(
              { from: [2.5, 10, 7.4], to: [3.7, 16, 8.6], faces: chainFaces },
              { from: [12.3, 10, 7.4], to: [13.5, 16, 8.6], faces: chainFaces },
            );
          }
          frontQuad = { w: 13 / 16, h: 9 / 16, y: 5 / 16 - 0.5, z: 9.15 / 16 - 0.5, ry: 0 };
          backQuad = { w: 13 / 16, h: 9 / 16, y: 5 / 16 - 0.5, z: 6.85 / 16 - 0.5, ry: Math.PI };
        } else if (isWall) {
          elems.push({ from: [1, 4.5, 14], to: [15, 11.5, 15.8], faces: wFaces });
          frontQuad = { w: 13.4 / 16, h: 6.6 / 16, y: 8 / 16 - 0.5, z: 13.85 / 16 - 0.5, ry: Math.PI };
        } else {
          elems.push(
            { from: [7.1, 0, 7.1], to: [8.9, 9, 8.9], faces: wFaces },
            { from: [1, 9, 7.2], to: [15, 16, 8.8], faces: wFaces },
          );
          frontQuad = { w: 13.4 / 16, h: 6.6 / 16, y: 12.5 / 16 - 0.5, z: 8.95 / 16 - 0.5, ry: 0 };
          backQuad = { w: 13.4 / 16, h: 6.6 / 16, y: 12.5 / 16 - 0.5, z: 7.05 / 16 - 0.5, ry: Math.PI };
        }
        grp.add(this._makeMcElementsMerged(elems, opacity));

        // Rendered 4-line Sign Text (front & optional back, honoring dyeColor + glowing ink!)
        const fData = b.block_entity?.front_text || b.front_text || (Array.isArray(b.text) ? { messages: b.text } : (b.sign_text ? { messages: Array.isArray(b.sign_text) ? b.sign_text : String(b.sign_text).split('\n') } : null));
        if (fData && frontQuad) {
          const tMat = this._getSignTextMat(fData, fData.color || b.dye_color, !!(fData.has_glowing_text || fData.is_glowing_text || b.is_glowing_text));
          if (tMat) {
            const tm = new THREE.Mesh(this.geoFirePlane, tMat);
            tm.scale.set(frontQuad.w, frontQuad.h, 1);
            tm.position.set(0, frontQuad.y, frontQuad.z);
            tm.rotation.y = frontQuad.ry;
            tm.renderOrder = 3;
            grp.add(tm);
          }
        }
        const bData = b.block_entity?.back_text || b.back_text;
        if (bData && backQuad) {
          const bMat = this._getSignTextMat(bData, bData.color, !!(bData.has_glowing_text || bData.is_glowing_text));
          if (bMat) {
            const bm = new THREE.Mesh(this.geoFirePlane, bMat);
            bm.scale.set(backQuad.w, backQuad.h, 1);
            bm.position.set(0, backQuad.y, backQuad.z);
            bm.rotation.y = backQuad.ry;
            bm.renderOrder = 3;
            grp.add(bm);
          }
        }
      }
      if (!isWall && props.rotation !== undefined) {
        const rotSteps = Number(props.rotation) || 0;
        grp.rotation.y = Math.PI - (rotSteps * Math.PI) / 8;
      } else {
        grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      }
      return grp;
    }
    if (shape === 'fluid' || blockId === 'bubble_column') {
      this._usedNeighbor = true;
      const isBubble = blockId === 'bubble_column';
      const isLava = blockId === 'lava';
      const lvl = isBubble ? 0 : Math.max(0, Math.min(15, Number(b.level ?? props.level ?? 0)));
      const getSameFluidAt = (x, y, z) => {
        if (!posLookup || y < this.xray.minY || y > this.xray.maxY) return null;
        const nb = posLookup.get(posKey(x, y, z));
        if (!nb) return null;
        const match = isLava
          ? nb.type === 'lava'
          : (nb.type === 'water' || nb.type === 'bubble_column' || nb.waterlogged === true || nb.props?.waterlogged === 'true');
        return match ? nb : null;
      };
      const cellFluidHeight = (nb) => {
        if (!nb) return 0;
        if (nb.type === 'bubble_column') return 1.0;
        if (nb.type !== 'water' && nb.type !== 'lava') return 8 / 9; // waterlogged block
        const nl = Math.max(0, Math.min(15, Number(nb.level ?? nb.props?.level ?? 0)));
        if (nl >= 8) return 1.0;
        return Math.max(1 / 9, (8 - nl) / 9);
      };
      const aboveSame = !!getSameFluidAt(bx, by + 1, bz);
      const isFullCol = isBubble || aboveSame || lvl >= 8;

      // Vanilla Minecraft 4-corner averaged fluid heights (source blocks weighted 10x, 1.0 if fluid above any of the 4 cells!)
      const cornerHeight = (cx, cz) => {
        let sum = 0;
        let weight = 0;
        for (let dx = -1; dx <= 0; dx++) {
          for (let dz = -1; dz <= 0; dz++) {
            const nx = cx + dx;
            const nz = cz + dz;
            if (getSameFluidAt(nx, by + 1, nz)) return 1.0;
            const nb = getSameFluidAt(nx, by, nz);
            if (nb) {
              const nh = cellFluidHeight(nb);
              if (nh >= 0.88) { sum += nh * 10; weight += 10; }
              else { sum += nh; weight += 1; }
            } else if (!isSolidAt(nx, by, nz)) {
              weight += 1;
            }
          }
        }
        return weight > 0 ? Math.max(0.08, Math.min(1.0, sum / weight)) : cellFluidHeight(b);
      };

      const hNW = isFullCol ? 1.0 : cornerHeight(bx, bz);
      const hNE = isFullCol ? 1.0 : cornerHeight(bx + 1, bz);
      const hSW = isFullCol ? 1.0 : cornerHeight(bx, bz + 1);
      const hSE = isFullCol ? 1.0 : cornerHeight(bx + 1, bz + 1);

      const positions = [];
      const normals = [];
      const uvs = [];
      const colors = [];
      const pushQuad = (p0, p1, p2, p3, nx, ny, nz, u0, v0, u1, v1, shade) => {
        const pts = [p0, p1, p2, p0, p2, p3];
        const tcs = [[u0, v0], [u1, v0], [u1, v1], [u0, v0], [u1, v1], [u0, v1]];
        for (let i = 0; i < 6; i++) {
          positions.push(pts[i][0], pts[i][1], pts[i][2]);
          normals.push(nx, ny, nz);
          uvs.push(tcs[i][0], tcs[i][1]);
          colors.push(shade, shade, shade);
        }
      };

      const y0 = -0.5;
      const yNW = hNW - 0.5, yNE = hNE - 0.5, ySW = hSW - 0.5, ySE = hSE - 0.5;

      // Top sloped quad (CCW looking down from +Y: NW -> SW -> SE -> NE)
      if (!aboveSame && !(isFullCol && isFullOpaqueAt && isFullOpaqueAt(bx, by + 1, bz))) {
        const vNW = [-0.5, yNW, -0.5], vNE = [0.5, yNE, -0.5], vSW = [-0.5, ySW, 0.5], vSE = [0.5, ySE, 0.5];
        // Compute sloped face normal
        const e1x = 1, e1y = yNE - yNW, e1z = 0;
        const e2x = 0, e2y = ySW - yNW, e2z = 1;
        let nnx = e2y * e1z - e2z * e1y;
        let nny = e2z * e1x - e2x * e1z;
        let nnz = e2x * e1y - e2y * e1x;
        const nLen = Math.hypot(nnx, nny, nnz) || 1;
        nnx /= nLen; nny /= nLen; nnz /= nLen;
        pushQuad(vNW, vSW, vSE, vNE, nnx, nny, nnz, 0, 0, 1, 1, 1.0);
      }
      // Bottom quad (CCW looking up from -Y)
      if (!getSameFluidAt(bx, by - 1, bz) && !(isFullOpaqueAt && isFullOpaqueAt(bx, by - 1, bz))) {
        pushQuad([-0.5, y0, 0.5], [-0.5, y0, -0.5], [0.5, y0, -0.5], [0.5, y0, 0.5], 0, -1, 0, 0, 0, 1, 1, 0.78);
      }
      // Tapered side quads + inter-level step emission whenever selfEdgeY > neighborEdgeY!
      const sideSpecs = [
        // [dx, dz, xA, zA, hA, xB, zB, hB, nx, nz, shade] (A -> B in CCW looking from outside)
        [0, -1,  0.5, -0.5, hNE, -0.5, -0.5, hNW,  0, -1, 0.92], // north (-Z)
        [0,  1, -0.5,  0.5, hSW,  0.5,  0.5, hSE,  0,  1, 0.92], // south (+Z)
        [1,  0,  0.5,  0.5, hSE,  0.5, -0.5, hNE,  1,  0, 0.86], // east  (+X)
        [-1, 0, -0.5, -0.5, hNW, -0.5,  0.5, hSW, -1,  0, 0.86], // west  (-X)
      ];
      for (const [sdx, sdz, xA, zA, hA, xB, zB, hB, snx, snz, shade] of sideSpecs) {
        const nx = bx + sdx;
        const nz = bz + sdz;
        if (isFullOpaqueAt && isFullOpaqueAt(nx, by, nz)) continue;
        const nb = getSameFluidAt(nx, by, nz);
        let yBot = 0;
        if (nb) {
          const nbFull = !!getSameFluidAt(nx, by + 1, nz) || nb.type === 'bubble_column' || Number(nb.level ?? nb.props?.level ?? 0) >= 8;
          const nbH = nbFull ? 1.0 : cellFluidHeight(nb);
          const selfMaxH = Math.max(hA, hB);
          if (selfMaxH <= nbH + 0.005) continue;
          // Emit only the exposed vertical step above neighbor's fluid surface (closes cracks with zero double-blending!)
          yBot = Math.min(nbH, Math.min(hA, hB));
        }
        const yb = yBot - 0.5;
        const yTopA = Math.max(yBot, hA) - 0.5;
        const yTopB = Math.max(yBot, hB) - 0.5;
        const vTop = 1 - Math.max(hA, hB);
        const vBot = 1 - yBot;
        pushQuad([xA, yb, zA], [xB, yb, zB], [xB, yTopB, zB], [xA, yTopA, zA], snx, 0, snz, 0, vBot, 1, vTop, shade);
      }

      const hasFaces = positions.length > 0;
      if (!hasFaces && !isBubble) return null;
      let waterMesh = null;
      if (hasFaces) {
        const fGeo = new THREE.BufferGeometry();
        fGeo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
        fGeo.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
        fGeo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
        fGeo.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
        fGeo.userData.disposeGeo = true;
        const fTex = isLava ? 'lava' : 'water';
        const fMat = this._makeStdMat(fTex, isBubble ? Math.min(opacity, 0.72) : opacity, {
          vertexColors: true,
          side: isLava ? THREE.FrontSide : THREE.DoubleSide,
          ...(isLava ? { emissive: 0xff6a00, emissiveIntensity: 0.35 } : {}),
        });
        waterMesh = new THREE.Mesh(fGeo, fMat);
        waterMesh.castShadow = false;
        waterMesh.receiveShadow = false;
        if (!isLava) waterMesh.renderOrder = 2;
      }
      if (!isBubble) return waterMesh;
      const grp = new THREE.Group();
      if (waterMesh) grp.add(waterMesh);
      const bMat = this._makeColorMat(0xd9f6ff, {
        emissive: 0x7dd3fc,
        emissiveIntensity: 0.35,
        transparent: true,
        opacity: 0.68,
        roughness: 0.2,
        depthWrite: false,
      });
      // W17-GL4: Merge all 4 bubble column dots into 1 cached BufferGeometry (4 DC -> 1 DC)!
      const bubbleGeo = this._mergeUnitBoxesGeo([
        { w: 0.11, h: 0.11, d: 0.11, x: -0.22, y: -0.32, z:  0.16 },
        { w: 0.11, h: 0.11, d: 0.11, x:  0.20, y: -0.05, z: -0.18 },
        { w: 0.11, h: 0.11, d: 0.11, x: -0.08, y:  0.24, z: -0.12 },
        { w: 0.11, h: 0.11, d: 0.11, x:  0.16, y:  0.34, z:  0.20 },
      ], { cacheKey: 'bubble_column_dots_4' });
      grp.add(new THREE.Mesh(bubbleGeo, bMat));
      return grp;
    }
    if (shape === 'bed' || blockId.endsWith('_bed')) {
      const grp = new THREE.Group();
      const col = blockId.endsWith('_bed') ? blockId.slice(0, -4) : 'red';
      const isHead = props.part !== 'foot';
      const topTex = `bed_${col}_${isHead ? 'head_top' : 'foot_top'}`;
      const sideTex = `bed_${col}_${isHead ? 'head_side' : 'foot_side'}`;
      const headEndTex = `bed_${col}_head_end`;
      const footEndTex = `bed_${col}_foot_end`;
      // Raised mattress [0..16, 3..9, 0..16] with inner waist seam face culled to prevent Z-fighting!
      const bedFaces = {
        up:    { tex: topTex, uv: [0, 0, 16, 16] },
        down:  { tex: 'oak_planks', uv: [0, 0, 16, 16] },
        east:  { tex: sideTex, uv: [16, 0, 0, 16] },
        west:  { tex: sideTex, uv: [0, 0, 16, 16] },
      };
      if (isHead) bedFaces.north = { tex: headEndTex, uv: [0, 0, 16, 16] };
      else bedFaces.south = { tex: footEndTex, uv: [0, 0, 16, 16] };
      grp.add(this._makeMcElem([0, 3, 0], [16, 9, 16], bedFaces, opacity));
      // Authentic 2 corner oak wooden legs per half (head at north corners, foot at south corners)
      const legFaces = {
        down: { tex: 'oak_planks' }, north: { tex: 'oak_planks' }, south: { tex: 'oak_planks' },
        east: { tex: 'oak_planks' }, west: { tex: 'oak_planks' },
      };
      const legCorners = isHead ? [[0, 0], [13, 0]] : [[0, 13], [13, 13]];
      for (const [lx, lz] of legCorners) {
        grp.add(this._makeMcElem([lx, 0, lz], [lx + 3, 3, lz + 3], legFaces, opacity));
      }
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (blockId === 'scaffolding') {
      const grp = new THREE.Group();
      const co = { cutout: true };
      const postFaces = {
        up: { tex: 'scaffolding_top', opts: co }, down: { tex: 'scaffolding_top', opts: co },
        north: { tex: 'scaffolding_side', opts: co }, south: { tex: 'scaffolding_side', opts: co },
        east: { tex: 'scaffolding_side', opts: co }, west: { tex: 'scaffolding_side', opts: co },
      };
      // 4 hollow corner bamboo posts trimmed to [bottom?2:0 .. 14] so they never Z-fight with top/bottom decks!
      const postY0 = props.bottom === 'true' ? 2 : 0;
      for (const [px0, pz0] of [[0, 0], [14, 0], [0, 14], [14, 14]]) {
        grp.add(this._makeMcElem([px0, postY0, pz0], [px0 + 2, 14, pz0 + 2], postFaces, opacity));
      }
      // 2px top bamboo deck
      grp.add(this._makeMcElem([0, 14, 0], [16, 16, 16], {
        up: { tex: 'scaffolding_top', uv: [0, 0, 16, 16], opts: co },
        down: { tex: 'scaffolding_top', uv: [0, 0, 16, 16], opts: co },
        north: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
        south: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
        east: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
        west: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
      }, opacity));
      if (props.bottom === 'true') {
        grp.add(this._makeMcElem([0, 0, 0], [16, 2, 16], {
          up: { tex: 'scaffolding_bottom', uv: [0, 0, 16, 16], opts: co },
          down: { tex: 'scaffolding_bottom', uv: [0, 0, 16, 16], opts: co },
          north: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
          south: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
          east: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
          west: { tex: 'scaffolding_side', uv: [0, 0, 16, 2], opts: co },
        }, opacity));
      }
      return grp;
    }
    if (blockId === 'decorated_pot') {
      const grp = new THREE.Group();
      const potFaces = {
        up: { tex: 'decorated_pot' }, down: { tex: 'decorated_pot' },
        north: { tex: 'decorated_pot' }, south: { tex: 'decorated_pot' },
        east: { tex: 'decorated_pot' }, west: { tex: 'decorated_pot' },
      };
      // 14x16x14 vessel body + 6x1x6 neck + 8x3x8 collar rim
      grp.add(this._makeMcElem([1, 0, 1], [15, 16, 15], potFaces, opacity));
      grp.add(this._makeMcElem([5, 16, 5], [11, 17, 11], potFaces, opacity));
      grp.add(this._makeMcElem([4, 17, 4], [12, 20, 12], potFaces, opacity));
      grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      return grp;
    }
    if (shape === 'pot') {
      const grp = new THREE.Group();
      const pf = {
        up: { tex: 'flower_pot' }, down: { tex: 'flower_pot' },
        north: { tex: 'flower_pot' }, south: { tex: 'flower_pot' },
        east: { tex: 'flower_pot' }, west: { tex: 'flower_pot' },
      };
      // Hollow terracotta pot: 4 rim walls ([5..11, 0..6, 5..11]) + recessed dirt bottom
      grp.add(this._makeMcElem([5, 0, 5], [11, 6, 6], pf, opacity));
      grp.add(this._makeMcElem([5, 0, 10], [11, 6, 11], pf, opacity));
      grp.add(this._makeMcElem([5, 0, 6], [6, 6, 10], pf, opacity));
      grp.add(this._makeMcElem([10, 0, 6], [11, 6, 10], pf, opacity));
      grp.add(this._makeMcElem([6, 0, 6], [10, 4, 10], {
        up: { tex: 'dirt', uv: [6, 6, 10, 10] },
        down: { tex: 'flower_pot', uv: [6, 6, 10, 10] },
      }, opacity));
      if (blockId !== 'flower_pot') {
        if (blockId === 'potted_cactus') {
          grp.add(this._makeMcElem([6, 4, 6], [10, 15, 10], {
            up: { tex: 'cactus_top' }, north: { tex: 'cactus_side' }, south: { tex: 'cactus_side' },
            east: { tex: 'cactus_side' }, west: { tex: 'cactus_side' },
          }, opacity));
        } else {
          const plantTex = faces[0] && faces[0] !== 'flower_pot' ? faces[0] : blockId.replace(/^potted_/, '');
          const plantMat = this._makeStdMat(plantTex, opacity, { cutout: true, side: THREE.DoubleSide });
          for (const ang of [Math.PI / 4, -Math.PI / 4]) {
            const pm = new THREE.Mesh(this.geoPottedPlantPlane, plantMat);
            pm.position.y = 0.08;
            pm.rotation.y = ang;
            grp.add(pm);
          }
        }
      }
      return grp;
    }
    if (blockId === 'beacon') {
      this._usedNeighbor = true;
      const grp = new THREE.Group();
      const obsFaces = {
        up: { tex: 'obsidian' }, down: { tex: 'obsidian' },
        north: { tex: 'obsidian' }, south: { tex: 'obsidian' },
        east: { tex: 'obsidian' }, west: { tex: 'obsidian' },
      };
      const coreOpts = { emissive: 0x7df9ff, emissiveIntensity: 0.55 };
      const glassOpts = { cutout: true, transparent: opacity < 0.99, depthWrite: opacity >= 0.99 };
      grp.add(this._makeMcElementsMerged([
        { from: [2, 0, 2], to: [14, 3, 14], faces: obsFaces },
        {
          from: [3, 3, 3], to: [13, 13, 13],
          faces: {
            up: { tex: 'beacon', opts: coreOpts }, down: { tex: 'beacon', opts: coreOpts },
            north: { tex: 'beacon', opts: coreOpts }, south: { tex: 'beacon', opts: coreOpts },
            east: { tex: 'beacon', opts: coreOpts }, west: { tex: 'beacon', opts: coreOpts },
          },
        },
        {
          from: [0, 0, 0], to: [16, 16, 16],
          faces: {
            up: { tex: 'glass', opts: glassOpts }, down: { tex: 'glass', opts: glassOpts },
            north: { tex: 'glass', opts: glassOpts }, south: { tex: 'glass', opts: glassOpts },
            east: { tex: 'glass', opts: glassOpts }, west: { tex: 'glass', opts: glassOpts },
          },
        },
      ], opacity));

      // Authentic 3x3 mineral pyramid check + sky-checked Beacon Beam (+24 blocks up) tinted by stained glass directly above!
      this._usedNeighbor = true;
      let hasBase = false;
      if (posLookup) {
        hasBase = true;
        for (let dx = -1; dx <= 1 && hasBase; dx++) {
          for (let dz = -1; dz <= 1 && hasBase; dz++) {
            const nb = posLookup.get(posKey(bx + dx, by - 1, bz + dz));
            const nt = nb ? (getMcId(nb) || nb.type) : '';
            if (
              nt !== 'iron_block' && nt !== 'gold_block' &&
              nt !== 'emerald_block' && nt !== 'diamond_block' && nt !== 'netherite_block'
            ) {
              hasBase = false;
            }
          }
        }
      }
      let skyBlocked = !hasBase;
      const beamTopRel = 24.5;
      const colorTransitions = []; // [{ relY, rgb }]
      let runningRgb = null;
      const maxCheckY = Math.max(by + 24, Number.isFinite(this._worldBounds.maxY) ? this._worldBounds.maxY : by + 24);
      if (posLookup && !skyBlocked) {
        for (let y = by + 1; y <= maxCheckY; y++) {
          const nb = posLookup.get(posKey(bx, y, bz));
          if (!nb || nb.type === 'air') continue;
          const nt = getMcId(nb) || nb.type;
          const sgMatch = /^([a-z_]+)_stained_glass(?:_pane)?$/.exec(nt);
          if (sgMatch && STAINED_GLASS_RGB[sgMatch[1]]) {
            const c = STAINED_GLASS_RGB[sgMatch[1]];
            runningRgb = runningRgb
              ? [(runningRgb[0] + c[0]) * 0.5, (runningRgb[1] + c[1]) * 0.5, (runningRgb[2] + c[2]) * 0.5]
              : [c[0], c[1], c[2]];
            const relY = y - by;
            if (relY < beamTopRel) colorTransitions.push({ relY, rgb: runningRgb });
            continue;
          }
          if (nt === 'tinted_glass') {
            skyBlocked = true;
            break;
          }
          if (nt === 'bedrock' || nt === 'glass' || nt === 'glass_pane' || nt === 'beacon') continue;
          if (isFullOpaqueAt && isFullOpaqueAt(bx, y, bz)) {
            skyBlocked = true;
            break;
          }
        }
      }
      if (!skyBlocked) {
        // Segmented open-ended 4-sided Beacon beam prism: pure white below first stained glass, running-average tint above each!
        const segments = [];
        let curY = 0.25;
        let curRgb = [0.976, 1.0, 0.996];
        for (let ti = 0; ti < colorTransitions.length; ti++) {
          const tr = colorTransitions[ti];
          const segTop = Math.max(curY, tr.relY);
          if (segTop - curY > 0.01) segments.push({ y0: curY, y1: segTop, rgb: curRgb });
          curY = segTop;
          curRgb = tr.rgb;
        }
        if (beamTopRel - curY > 0.01) segments.push({ y0: curY, y1: beamTopRel, rgb: curRgb });

        const beamTex = this._getBeaconBeamTex();
        const outerTex = this._getBeaconBeamOuterTex();
        const coreGrp = new THREE.Group();
        const sheathGrp = new THREE.Group();
        for (let si = 0; si < segments.length; si++) {
          const seg = segments[si];
          const segH = seg.y1 - seg.y0;
          const midY = (seg.y0 + seg.y1) * 0.5;
          const bCol = new THREE.Color(seg.rgb[0], seg.rgb[1], seg.rgb[2]);
          const coreMat = new THREE.MeshBasicMaterial({
            map: beamTex,
            color: bCol,
            transparent: true,
            opacity: 0.88 * opacity,
            depthWrite: false,
          });
          const coreMesh = new THREE.Mesh(this.geoBeamPrism, coreMat);
          coreMesh.scale.set(0.24, segH, 0.24);
          coreMesh.position.set(0, midY, 0);
          coreMesh.renderOrder = 3;
          coreGrp.add(coreMesh);

          const sheathMat = new THREE.MeshBasicMaterial({
            map: outerTex,
            color: bCol,
            transparent: true,
            opacity: 0.30 * opacity,
            depthWrite: false,
            side: THREE.DoubleSide,
          });
          const sheathMesh = new THREE.Mesh(this.geoBeamPrism, sheathMat);
          sheathMesh.scale.set(0.42, segH, 0.42);
          sheathMesh.position.set(0, midY, 0);
          sheathMesh.renderOrder = 4;
          sheathGrp.add(sheathMesh);
        }
        grp.add(coreGrp, sheathGrp);
        grp.userData.beaconBeam = { core: coreGrp, sheath: sheathGrp, tex: beamTex, outerTex };
        grp.userData.animated = true;
      }
      return grp;
    }
    if (blockId === 'nether_portal') {
      const isZ = (props.axis || b.axis) === 'z';
      const pFrom = isZ ? [6, 0, 0] : [0, 0, 6];
      const pTo = isZ ? [10, 16, 16] : [16, 16, 10];
      const pOpts = { emissive: 0x9333ea, emissiveIntensity: 0.45, transparent: true, depthWrite: false };
      const m = this._makeMcElem(pFrom, pTo, {
        east: { tex: 'nether_portal', opts: pOpts }, west: { tex: 'nether_portal', opts: pOpts },
        north: { tex: 'nether_portal', opts: pOpts }, south: { tex: 'nether_portal', opts: pOpts },
      }, opacity, null, { castShadow: false, receiveShadow: false });
      m.renderOrder = 2;
      return m;
    }
    if (blockId === 'end_portal') {
      const eMat = this._makeColorMat(0x060410, {
        emissive: 0x1e1038,
        emissiveIntensity: 0.35,
        roughness: 0.2,
        transparent: opacity < 0.99,
        opacity,
      });
      const m = new THREE.Mesh(this.geoCube, eMat);
      m.scale.set(1, 0.75, 1);
      m.position.y = -0.125;
      return m;
    }
    if (shape === 'skull') {
      const grp = new THREE.Group();
      if (blockId === 'conduit') {
        this._usedNeighbor = true;
        // Count prismarine / sea_lantern frame blocks on the 3 orthogonal 5x5 activating rings (>= 16 activates!)
        let frameCount = 0;
        if (posLookup) {
          for (let dx = -2; dx <= 2; dx++) {
            for (let dy = -2; dy <= 2; dy++) {
              for (let dz = -2; dz <= 2; dz++) {
                const ax = Math.abs(dx), ay = Math.abs(dy), az = Math.abs(dz);
                const onXY = dz === 0 && (ax === 2 || ay === 2);
                const onYZ = dx === 0 && (ay === 2 || az === 2);
                const onXZ = dy === 0 && (ax === 2 || az === 2);
                if (!onXY && !onYZ && !onXZ) continue;
                const nb = posLookup.get(posKey(bx + dx, by + dy, bz + dz));
                if (!nb) continue;
                const nt = getMcId(nb) || nb.type;
                if (nt === 'prismarine' || nt === 'prismarine_bricks' || nt === 'dark_prismarine' || nt === 'sea_lantern') {
                  frameCount++;
                }
              }
            }
          }
        }
        const isActive = frameCount >= 16;
        if (!isActive) {
          const cFaces = {
            east: { tex: 'conduit', uv: [0, 0, 16, 16] }, west: { tex: 'conduit', uv: [0, 0, 16, 16] },
            up: { tex: 'conduit', uv: [0, 0, 16, 16] }, down: { tex: 'conduit', uv: [0, 0, 16, 16] },
            south: { tex: 'conduit', uv: [0, 0, 16, 16] }, north: { tex: 'conduit', uv: [0, 0, 16, 16] },
          };
          grp.add(this._makeMcElem([5, 5, 5], [11, 11, 11], cFaces, opacity));
          return grp;
        }
        // Active Conduit: animated rotating shell cage + translucent aqua wind ring + bobbing glowing eye!
        const cageOpts = { cutout: true, side: THREE.DoubleSide, emissive: 0x0ea5e9, emissiveIntensity: 0.22 };
        const cageFaces = {
          east: { tex: 'conduit_cage', uv: [0, 0, 16, 16], opts: cageOpts },
          west: { tex: 'conduit_cage', uv: [0, 0, 16, 16], opts: cageOpts },
          up: { tex: 'conduit_cage', uv: [0, 0, 16, 16], opts: cageOpts },
          down: { tex: 'conduit_cage', uv: [0, 0, 16, 16], opts: cageOpts },
          south: { tex: 'conduit_cage', uv: [0, 0, 16, 16], opts: cageOpts },
          north: { tex: 'conduit_cage', uv: [0, 0, 16, 16], opts: cageOpts },
        };
        const cage = this._makeMcElem([4, 4, 4], [12, 12, 12], cageFaces, opacity);
        const eyeOpts = { emissive: 0x38bdf8, emissiveIntensity: 0.72 };
        const eyeFaces = {
          east: { tex: 'conduit_eye', uv: [0, 0, 16, 16], opts: eyeOpts },
          west: { tex: 'conduit_eye', uv: [0, 0, 16, 16], opts: eyeOpts },
          up: { tex: 'conduit_eye', uv: [0, 0, 16, 16], opts: eyeOpts },
          down: { tex: 'conduit_eye', uv: [0, 0, 16, 16], opts: eyeOpts },
          south: { tex: 'conduit_eye', uv: [0, 0, 16, 16], opts: eyeOpts },
          north: { tex: 'conduit_eye', uv: [0, 0, 16, 16], opts: eyeOpts },
        };
        const eye = this._makeMcElem([6, 6, 6], [10, 10, 10], eyeFaces, opacity);
        const windMat = this._makeColorMat(0x67e8f9, {
          emissive: 0x22d3ee, emissiveIntensity: 0.5, transparent: true, opacity: 0.34 * opacity, depthWrite: false,
        });
        const wind = new THREE.Mesh(this.geoCube, windMat);
        wind.scale.set(0.76, 0.22, 0.76);
        wind.renderOrder = 3;
        grp.add(cage, eye, wind);
        grp.userData.conduitAnim = { cage, eye, wind };
        grp.userData.animated = true;
        return grp;
      }
      if (blockId === 'heavy_core') {
        grp.add(this._makeMcElem([4, 0, 4], [12, 8, 12], {
          up:    { tex: 'heavy_core_top', uv: [0, 0, 16, 16] },
          down:  { tex: 'heavy_core_bottom', uv: [0, 0, 16, 16] },
          north: { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
          south: { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
          east:  { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
          west:  { tex: 'heavy_core_side', uv: [0, 0, 16, 16] },
        }, opacity));
        return grp;
      }
      if (blockId === 'dragon_egg') {
        const df = {
          up: { tex: 'dragon_egg' }, down: { tex: 'dragon_egg' },
          north: { tex: 'dragon_egg' }, south: { tex: 'dragon_egg' },
          east: { tex: 'dragon_egg' }, west: { tex: 'dragon_egg' },
        };
        grp.add(this._makeMcElementsMerged([
          { from: [2, 0, 2],  to: [14, 3, 14],  faces: df },
          { from: [1, 3, 1],  to: [15, 9, 15],  faces: df },
          { from: [2, 9, 2],  to: [14, 13, 14], faces: df },
          { from: [4, 13, 4], to: [12, 16, 12], faces: df },
        ], opacity));
        return grp;
      }
      if (blockId === 'turtle_egg') {
        const cnt = Math.max(1, Math.min(4, Number(props.eggs ?? 1)));
        const ef = {
          up: { tex: 'turtle_egg' }, down: { tex: 'turtle_egg' },
          north: { tex: 'turtle_egg' }, south: { tex: 'turtle_egg' },
          east: { tex: 'turtle_egg' }, west: { tex: 'turtle_egg' },
        };
        const eggs = [[6, 6, 4, 7], [2, 3, 4, 6], [9, 9, 4, 7], [9, 3, 3, 5]];
        for (let i = 0; i < cnt; i++) {
          const [ex, ez, ew, eh] = eggs[i];
          grp.add(this._makeMcElem([ex, 0, ez], [ex + ew, eh, ez + ew], ef, opacity));
        }
        return grp;
      }
      if (blockId === 'sea_pickle') {
        const cnt = Math.max(1, Math.min(4, Number(props.pickles ?? 1)));
        const wet = b.waterlogged === true || props.waterlogged === 'true';
        const pOpts = wet ? { emissive: 0x86efac, emissiveIntensity: 0.55 } : {};
        const pf = {
          up: { tex: 'sea_pickle', opts: pOpts }, down: { tex: 'sea_pickle' },
          north: { tex: 'sea_pickle' }, south: { tex: 'sea_pickle' },
          east: { tex: 'sea_pickle' }, west: { tex: 'sea_pickle' },
        };
        const spots = [[6, 6, 4, 6], [3, 3, 4, 5], [9, 9, 4, 7], [9, 3, 4, 5]];
        for (let i = 0; i < cnt; i++) {
          const [px0, pz0, pw, ph] = spots[i];
          grp.add(this._makeMcElem([px0, 0, pz0], [px0 + pw, ph, pz0 + pw], pf, opacity));
        }
        return grp;
      }
      if (blockId === 'sniffer_egg') {
        const hatch = Math.max(0, Math.min(2, Number(props.hatch ?? b.hatch ?? 0)));
        const stage = hatch >= 2 ? 'very' : (hatch === 1 ? 'slightly' : 'not');
        const pfx = `sniffer_egg_${stage}_cracked_`;
        grp.add(this._makeMcElem([1, 0, 2], [15, 16, 14], {
          east: { tex: `${pfx}east` }, west: { tex: `${pfx}west` },
          up: { tex: `${pfx}top` }, down: { tex: `${pfx}bottom` },
          south: { tex: `${pfx}south` }, north: { tex: `${pfx}north` },
        }, opacity));
        return grp;
      }
      if (blockId === 'cocoa') {
        const age = Math.max(0, Math.min(2, Number(props.age ?? 0)));
        const w = 4 + age * 2;
        const h = 5 + age * 2;
        const cTex = `cocoa_stage${age}`;
        const cf = {
          up: { tex: cTex }, down: { tex: cTex },
          north: { tex: cTex }, south: { tex: cTex },
          east: { tex: cTex }, west: { tex: cTex },
        };
        const x0 = 8 - w / 2;
        grp.add(this._makeMcElem([x0, 12 - h, 1], [x0 + w, 12, 1 + w], cf, opacity));
        grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
        return grp;
      }
      const isWall = blockId.includes('wall_');
      const applyHeadRotation = () => {
        if (isWall) {
          grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
        } else if (props.rotation !== undefined) {
          const rotSteps = Number(props.rotation) || 0;
          grp.rotation.y = Math.PI - (rotSteps * Math.PI) / 8;
        } else if (b.facing || props.facing) {
          grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing] ?? 0;
        }
      };

      // Dedicated 3D Ender Dragon Head (snout, nostrils, horns, fullbright purple eyes, animated hinged jaw!)
      if (blockId === 'dragon_head' || blockId === 'dragon_wall_head') {
        this._usedNeighbor = true;
        const below = posLookup?.get(posKey(bx, by - 1, bz));
        const isActive = !!b.powered || props.powered === 'true' ||
          (below?.type === 'note_block' && (!!below.powered || below.props?.powered === 'true'));
        const drHead = {
          up: { tex: 'mob_dragon_head' }, down: { tex: 'mob_dragon_head' },
          north: { tex: 'mob_dragon_face' }, south: { tex: 'mob_dragon_head' },
          east: { tex: 'mob_dragon_head' }, west: { tex: 'mob_dragon_head' },
        };
        const drScale = {
          up: { tex: 'obsidian' }, down: { tex: 'obsidian' },
          north: { tex: 'obsidian' }, south: { tex: 'obsidian' },
          east: { tex: 'obsidian' }, west: { tex: 'obsidian' },
        };
        const headWrap = new THREE.Group();
        if (isWall) headWrap.position.set(0, 0.08, 0.22);
        else headWrap.position.set(0, -0.06, 0.04);
        headWrap.add(this._makeMcElementsMerged([
          // Main cranium
          { from: [2.5, 2, 5],   to: [13.5, 13, 15.5], faces: drHead },
          // Upper snout
          { from: [4.5, 5.2, -3], to: [11.5, 9.5, 5],  faces: drHead },
          // Protruding twin nostrils
          { from: [5.2, 9.5, -2.2],  to: [6.8, 10.9, -0.4], faces: drScale },
          { from: [9.2, 9.5, -2.2],  to: [10.8, 10.9, -0.4], faces: drScale },
          // Swept-back dragon horns/ears
          { from: [3.2, 13, 9.5],  to: [5.2, 15.8, 13.5], faces: drScale },
          { from: [10.8, 13, 9.5], to: [12.8, 15.8, 13.5], faces: drScale },
        ], opacity));
        // Fullbright magenta dragon eyes
        const drEyeMat = this._makeFullbrightMat(0xd946ef);
        for (const exOff of [-0.22, 0.22]) {
          const eye = new THREE.Mesh(this.geoCube, drEyeMat);
          eye.scale.set(0.11, 0.07, 0.02);
          eye.position.set(exOff, 0.14, 5 / 16 - 0.506);
          headWrap.add(eye);
        }
        // Hinged lower jaw pivoted at snout base
        const jawPivot = new THREE.Group();
        jawPivot.position.set(0, 5.2 / 16 - 0.5, 5 / 16 - 0.5);
        const jawMesh = this._makeMcElem([4.6, 2.2, -3], [11.4, 5.0, 5], drScale, opacity);
        jawMesh.position.set(0, -(5.2 / 16 - 0.5), -(5 / 16 - 0.5));
        jawPivot.add(jawMesh);
        if (isActive) jawPivot.rotation.x = 0.22;
        headWrap.add(jawPivot);
        grp.add(headWrap);
        applyHeadRotation();
        if (isActive) {
          grp.userData.dragonJaw = jawPivot;
          grp.userData.animated = true;
        }
        return grp;
      }

      // Dedicated 3D Piglin Head (10x8x8 cranium, snout, ivory tusks, animated flapping side ears!)
      if (blockId === 'piglin_head' || blockId === 'piglin_wall_head') {
        this._usedNeighbor = true;
        const below = posLookup?.get(posKey(bx, by - 1, bz));
        const isActive = !!b.powered || props.powered === 'true' ||
          (below?.type === 'note_block' && (!!below.powered || below.props?.powered === 'true'));
        const pigHead = {
          up: { tex: 'mob_piglin_head' }, down: { tex: 'mob_piglin_head' },
          north: { tex: 'mob_piglin_face' }, south: { tex: 'mob_piglin_head' },
          east: { tex: 'mob_piglin_head' }, west: { tex: 'mob_piglin_head' },
        };
        const snoutF = {
          up: { tex: 'mob_piglin_head' }, down: { tex: 'mob_piglin_head' },
          north: { tex: 'mob_pig_snout' }, south: { tex: 'mob_piglin_head' },
          east: { tex: 'mob_piglin_head' }, west: { tex: 'mob_piglin_head' },
        };
        const tuskF = {
          up: { tex: 'bone_block_side' }, down: { tex: 'bone_block_side' },
          north: { tex: 'bone_block_side' }, south: { tex: 'bone_block_side' },
          east: { tex: 'bone_block_side' }, west: { tex: 'bone_block_side' },
        };
        const earF = {
          up: { tex: 'mob_piglin_head' }, down: { tex: 'mob_piglin_head' },
          north: { tex: 'mob_piglin_head' }, south: { tex: 'mob_piglin_head' },
          east: { tex: 'mob_piglin_head' }, west: { tex: 'mob_piglin_head' },
        };
        const headWrap = new THREE.Group();
        if (isWall) headWrap.position.set(0, 0.25, 0.25);
        headWrap.add(this._makeMcElementsMerged([
          { from: [3, 0, 4],     to: [13, 8, 12],   faces: pigHead },
          { from: [6, 0.5, 3],   to: [10, 4.5, 4],  faces: snoutF },
          { from: [5, 0.5, 2.8], to: [6, 2.5, 3.8], faces: tuskF },
          { from: [10, 0.5, 2.8], to: [11, 2.5, 3.8], faces: tuskF },
        ], opacity));
        // Hinged flapping left & right piglin ears
        const earPivotL = new THREE.Group();
        earPivotL.position.set(3 / 16 - 0.5, 6 / 16 - 0.5, 0);
        const earMeshL = this._makeMcElem([2, 1, 6], [3, 6, 10], earF, opacity);
        earMeshL.position.set(-(3 / 16 - 0.5), -(6 / 16 - 0.5), 0);
        earPivotL.add(earMeshL);
        earPivotL.rotation.z = -0.45;

        const earPivotR = new THREE.Group();
        earPivotR.position.set(13 / 16 - 0.5, 6 / 16 - 0.5, 0);
        const earMeshR = this._makeMcElem([13, 1, 6], [14, 6, 10], earF, opacity);
        earMeshR.position.set(-(13 / 16 - 0.5), -(6 / 16 - 0.5), 0);
        earPivotR.add(earMeshR);
        earPivotR.rotation.z = 0.45;

        headWrap.add(earPivotL, earPivotR);
        grp.add(headWrap);
        applyHeadRotation();
        if (isActive) {
          grp.userData.piglinEars = [earPivotL, earPivotR];
          grp.userData.animated = true;
        }
        return grp;
      }

      const skullRes = this._resolveGroupedBoxResources(faces, opacity);
      const m = new THREE.Mesh(skullRes.geo, skullRes.mat);
      m.scale.setScalar(0.5);
      if (isWall) {
        m.position.set(0, 0, 0.25);
        grp.rotation.y = FACING_NORTH_YAW[b.facing || props.facing || 'north'] ?? 0;
      } else {
        m.position.y = -0.25;
        applyHeadRotation();
      }
      m.castShadow = true;
      m.receiveShadow = true;
      grp.add(m);
      return grp;
    }
    if (shape === 'cake') {
      const grp = new THREE.Group();
      const bites = Math.max(0, Math.min(6, Number(props.bites ?? 0)));
      const x1 = 1 + bites * 2;
      grp.add(this._makeMcElem([x1, 0, 1], [15, 8, 15], {
        up:    { tex: 'cake_top', uv: [x1, 1, 15, 15] },
        down:  { tex: 'cake_bottom', uv: [x1, 1, 15, 15] },
        north: { tex: 'cake_side', uv: [1, 8, 16 - x1, 16] },
        south: { tex: 'cake_side', uv: [x1, 8, 15, 16] },
        east:  { tex: 'cake_side', uv: [1, 8, 15, 16] },
        west:  { tex: bites > 0 ? 'cake_inner' : 'cake_side', uv: [1, 8, 15, 16] },
      }, opacity));
      if (blockId === 'candle_cake' || blockId.endsWith('_candle_cake')) {
        const candleId = blockId === 'candle_cake' ? 'candle' : blockId.replace(/_cake$/, '');
        const cEntry = getCatalogEntry(candleId);
        const cHex = parseInt((cEntry?.c || '#e8c899').replace('#', ''), 16) || 0xe8c899;
        const waxMat = this._makeColorMat(cHex, { roughness: 0.72, transparent: opacity < 0.99, opacity });
        const wickMat = this._makeColorMat(0x2a2420, { roughness: 0.95 });
        const cm = new THREE.Mesh(this.geoCube, waxMat);
        cm.scale.set(0.125, 0.375, 0.125);
        cm.position.set(0, 0.1875, 0);
        cm.castShadow = true;
        const wm = new THREE.Mesh(this.geoCube, wickMat);
        wm.scale.set(0.032, 0.075, 0.032);
        wm.position.set(0, 0.41, 0);
        grp.add(cm, wm);
        if (props.lit === 'true' || !!b.lit) {
          const fm = new THREE.Mesh(this.geoCube, this._makeColorMat(0xffd166, { emissive: 0xff8c1a, emissiveIntensity: 1.0 }));
          fm.scale.set(0.065, 0.11, 0.065);
          fm.position.set(0, 0.50, 0);
          grp.add(fm);
        }
      }
      return grp;
    }

    // 16k. Full Minecraft Cube (ALL remaining blocks: Grass, Stone Bricks, Logs, Planks, Stained Glass,
    // Glazed Terracotta, Bookshelf, Crafting Table, Jack o'Lantern, Sea Lantern, Wool, Concrete, Copper, Ores, Leaves!)
    const isTranslucentBlock =
      blockId === 'tinted_glass' || blockId.includes('stained_glass') ||
      blockId === 'ice' || blockId === 'frosted_ice' || blockId === 'slime_block' ||
      blockId === 'honey_block' || blockId === 'water' || blockId === 'nether_portal';
    const isCutoutBlock =
      !isTranslucentBlock && (
        blockId === 'glass' || !!cat?.tr || blockId.endsWith('_leaves') || blockId.endsWith('_grate') ||
        blockId === 'spawner' || blockId === 'trial_spawner' || blockId === 'vault' || blockId === 'mangrove_roots'
      );
    const isSelfCullGlass =
      blockId === 'glass' || blockId === 'tinted_glass' || blockId.includes('stained_glass') ||
      blockId === 'ice' || blockId === 'frosted_ice' || blockId === 'slime_block' || blockId === 'honey_block';
    let rotY = 0;
    let rotZ = 0;
    let rotX = 0;
    const axisVal = b.axis || props.axis;
    if (axisVal === 'x') rotZ = Math.PI / 2;
    else if (axisVal === 'z') rotX = Math.PI / 2;
    else if ((b.facing || props.facing) && (b.facing || props.facing) in FACING_NORTH_YAW) {
      // Catalog 6-face orientable blocks have their front on -Z (north)
      rotY = FACING_NORTH_YAW[b.facing || props.facing] || 0;
    }

    let geo;
    if (isSelfCullGlass && posLookup) {
      // Vanilla Minecraft HalfTransparentBlock.skipRendering: cull shared interior faces between identical adjacent glass/slime/honey!
      this._usedNeighbor = true;
      const normType = (nt) => (nt === 'slime' ? 'slime_block' : (nt === 'honey' ? 'honey_block' : nt));
      const isSameGlassAt = (x, y, z) => {
        if (x < this.xray.minX || x > this.xray.maxX || y < this.xray.minY || y > this.xray.maxY || z < this.xray.minZ || z > this.xray.maxZ) return false;
        const nb = posLookup.get(posKey(x, y, z));
        return !!nb && normType(nb.type) === blockId;
      };
      geo = buildAoCubeGeometry(bx, by, bz, () => false, rotY, rotZ, rotX, isSameGlassAt);
      if (geo) geo.userData.disposeGeo = true;
      if (!geo && blockId !== 'slime_block' && blockId !== 'honey_block') return null;
    } else {
      geo = isTranslucentBlock ? this.geoCube : buildAo(rotY, rotZ, rotX);
      if (!geo) return null;
    }
    const matOpts = { vertexColors: !isTranslucentBlock, ...(isCutoutBlock ? { cutout: true } : {}) };
    let cubeFaces = faces;
    if (blockId === 'respawn_anchor') {
      const charges = Math.max(0, Math.min(4, Number(props.charges ?? b.signal ?? 0)));
      const sideT = `respawn_anchor_side${charges}`;
      const topT = charges > 0 ? 'respawn_anchor_top' : 'respawn_anchor_top_off';
      cubeFaces = [sideT, sideT, topT, 'respawn_anchor_bottom', sideT, sideT];
      if (charges > 0) {
        // Keep dark crying-obsidian sides crisp (avoid flat magenta wash across all 6 faces!)
        matOpts.emissive = 0x3b1366;
        matOpts.emissiveIntensity = 0.04 + charges * 0.015;
      }
    } else if ((blockId === 'beehive' || blockId === 'bee_nest') && Number(props.honey_level ?? b.signal ?? 0) >= 5) {
      cubeFaces = [...faces];
      cubeFaces[5] = `${blockId}_front_honey`;
    }
    if (blockId === 'creaking_heart') {
      const chState = String(props.creaking_heart_state || b.creaking_heart_state || (b.active === true || props.active === 'true' ? 'awake' : 'uprooted')).toLowerCase();
      if (chState === 'awake' || chState === 'active') {
        cubeFaces = ['creaking_heart_awake', 'creaking_heart_awake', 'creaking_heart_top_awake', 'creaking_heart_top_awake', 'creaking_heart_awake', 'creaking_heart_awake'];
        matOpts.emissive = 0xff7b1c;
        matOpts.emissiveIntensity = 0.65;
      } else if (chState === 'dormant') {
        cubeFaces = ['creaking_heart_dormant', 'creaking_heart_dormant', 'creaking_heart_top_dormant', 'creaking_heart_top_dormant', 'creaking_heart_dormant', 'creaking_heart_dormant'];
      } else {
        cubeFaces = ['creaking_heart', 'creaking_heart', 'creaking_heart_top', 'creaking_heart_top', 'creaking_heart', 'creaking_heart'];
      }
    } else if (blockId === 'sculk_catalyst' && (!!b.bloom || props.bloom === 'true')) {
      cubeFaces = ['sculk_catalyst_side_bloom', 'sculk_catalyst_side_bloom', 'sculk_catalyst_top_bloom', 'sculk_catalyst_bottom', 'sculk_catalyst_side_bloom', 'sculk_catalyst_side_bloom'];
      matOpts.emissive = 0x0ea5e9;
      matOpts.emissiveIntensity = 0.26;
    } else if (blockId === 'trial_spawner') {
      const ts = this._resolveTrialSpawnerAppearance(b, props);
      cubeFaces = ts.faces;
      if (ts.emHex) { matOpts.emissive = ts.emHex; matOpts.emissiveIntensity = ts.emInt; }
    } else if (blockId === 'frosted_ice') {
      const fAge = Math.max(0, Math.min(3, Number(props.age ?? b.age ?? 0)));
      const fTex = `frosted_ice_${fAge}`;
      cubeFaces = [fTex, fTex, fTex, fTex, fTex, fTex];
    } else if (blockId === 'suspicious_sand' || blockId === 'suspicious_gravel') {
      const d = Math.max(0, Math.min(3, Number(props.dusted ?? b.dusted ?? 0)));
      const sTex = `${blockId}_${d}`;
      cubeFaces = [sTex, sTex, sTex, sTex, sTex, sTex];
    } else if (blockId === 'chorus_flower') {
      const cfAge = Number(props.age ?? b.age ?? 0);
      if (cfAge >= 5) {
        cubeFaces = ['chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead', 'chorus_flower_dead'];
      }
    } else if (blockId === 'vault') {
      const vs = this._resolveVaultAppearance(b, props);
      cubeFaces = vs.faces;
      if (vs.emHex) { matOpts.emissive = vs.emHex; matOpts.emissiveIntensity = vs.emInt; }
    }
    // Wave 14 Living Interiors: Monster Spawner & Active/Ejecting Trial Spawner!
    if (
      blockId === 'spawner' ||
      (blockId === 'trial_spawner' && !['inactive', 'cooldown'].includes(String(props.trial_spawner_state || b.trial_spawner_state || 'active')))
    ) {
      const grp = new THREE.Group();
      const cage = new THREE.Mesh(geo, this._makeSixFaceMats(cubeFaces, opacity, matOpts));
      cage.rotation.set(rotX, rotY, rotZ);
      cage.castShadow = opacity > 0.4;
      cage.receiveShadow = true;
      grp.add(cage);

      const isOminous = blockId === 'trial_spawner' && (!!b.ominous || props.ominous === 'true');
      const isEject = blockId === 'trial_spawner' && String(props.trial_spawner_state || b.trial_spawner_state || '') === 'ejecting_reward';
      const flameHex = isOminous ? 0x22d3ee : 0xff7b1c;
      const fireTexKey = isOminous ? 'soul_fire_0' : 'fire_0';
      const fireMat = this._makeStdMat(fireTexKey, opacity, {
        cutout: true, side: THREE.DoubleSide, depthWrite: false,
        color: 0xffffff,
        emissive: flameHex, emissiveIntensity: 0.78,
      });
      // W17-GL4 + W19-V4: Collapse 2 spawner flame planes onto 1 cached _getCrossedFireGeo() mesh (`soul_fire_0` when ominous!)
      const flameGrp = new THREE.Mesh(this._getCrossedFireGeo(), fireMat);
      flameGrp.scale.set(0.62, 0.62, 0.62);
      flameGrp.position.set(0, -0.06, 0);
      flameGrp.renderOrder = 3;
      grp.add(flameGrp);

      // W19-V4: Per-mob mini silhouette inside the spawner / trial_spawner cage!
      const mobPivot = new THREE.Group();
      const spMobKey = String(
        b.spawn_mob || props.spawn_mob || b.mob || props.mob ||
        b.block_entity?.SpawnData?.entity?.id || b.block_entity?.mob ||
        (blockId === 'trial_spawner' ? (isOminous ? 'breeze' : 'bogged') : 'zombie')
      ).toLowerCase().replace(/^minecraft:/, '');
      const miniInfo = this._getSpawnerMiniMobGeo(spMobKey);
      const miniColor = isOminous ? 0x6366f1 : (miniInfo.colorHex ?? (blockId === 'trial_spawner' ? 0x94a3b8 : 0x4d7c3f));
      const miniMob = new THREE.Mesh(miniInfo.geo, this._makeColorMat(miniColor, { emissive: flameHex, emissiveIntensity: 0.18 }));
      mobPivot.add(miniMob);
      grp.add(mobPivot);

      let ejectGlow = null;
      if (isEject) {
        const egMat = new THREE.MeshBasicMaterial({ color: flameHex, transparent: true, opacity: 0.45 * opacity, depthWrite: false });
        ejectGlow = new THREE.Mesh(this.geoCube, egMat);
        ejectGlow.scale.set(0.46, 0.56, 0.46);
        ejectGlow.position.set(0, 0.68, 0);
        ejectGlow.renderOrder = 4;
        grp.add(ejectGlow);
      }
      grp.userData.spawnerAnim = { mobPivot, flameGrp, ejectGlow };
      grp.userData.animated = true;
      return grp;
    }
    // Wave 14 Living Interiors: Active / Unlocking / Ejecting Vault!
    if (blockId === 'vault' && String(props.vault_state || b.vault_state || 'active') !== 'inactive') {
      const grp = new THREE.Group();
      const vState = String(props.vault_state || b.vault_state || 'active');
      const isOminous = !!b.ominous || props.ominous === 'true';
      const isUnlock = vState === 'unlocking';
      const isEject = vState === 'ejecting';
      const glowHex = isOminous ? 0x22d3ee : 0xf59e0b;

      const vaultCube = new THREE.Mesh(geo, this._makeSixFaceMats(cubeFaces, opacity, matOpts));
      vaultCube.rotation.set(rotX, rotY, rotZ);
      vaultCube.castShadow = opacity > 0.4;
      vaultCube.receiveShadow = true;
      grp.add(vaultCube);

      let keyholeGlow = null;
      if (isUnlock || isEject) {
        // Distinct unlocking/ejecting lifted top lid [1,14,1]->[15,17,15] + bright pulsing keyhole!
        const topTex = isOminous ? 'vault_top_ejecting_ominous' : 'vault_top_ejecting';
        const sideTex = isOminous ? 'vault_side_on_ominous' : 'vault_side_on';
        const lidMesh = this._makeMcElem([1, 14, 1], [15, 17, 15], {
          up: { tex: topTex }, down: { tex: topTex },
          north: { tex: sideTex }, south: { tex: sideTex }, east: { tex: sideTex }, west: { tex: sideTex },
        }, opacity);
        lidMesh.rotation.y = rotY;
        grp.add(lidMesh);
        if (isUnlock) {
          const khMat = new THREE.MeshBasicMaterial({ color: glowHex, transparent: true, opacity: 0.88 * opacity, depthWrite: false });
          keyholeGlow = new THREE.Mesh(this.geoCube, khMat);
          keyholeGlow.scale.set(0.24, 0.30, 0.04);
          const fVec = DIR_VEC[b.facing || props.facing || 'north'] || [0, 0, -1];
          keyholeGlow.position.set(fVec[0] * 0.515, -0.02, fVec[2] * 0.515);
          keyholeGlow.rotation.y = rotY;
          keyholeGlow.renderOrder = 4;
          grp.add(keyholeGlow);
        }
      }

      // Rotating floating preview item inside vault cutout window (uses 3D heavy_core_* block textures)
      const previewPivot = new THREE.Group();
      const rawDisplay = String(b.display_item || props.display_item || (isOminous ? 'heavy_core' : 'diamond')).toLowerCase().replace(/^minecraft:/, '');
      if (rawDisplay === 'heavy_core') {
        const hcRes = this._resolveGroupedBoxResources(
          ['heavy_core_side', 'heavy_core_side', 'heavy_core_top', 'heavy_core_bottom', 'heavy_core_side', 'heavy_core_side'],
          opacity,
          { emissive: glowHex, emissiveIntensity: 0.28 },
        );
        const hcMesh = new THREE.Mesh(hcRes.geo, hcRes.mat);
        hcMesh.scale.setScalar(0.32);
        previewPivot.add(hcMesh);
      } else {
        const allowed = { diamond: 'item_diamond', emerald: 'item_emerald', trial_key: 'item_trial_key', ominous_trial_key: 'item_ominous_trial_key' };
        const pTex = allowed[rawDisplay] || (isOminous ? 'item_ominous_trial_key' : 'item_diamond');
        const pMat = this._makeStdMat(pTex, opacity, { cutout: true, side: THREE.DoubleSide, emissive: glowHex, emissiveIntensity: 0.32 });
        const pq = new THREE.Mesh(this.geoItemFramePlane, pMat);
        pq.scale.set(0.56, 0.56, 1);
        pq.renderOrder = 3;
        previewPivot.add(pq);
      }
      grp.add(previewPivot);
      grp.userData.vaultAnim = { previewPivot, keyholeGlow };
      grp.userData.animated = true;
      return grp;
    }
    if (blockId === 'redstone_ore' || blockId === 'deepslate_redstone_ore') {
      const isOreLit = b.lit === true || props.lit === 'true';
      const oreMatOpts = {
        ...matOpts,
        ...(isOreLit ? { emissive: 0xffc4b8, emissiveIntensity: 0.22, emissiveMap: blockId } : {}),
      };
      const grp = new THREE.Group();
      const baseM = new THREE.Mesh(geo, this._makeStdMat(blockId, opacity, oreMatOpts));
      baseM.castShadow = opacity > 0.4;
      baseM.receiveShadow = true;
      grp.add(baseM);
      // W17-GL4: Collapse 4 redstone_ore sparks into 1 InstancedMesh (4 DC -> 1 DC)!
      const sparkMat = this._makeFullbrightMat(0xff3b30, { transparent: true, opacity: 0.90, depthWrite: false });
      const dustPos = [
        [ 0.36, 0.12,  0.54],
        [-0.32, 0.28, -0.54],
        [ 0.54, 0.05, -0.24],
        [-0.54, 0.22,  0.28],
      ];
      const sparksIM = new THREE.InstancedMesh(this.geoCube, sparkMat, dustPos.length);
      sparksIM.visible = isOreLit && opacity > 0.3;
      sparksIM.renderOrder = 4;
      sparksIM.frustumCulled = false;
      const spM = new THREE.Matrix4();
      const spQ = new THREE.Quaternion();
      const spP = new THREE.Vector3();
      const spS = new THREE.Vector3(0.06, 0.06, 0.06);
      for (let si = 0; si < dustPos.length; si++) {
        spP.set(dustPos[si][0], dustPos[si][1], dustPos[si][2]);
        spM.compose(spP, spQ, spS);
        sparksIM.setMatrixAt(si, spM);
      }
      sparksIM.instanceMatrix.needsUpdate = true;
      sparksIM.userData.basePositions = dustPos;
      grp.add(sparksIM);
      grp.userData.redstoneOreMesh = baseM;
      grp.userData.redstoneOreTex = blockId;
      grp.userData.redstoneOreSparks = sparksIM;
      grp.userData.animated = isOreLit;
      return grp;
    }
    if (blockId === 'wet_sponge') {
      const grp = new THREE.Group();
      const baseM = new THREE.Mesh(geo, this._makeStdMat('wet_sponge', opacity, matOpts));
      baseM.castShadow = opacity > 0.4;
      baseM.receiveShadow = true;
      grp.add(baseM);
      // W17-GL4: Collapse 3 wet_sponge drops into 1 InstancedMesh (3 DC -> 1 DC)!
      const dropMat = this._makeFullbrightMat(0x38bdf8, { transparent: true, opacity: 0.80, depthWrite: false });
      const dropXZ = [[-0.24, -0.18], [0.22, -0.12], [0.02, 0.24]];
      const dropsIM = new THREE.InstancedMesh(this.geoCube, dropMat, dropXZ.length);
      dropsIM.renderOrder = 4;
      dropsIM.frustumCulled = false;
      const dM = new THREE.Matrix4();
      const dQ = new THREE.Quaternion();
      const dP = new THREE.Vector3();
      const dS = new THREE.Vector3(0.048, 0.08, 0.048);
      for (let di = 0; di < dropXZ.length; di++) {
        dP.set(dropXZ[di][0], -0.56 - di * 0.14, dropXZ[di][1]);
        dM.compose(dP, dQ, dS);
        dropsIM.setMatrixAt(di, dM);
      }
      dropsIM.instanceMatrix.needsUpdate = true;
      dropsIM.userData.dropXZ = dropXZ;
      grp.add(dropsIM);
      grp.userData.wetSpongeDropsIM = dropsIM;
      grp.userData.animated = true;
      return grp;
    }
    if (blockId === 'glowstone' || blockId === 'sea_lantern' || blockId === 'shroomlight' || blockId === 'jack_o_lantern' || blockId === 'lava' || blockId === 'magma_block' || blockId.includes('froglight')) {
      matOpts.emissive = 0xffddaa;
      matOpts.emissiveIntensity = 0.22;
    } else if (blockId === 'note_block' && (b.powered || props.powered === 'true')) {
      const noteVal = Number(b.note ?? props.note ?? 0);
      this._spawnNoteParticle(bx + 0.5, by + 1.08, bz + 0.5, noteVal);
      const grp = new THREE.Group();
      const baseM = new THREE.Mesh(geo, this._makeSixFaceMats(cubeFaces, opacity, matOpts));
      baseM.castShadow = opacity > 0.4;
      baseM.receiveShadow = true;
      grp.add(baseM);
      // Floating pitch-colored 8-bit musical note above authentic wooden note_block (no purple tint washout!)
      const noteMat = new THREE.SpriteMaterial({
        map: this._getNoteSpriteTex(),
        color: notePitchHex(noteVal),
        transparent: true,
        opacity: 0.92,
        depthWrite: false,
      });
      const noteSp = new THREE.Sprite(noteMat);
      noteSp.scale.set(0.42, 0.42, 1);
      noteSp.position.set(0, 0.86, 0);
      noteSp.renderOrder = 5;
      grp.add(noteSp);
      grp.userData.noteSprite = noteSp;
      grp.userData.jukeboxNote = noteSp;
      grp.userData.animated = true;
      return grp;
    }
    if (blockId === 'jukebox' && (!!b.has_record || props.has_record === 'true' || !!props.record || (b.signal | 0) > 0)) {
      const grp = new THREE.Group();
      const baseM = new THREE.Mesh(geo, this._makeSixFaceMats(cubeFaces, opacity, matOpts));
      baseM.castShadow = opacity > 0.4;
      baseM.receiveShadow = true;
      grp.add(baseM);
      // Glowing record disc edge peeking in the top slot + gentle bobbing musical note sprite
      const slotGlow = new THREE.Mesh(
        this.geoCube,
        this._makeFullbrightMat(0x38bdf8, { opacity: 0.9 * opacity, transparent: true }),
      );
      slotGlow.scale.set(0.38, 0.03, 0.10);
      slotGlow.position.set(0, 0.51, 0);
      grp.add(slotGlow);
      const noteMat = new THREE.SpriteMaterial({
        map: this._getNoteSpriteTex(),
        color: notePitchHex(((b.signal | 0) * 2) % 25),
        transparent: true,
        opacity: 0.88,
        depthWrite: false,
      });
      const noteSp = new THREE.Sprite(noteMat);
      noteSp.scale.set(0.38, 0.38, 1);
      noteSp.position.set(0, 0.82, 0);
      noteSp.renderOrder = 5;
      grp.add(noteSp);
      grp.userData.jukeboxNote = noteSp;
      grp.userData.animated = true;
      return grp;
    }
    if (blockId === 'slime_block' || blockId === 'honey_block') {
      const grp = new THREE.Group();
      const isSlime = blockId === 'slime_block';
      const coreMin = isSlime ? 3 : 1;
      const coreMax = isSlime ? 13 : 15;
      const coreUv = [coreMin, coreMin, coreMax, coreMax];
      // Render inner core opaque (depthWrite=true, renderOrder=0) when full opacity so it never depth-fights translucent gel shell
      const coreOpts = opacity >= 0.99
        ? { transparent: false, depthWrite: true }
        : { depthWrite: true };
      const coreFaces = isSlime
        ? {
            east: { tex: 'slime_block', uv: coreUv, opts: coreOpts }, west: { tex: 'slime_block', uv: coreUv, opts: coreOpts },
            up: { tex: 'slime_block', uv: coreUv, opts: coreOpts }, down: { tex: 'slime_block', uv: coreUv, opts: coreOpts },
            south: { tex: 'slime_block', uv: coreUv, opts: coreOpts }, north: { tex: 'slime_block', uv: coreUv, opts: coreOpts },
          }
        : {
            east: { tex: 'honey_block_side', uv: coreUv, opts: coreOpts }, west: { tex: 'honey_block_side', uv: coreUv, opts: coreOpts },
            up: { tex: 'honey_block_top', uv: coreUv, opts: coreOpts }, down: { tex: 'honey_block_bottom', uv: coreUv, opts: coreOpts },
            south: { tex: 'honey_block_side', uv: coreUv, opts: coreOpts }, north: { tex: 'honey_block_side', uv: coreUv, opts: coreOpts },
          };
      const coreMesh = this._makeMcElem([coreMin, coreMin, coreMin], [coreMax, coreMax, coreMax], coreFaces, opacity, null, { castShadow: false, receiveShadow: false });
      coreMesh.renderOrder = opacity >= 0.99 ? 0 : 1;
      grp.add(coreMesh);
      if (geo) {
        const outerMatOpts = { ...matOpts, transparent: true, depthWrite: false };
        const mats = this._makeSixFaceMats(faces, opacity, outerMatOpts);
        const outer = new THREE.Mesh(geo, mats);
        outer.castShadow = false;
        outer.receiveShadow = false;
        outer.renderOrder = 2;
        grp.add(outer);
      }
      return grp;
    }
    const mats = this._makeSixFaceMats(cubeFaces, opacity, matOpts);
    const m = new THREE.Mesh(geo, mats);
    m.rotation.set(rotX, rotY, rotZ);
    m.castShadow = !isTranslucentBlock && opacity > 0.4;
    m.receiveShadow = !isTranslucentBlock;
    if (isTranslucentBlock) m.renderOrder = 2;
    return m;
  }

  /**
   * Render clean, architectural 3D Causal Backtrace Arcs.
   */
  setCausalEdges(edges) {
    this.lastCausalEdges = edges || [];
    this._clearGroup(this.causalGroup);
    if (!this.lastCausalEdges.length) {
      this.requestRender();
      return;
    }

    const upAxis = new THREE.Vector3(0, 1, 0);
    for (let i = 0; i < this.lastCausalEdges.length; i++) {
      const e = this.lastCausalEdges[i];
      if (!e.from_pos || !e.to_pos) continue;
      const p1 = new THREE.Vector3(e.from_pos[0] + 0.5, e.from_pos[1] + 0.72, e.from_pos[2] + 0.5);
      const p2 = new THREE.Vector3(e.to_pos[0] + 0.5, e.to_pos[1] + 0.72, e.to_pos[2] + 0.5);
      if (p1.distanceTo(p2) < 0.05) continue;

      const mid = p1.clone().add(p2).multiplyScalar(0.5);
      mid.y += 0.36 + 0.07 * Math.min(4, p1.distanceTo(p2));

      const curve = new THREE.QuadraticBezierCurve3(p1, mid, p2);
      const tubeGeo = new THREE.TubeGeometry(curve, 20, 0.036, 8, false);
      tubeGeo.userData.disposeGeo = true;
      const mat = i === 0 ? this._causalMatPrimary : this._causalMatSecondary;
      const lineMat = i === 0 ? this._causalLinePrimary : this._causalLineSecondary;
      const tube = new THREE.Mesh(tubeGeo, mat);
      this.causalGroup.add(tube);

      const dir = p2.clone().sub(mid).normalize();
      const cone = new THREE.Mesh(this.geoCausalCone, mat);
      cone.position.copy(p2).addScaledVector(dir, -0.12);
      cone.quaternion.setFromUnitVectors(upAxis, dir);
      this.causalGroup.add(cone);

      const ring = new THREE.LineSegments(this.geoCausalRingEdges, lineMat);
      ring.position.set(e.to_pos[0] + 0.5, e.to_pos[1] + 0.5, e.to_pos[2] + 0.5);
      this.causalGroup.add(ring);
    }
    this.requestRender();
  }

  // --- Camera Keyframe Spline & Deterministic WebM Recorder ---
  addKeyframe() {
    this.keyframes.push({
      pos: this.camera.position.clone(),
      target: this.controls.target.clone(),
    });
    return this.keyframes.length;
  }

  setOrbitPreset() {
    const tgt = this.controls.target.clone();
    const radius = Math.max(6, this.camera.position.distanceTo(tgt));
    const h = Math.max(3.5, this.camera.position.y - tgt.y);
    this.keyframes = [];
    for (let i = 0; i <= 4; i++) {
      const a = (i / 4) * Math.PI * 2;
      this.keyframes.push({
        pos: new THREE.Vector3(tgt.x + Math.cos(a) * radius, tgt.y + h, tgt.z + Math.sin(a) * radius),
        target: tgt.clone(),
      });
    }
    return this.keyframes.length;
  }

  clearKeyframes() {
    this.keyframes = [];
  }

  playSpline(durationSec = 6, onTick = null, onDone = null) {
    if (this.keyframes.length < 2) {
      this.setOrbitPreset();
    }
    const posCurve = new THREE.CatmullRomCurve3(this.keyframes.map((k) => k.pos));
    const tgtCurve = new THREE.CatmullRomCurve3(this.keyframes.map((k) => k.target));
    const start = performance.now();
    this.splineAnim = {
      posCurve,
      tgtCurve,
      start,
      durationMs: durationSec * 1000,
      lastStepTime: start,
      onTick,
      onDone,
    };
    this.requestRender();
  }

  async recordWebM(durationSec = 6, stepSimCb = null) {
    if (typeof MediaRecorder === 'undefined' || !this.canvas.captureStream) {
      throw new Error('MediaRecorder / canvas.captureStream is not supported in this browser.');
    }
    const stream = this.canvas.captureStream(30);
    const mime = MediaRecorder.isTypeSupported('video/webm;codecs=vp9')
      ? 'video/webm;codecs=vp9'
      : 'video/webm';
    const recorder = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: 6_000_000 });
    const chunks = [];
    recorder.ondataavailable = (e) => { if (e.data && e.data.size > 0) chunks.push(e.data); };

    return await new Promise((resolve, reject) => {
      recorder.onerror = (e) => reject(e.error || new Error('Recording error'));
      recorder.onstop = () => resolve(new Blob(chunks, { type: mime }));
      recorder.start(100);
      this.playSpline(durationSec, stepSimCb, () => {
        setTimeout(() => {
          if (recorder.state !== 'inactive') recorder.stop();
        }, 120);
      });
    });
  }

  /**
   * 1-Click 6-Angle Engineering Blueprint PNG Sheet (1920x1200, 3x2 views: Iso 3/4 NE, Top, Front, Back, Left, Right).
   * Saves and restores live camera, controls, renderer size, pixelRatio, and viewport helpers in `finally {}`.
   */
  async renderSixAngleBlueprintPng(meta = {}) {
    const savedPos = this.camera.position.clone();
    const savedUp = this.camera.up.clone();
    const savedTgt = this.controls.target.clone();
    const savedFov = this.camera.fov;
    const savedAspect = this.camera.aspect;
    const savedNear = this.camera.near;
    const savedFar = this.camera.far;
    const savedSize = this.renderer.getSize(new THREE.Vector2());
    const savedPr = this.renderer.getPixelRatio();
    const savedSelVis = this.selectionBox.visible;
    const savedHoverVis = this.hoverBox.visible;
    const savedGhostVis = this.ghostGroup.visible;

    const SHEET_W = 1920;
    const SHEET_H = 1200;
    const PANEL_W = 600;
    const PANEL_H = 520;

    const outCanvas = document.createElement('canvas');
    outCanvas.width = SHEET_W;
    outCanvas.height = SHEET_H;
    const ctx = outCanvas.getContext('2d');

    try {
      this.selectionBox.visible = false;
      this.hoverBox.visible = false;
      this.ghostGroup.visible = false;

      // Compute tight circuit bounding box & sphere
      const wb = this._ensureWorldBounds();
      let minX = wb.minX, minY = wb.minY, minZ = wb.minZ;
      let maxX = wb.maxX, maxY = wb.maxY, maxZ = wb.maxZ;
      if (!Number.isFinite(minX)) {
        if (this.lastBlocks && this.lastBlocks.length) {
          for (const b of this.lastBlocks) {
            if (!b?.pos) continue;
            minX = Math.min(minX, b.pos[0]); maxX = Math.max(maxX, b.pos[0]);
            minY = Math.min(minY, b.pos[1]); maxY = Math.max(maxY, b.pos[1]);
            minZ = Math.min(minZ, b.pos[2]); maxZ = Math.max(maxZ, b.pos[2]);
          }
        }
      }
      if (!Number.isFinite(minX)) {
        minX = 0; maxX = 5; minY = 0; maxY = 3; minZ = 0; maxZ = 5;
      }
      const dimW = Math.max(1, maxX - minX + 1);
      const dimH = Math.max(1, maxY - minY + 1);
      const dimD = Math.max(1, maxZ - minZ + 1);
      const cx = (minX + maxX + 1) * 0.5;
      const cy = (minY + maxY + 1) * 0.5;
      const cz = (minZ + maxZ + 1) * 0.5;
      const radius = Math.max(2.2, Math.hypot(dimW, dimH, dimD) * 0.5);

      const fov = 38;
      this.camera.fov = fov;
      this.camera.aspect = PANEL_W / PANEL_H;
      this.camera.near = 0.1;
      this.camera.far = Math.max(400, radius * 16);
      this.camera.updateProjectionMatrix();
      this.renderer.setPixelRatio(1);
      this.renderer.setSize(PANEL_W, PANEL_H, false);

      const dist = (radius / Math.sin((fov * Math.PI) / 360)) * 1.15;

      // Blueprint background & header bar
      ctx.fillStyle = '#0b0e14';
      ctx.fillRect(0, 0, SHEET_W, SHEET_H);
      ctx.fillStyle = '#111622';
      ctx.fillRect(0, 0, SHEET_W, 74);
      ctx.fillStyle = '#253045';
      ctx.fillRect(0, 74, SHEET_W, 2);

      const titleName = String(meta.name || 'Untitled Circuit');
      const versionStr = String(meta.version || 'Java 1.21.4');
      const blkCount = meta.blockCount ?? (this.lastBlocks ? this.lastBlocks.length : 0);
      const entCount = meta.entityCount ?? (this.lastEntities ? this.lastEntities.length : 0);
      const gtVal = meta.gt ?? 0;

      ctx.fillStyle = '#7cc4fa';
      ctx.font = '700 12px ui-monospace, monospace';
      ctx.fillText('RSENGINEMC STUDIO // 6-ANGLE ENGINEERING BLUEPRINT', 30, 26);

      ctx.fillStyle = '#f1f5f9';
      ctx.font = '700 24px system-ui, -apple-system, sans-serif';
      ctx.fillText(titleName, 30, 56);

      const badges = [
        versionStr,
        `${dimW}x${dimH}x${dimD}`,
        `${blkCount} BLOCKS`,
        `${entCount} ENTITIES`,
        `GT ${gtVal}`,
      ];
      ctx.font = '600 13px ui-monospace, monospace';
      let bxRight = SHEET_W - 30;
      for (let bi = badges.length - 1; bi >= 0; bi--) {
        const txt = badges[bi];
        const tw = ctx.measureText(txt).width + 20;
        bxRight -= tw;
        ctx.fillStyle = '#182032';
        ctx.fillRect(bxRight, 24, tw, 28);
        ctx.strokeStyle = '#31405c';
        ctx.lineWidth = 1;
        ctx.strokeRect(bxRight + 0.5, 24.5, tw - 1, 27);
        ctx.fillStyle = bi === 0 ? '#7cc4fa' : '#cbd5e1';
        ctx.fillText(txt, bxRight + 10, 42);
        bxRight -= 10;
      }

      const views = [
        { title: 'ISO 3/4 NE', dir: [0.74, 0.56, 0.84], up: [0, 1, 0], axis: '+X / +Y / +Z' },
        { title: 'TOP (+Y)',   dir: [0.001, 1.0, 0.03], up: [0, 0, -1], axis: '+X RIGHT · -Z UP' },
        { title: 'FRONT (-Z)', dir: [0, 0.06, -1],      up: [0, 1, 0], axis: '-X RIGHT · +Y UP' },
        { title: 'BACK (+Z)',  dir: [0, 0.06, 1],       up: [0, 1, 0], axis: '+X RIGHT · +Y UP' },
        { title: 'LEFT (-X)',  dir: [-1, 0.06, 0],      up: [0, 1, 0], axis: '+Z RIGHT · +Y UP' },
        { title: 'RIGHT (+X)', dir: [1, 0.06, 0],       up: [0, 1, 0], axis: '-Z RIGHT · +Y UP' },
      ];

      const vDir = new THREE.Vector3();
      const invQ = new THREE.Quaternion();
      const axVec = new THREE.Vector3();

      for (let vi = 0; vi < views.length; vi++) {
        const vw = views[vi];
        const col = vi % 3;
        const row = (vi / 3) | 0;
        const px = 30 + col * (PANEL_W + 30);
        const py = 90 + row * (PANEL_H + 16);

        vDir.set(vw.dir[0], vw.dir[1], vw.dir[2]).normalize();
        this.camera.up.set(vw.up[0], vw.up[1], vw.up[2]);
        this.camera.position.set(cx + vDir.x * dist, cy + vDir.y * dist, cz + vDir.z * dist);
        this.camera.lookAt(cx, cy, cz);
        this.camera.updateMatrixWorld(true);
        this.renderer.render(this.scene, this.camera);

        ctx.drawImage(this.renderer.domElement, px, py, PANEL_W, PANEL_H);

        // Panel CAD frame
        ctx.strokeStyle = '#293548';
        ctx.lineWidth = 1.5;
        ctx.strokeRect(px + 0.75, py + 0.75, PANEL_W - 1.5, PANEL_H - 1.5);

        // Top-left title badge
        ctx.fillStyle = 'rgba(11, 14, 20, 0.84)';
        ctx.fillRect(px + 10, py + 10, 138, 24);
        ctx.strokeStyle = '#364663';
        ctx.lineWidth = 1;
        ctx.strokeRect(px + 10.5, py + 10.5, 137, 23);
        ctx.fillStyle = '#e2e8f0';
        ctx.font = '700 12px ui-monospace, monospace';
        ctx.fillText(vw.title, px + 18, py + 26);

        // Top-right axis orientation caption
        ctx.font = '600 11px ui-monospace, monospace';
        const axW = ctx.measureText(vw.axis).width + 16;
        ctx.fillStyle = 'rgba(11, 14, 20, 0.78)';
        ctx.fillRect(px + PANEL_W - axW - 10, py + 10, axW, 22);
        ctx.fillStyle = '#94a3b8';
        ctx.fillText(vw.axis, px + PANEL_W - axW - 2, py + 25);

        // Bottom-right projected RGB compass triad
        const tx = px + PANEL_W - 36;
        const ty = py + PANEL_H - 34;
        ctx.fillStyle = 'rgba(11, 14, 20, 0.76)';
        ctx.beginPath();
        ctx.arc(tx, ty, 24, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = '#334155';
        ctx.lineWidth = 1;
        ctx.stroke();

        invQ.copy(this.camera.quaternion).invert();
        const axes = [
          { v: [1, 0, 0], c: '#ef4444', l: 'X' },
          { v: [0, 1, 0], c: '#22c55e', l: 'Y' },
          { v: [0, 0, 1], c: '#3b82f6', l: 'Z' },
        ];
        ctx.font = '700 10px ui-monospace, monospace';
        for (const a of axes) {
          axVec.set(a.v[0], a.v[1], a.v[2]).applyQuaternion(invQ);
          const ex = tx + axVec.x * 16;
          const ey = ty - axVec.y * 16;
          ctx.strokeStyle = a.c;
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.moveTo(tx, ty);
          ctx.lineTo(ex, ey);
          ctx.stroke();
          ctx.fillStyle = a.c;
          ctx.fillText(a.l, tx + axVec.x * 20 - 3, ty - axVec.y * 20 + 3);
        }
      }

      // Footer bar with scale & port legend
      ctx.fillStyle = '#111622';
      ctx.fillRect(0, SHEET_H - 46, SHEET_W, 46);
      ctx.fillStyle = '#253045';
      ctx.fillRect(0, SHEET_H - 46, SHEET_W, 2);

      const inNames = Array.isArray(meta.inputs) ? meta.inputs.map((p) => p.name).slice(0, 8).join(', ') : '';
      const outNames = Array.isArray(meta.outputs) ? meta.outputs.map((p) => p.name).slice(0, 8).join(', ') : '';
      const xrayStr = (Number.isFinite(this.xray.minY) || Number.isFinite(this.xray.maxY))
        ? `X-RAY Y:[${Number.isFinite(this.xray.minY) ? this.xray.minY : '-'}..${Number.isFinite(this.xray.maxY) ? this.xray.maxY : '+'}]`
        : 'X-RAY: OFF';
      const legendParts = [`SCALE: 1 BLOCK = 1.0m`, xrayStr];
      if (inNames) legendParts.push(`IN: ${inNames}`);
      if (outNames) legendParts.push(`OUT: ${outNames}`);

      ctx.fillStyle = '#94a3b8';
      ctx.font = '600 12px ui-monospace, monospace';
      ctx.fillText(legendParts.join('   |   '), 30, SHEET_H - 18);

      ctx.fillStyle = '#64748b';
      const rightLabel = 'RSEngineMC Deterministic Redstone CAD';
      const rw = ctx.measureText(rightLabel).width;
      ctx.fillText(rightLabel, SHEET_W - 30 - rw, SHEET_H - 18);

      return await new Promise((resolve, reject) => {
        outCanvas.toBlob((blob) => {
          if (blob) resolve(blob);
          else reject(new Error('Failed to encode 6-angle blueprint PNG.'));
        }, 'image/png');
      });
    } finally {
      this.camera.up.copy(savedUp);
      this.camera.position.copy(savedPos);
      this.controls.target.copy(savedTgt);
      this.camera.fov = savedFov;
      this.camera.aspect = savedAspect;
      this.camera.near = savedNear;
      this.camera.far = savedFar;
      this.camera.updateProjectionMatrix();
      this.renderer.setPixelRatio(savedPr);
      this.renderer.setSize(savedSize.x, savedSize.y, false);
      this.selectionBox.visible = savedSelVis;
      this.hoverBox.visible = savedHoverVis;
      this.ghostGroup.visible = savedGhostVis;
      this.controls.update();
      this.renderer.render(this.scene, this.camera);
      this.requestRender();
    }
  }

  _hasFlyKeyDown() {
    if (!this.keysDown.size) return false;
    for (const k of this.keysDown) {
      if (FLY_KEYS.has(k)) return true;
    }
    return false;
  }

  _applyKeyboardFly(dt) {
    if (!this._hasFlyKeyDown()) return false;
    const speed = 10 * dt;
    const forward = this._tmpVec3;
    this.camera.getWorldDirection(forward);
    const right = this._tmpVec3b.crossVectors(forward, this.camera.up).normalize();
    const move = this._tmpVec3c.set(0, 0, 0);
    if (this.keysDown.has('KeyW')) move.add(forward);
    if (this.keysDown.has('KeyS')) move.sub(forward);
    if (this.keysDown.has('KeyD')) move.add(right);
    if (this.keysDown.has('KeyA')) move.sub(right);
    if (this.keysDown.has('KeyE')) move.y += 1;
    if (this.keysDown.has('KeyQ') || this.keysDown.has('ShiftLeft')) move.y -= 1;
    if (move.lengthSq() > 0) {
      move.normalize().multiplyScalar(speed);
      this.camera.position.add(move);
      this.controls.target.add(move);
      return true;
    }
    return false;
  }

  _initLoop() {
    this._loop = (now) => {
      this._rafId = 0;
      const dt = Math.min(0.1, Math.max(0, (now - this._lastNow) / 1000));
      this._lastNow = now;

      const hadPending = this._needsRender;
      this._needsRender = false;

      const flyMoved = this._applyKeyboardFly(dt);

      // Authentic Minecraft dropped item gentle spin & bob + Breeze/Blaze/Ghast/Warden/Shulker animations
      let spinning = false;
      if (this._endCrystalEntries.length > 0) {
        spinning = true;
        this._updateEndCrystalPools(now * 0.0022);
      }
      if (this._activeNoteBlocks.size > 0) {
        spinning = true;
        this._updateGlobalNoteQuadPool(now * 0.0022);
      }
      if (this._activeSculkSensors.size > 0) {
        spinning = true;
        this._updateGlobalSculkTendrilPool(now * 0.0022);
      }
      if (this._activeSpawners.size > 0) {
        spinning = true;
        this._updateGlobalSpawnerMobPool(now * 0.0022);
      }
      if (this._activeBubbleColumns.size > 0) {
        spinning = true;
        this._updateGlobalBubbleColumnPool(now * 0.0022);
      }
      if (this._breezeRingEntries.length > 0) {
        spinning = true;
        this._updateBreezeRingPool(now * 0.0022);
      }
      if (this._mobEffectEntries.length > 0 || this._mobAirBubbleEntries.length > 0) {
        spinning = true;
        this._updateMobEffectPools(now * 0.0022);
      }
      if (this._hasSpinningEntities) {
        const t = now * 0.0022;
        let updatedGuardianBeam = false;
        for (const ch of this.entityGroup.children) {
          const ud = ch.userData;
          if (!ud) continue;
          if (ud.isDroppedItem) {
            spinning = true;
            ch.rotation.y = t;
            if (ch.children[0]) ch.children[0].position.y = Math.sin(t * 1.4) * 0.05;
          } else if (ud.breezeRings) {
            spinning = true;
            if (this._breezeWindTex) {
              this._breezeWindTex.offset.x = (now * 0.0014) % 1;
            }
            const rings = ud.breezeRings;
            for (let ri = 0; ri < rings.length; ri++) {
              rings[ri].rotation.y = t * (ri % 2 === 0 ? 1.8 : -2.3) + ri * 1.1;
            }
          } else if (ud.blazeTiers) {
            spinning = true;
            const tiers = ud.blazeTiers;
            for (let ti = 0; ti < tiers.length; ti++) {
              const tier = tiers[ti];
              tier.rotation.y = t * (tier.userData.speed || 1.5) + ti * 1.2;
              tier.position.y = (tier.userData.baseY || 0.8) + Math.sin(t * 2.1 + ti * 2.0) * 0.055;
            }
          } else if (ud.ghastTentacles) {
            spinning = true;
            const tents = ud.ghastTentacles;
            for (let ti = 0; ti < tents.length; ti++) {
              const piv = tents[ti];
              const ph = piv.userData.phase || 0;
              piv.rotation.x = Math.sin(t * 1.65 + ph) * 0.24;
              piv.rotation.z = Math.cos(t * 1.15 + ph) * 0.11;
            }
          } else if (ud.wardenGlow) {
            spinning = true;
            // Bioluminescent heartbeat pulse scaled smoothly by ent.warden_anger (0..150)!
            const angerFrac = Math.max(0, Math.min(1, (Number(ud.wardenAnger) || 0) / 150));
            const freq = 2.4 + angerFrac * 6.8;
            const beat = 0.5 + 0.5 * Math.sin(t * freq);
            ud.wardenGlow.opacity = 0.30 + angerFrac * 0.20 + beat * beat * (0.50 + angerFrac * 0.18);
          } else if (ud.curingShake) {
            spinning = true;
            ch.rotation.z = Math.sin(t * 28.0) * 0.065;
          } else if (ud.striderShiver) {
            spinning = true;
            ch.rotation.z = Math.sin(t * 36.0) * 0.055;
          } else if (ud.shulkerBullet) {
            spinning = true;
            ud.shulkerBullet.outer.rotation.set(t * 2.1, t * 3.2, t * 1.4);
            ud.shulkerBullet.inner.rotation.set(-t * 2.8, -t * 1.9, t * 2.5);
          } else if (ud.guardianBeam) {
            spinning = true;
            if (!updatedGuardianBeam) {
              updatedGuardianBeam = true;
              const pulse = 0.5 + 0.5 * Math.sin(t * 7.0);
              const gMat = this._guardianBeamMat || ud.guardianBeam.material;
              gMat.color.setRGB(0.45 + pulse * 0.55, 0.85 - pulse * 0.45, 0.95 - pulse * 0.85);
              gMat.opacity = 0.65 + pulse * 0.30;
            }
          } else if (ud.shulkerLid) {
            spinning = true;
            const lid = ud.shulkerLid;
            const baseY = lid.userData.baseY ?? 0.67;
            if (lid.userData.explicitPeek !== undefined) {
              const p = lid.userData.explicitPeek;
              lid.position.y = baseY + p * 0.42 + (p > 0 ? Math.sin(t * 1.4) * 0.015 : 0);
              lid.rotation.y = p * 0.55;
            } else {
              const peek = 0.5 + 0.5 * Math.sin(t * 0.85);
              lid.position.y = baseY + 0.04 + peek * 0.14;
              lid.rotation.y = peek * 0.42;
            }
          } else if (ud.beeWings) {
            spinning = true;
            const flap = Math.sin(t * 22.0) * 0.58;
            ud.beeWings[0].rotation.z = flap;
            ud.beeWings[1].rotation.z = -flap;
          } else if (ud.allayWings) {
            spinning = true;
            const flap = Math.sin(t * 8.5) * 0.45;
            ud.allayWings[0].rotation.y = -0.35 + flap;
            ud.allayWings[1].rotation.y = 0.35 - flap;
          } else if (ud.vexWings) {
            spinning = true;
            const flap = Math.sin(t * 15.0) * 0.55;
            ud.vexWings[0].rotation.y = -0.4 + flap;
            ud.vexWings[1].rotation.y = 0.4 - flap;
          } else if (ud.windCharge) {
            spinning = true;
            if (this._breezeWindTex) {
              this._breezeWindTex.offset.x = (now * 0.0024) % 1;
            }
            ud.windCharge.shell.rotation.y = t * 4.5;
            ud.windCharge.shell.rotation.x = t * 2.2;
            ud.windCharge.core.rotation.y = -t * 5.2;
          } else if (ud.phantomWings) {
            spinning = true;
            const flap = Math.sin(t * 3.8) * 0.42;
            ud.phantomWings[0].rotation.z = flap;
            ud.phantomWings[1].rotation.z = -flap;
          } else if (ud.evokerFangs) {
            spinning = true;
            const snap = Math.abs(Math.sin(t * 5.2));
            ud.evokerFangs.jawL.rotation.z = 0.08 + snap * 0.62;
            ud.evokerFangs.jawR.rotation.z = -(0.08 + snap * 0.62);
          } else if (ud.areaEffectCloud) {
            spinning = true;
            const pulse = 0.96 + Math.sin(t * 3.0) * 0.04;
            ud.areaEffectCloud.ring.scale.set(pulse, 1, pulse);
            ud.areaEffectCloud.ring.rotation.y = t * 0.85;
          } else if (ud.endCrystal) {
            spinning = true;
            const ec = ud.endCrystal;
            ec.pivot.position.y = ec.baseY + Math.sin(t * 2.2) * 0.14;
            ec.outer.rotation.y = t * 1.4;
            ec.outer.rotation.x = Math.PI / 4 + t * 0.7;
            ec.mid.rotation.y = -t * 1.9;
            ec.mid.rotation.z = t * 0.9;
            ec.core.rotation.y = t * 2.6;
            if (ud.crystalBeam) {
              ud.crystalBeam[0].material.opacity = 0.44 + 0.26 * (0.5 + 0.5 * Math.sin(t * 5.0));
            }
          }
        }
        if (spinning && this._dynMobBuckets.length > 0) {
          this._updateDynamicMobAtlasBatch();
        }
      }

      // Track 2.5: Zero-extra-draw-call vertical strip animation for chunk-batched fire_0, soul_fire_0, nether_portal & burning mobs!
      if ((this._animatedChunkTiles.size > 0 || this._hasBurningMobs) && this.textures?.animateStripTile) {
        spinning = true;
        if (now - this._lastAnimTileMs >= 95) {
          this._lastAnimTileMs = now;
          this._animTileFrame++;
          for (const tk of this._animatedChunkTiles) {
            if (this.textures.animateStripTile(tk, this._animTileFrame) && this.chunkAtlas) {
              this.chunkAtlas.syncTile(tk);
            }
          }
          if (this._hasBurningMobs) {
            if (!this._animatedChunkTiles.has('fire_0')) {
              this.textures.animateStripTile('fire_0', this._animTileFrame);
            }
            if (this.entityAtlas) this.entityAtlas.syncTile('fire_0');
          }
        }
      }

      // Active block animations: Sculk tendrils, Beacon beam rotation/scroll, Conduit cage/eye, Jukebox note, Dragon/Piglin heads!
      if (this._animatedBlockNodes.size > 0) {
        const t = now * 0.0022;
        if (this._beaconBeamTex) {
          this._beaconBeamTex.offset.y = -(now * 0.00055) % 1;
        }
        if (this._beaconBeamOuterTex) {
          this._beaconBeamOuterTex.offset.y = (now * 0.00038) % 1;
        }
        for (const bnode of this._animatedBlockNodes) {
          const ud = bnode.userData;
          if (!ud) continue;
          if (ud.dragonJaw) {
            spinning = true;
            ud.dragonJaw.rotation.x = 0.22 + Math.sin(t * 7.5) * 0.20;
          }
          if (ud.piglinEars) {
            spinning = true;
            const flap = Math.sin(t * 8.5) * 0.30;
            ud.piglinEars[0].rotation.z = -0.45 + flap;
            ud.piglinEars[1].rotation.z = 0.45 - flap;
          }
          if (ud.sculkTendrilInstanced && ud.sculkLit) {
            spinning = true;
            const tIM = ud.sculkTendrilInstanced;
            const specs = ud.sculkTendrilSpecs || [];
            const tPos = this._tmpVec3;
            const tSc = this._tmpVec3b.set(1, 1, 1);
            const tQ = new THREE.Quaternion();
            const tE = new THREE.Euler(0, 0, 0, 'YXZ');
            const tM = new THREE.Matrix4();
            for (let ti = 0; ti < specs.length; ti++) {
              const ts = specs[ti];
              tPos.set(ts.ox / 16 - 0.5, 0, ts.oz / 16 - 0.5);
              tE.set(0, (ts.angle * Math.PI) / 180, Math.sin(t * 9.0 + ti * 1.5) * 0.24, 'YXZ');
              tQ.setFromEuler(tE);
              tM.compose(tPos, tQ, tSc);
              tIM.setMatrixAt(ti, tM);
            }
            tIM.instanceMatrix.needsUpdate = true;
          } else if (ud.sculkTendrils && ud.sculkLit) {
            spinning = true;
            for (let ti = 0; ti < ud.sculkTendrils.length; ti++) {
              ud.sculkTendrils[ti].rotation.z = Math.sin(t * 9.0 + ti * 1.5) * 0.24;
            }
          }
          if (ud.beaconBeam) {
            spinning = true;
            ud.beaconBeam.core.rotation.y = t * 0.55;
            ud.beaconBeam.sheath.rotation.y = -t * 0.35;
          }
          if (ud.conduitAnim) {
            spinning = true;
            const ca = ud.conduitAnim;
            ca.cage.rotation.y = t * 0.9;
            ca.cage.rotation.x = Math.sin(t * 0.6) * 0.45;
            ca.eye.position.y = Math.sin(t * 2.0) * 0.055;
            ca.eye.rotation.y = -t * 1.2;
            ca.wind.rotation.y = -t * 2.2;
            ca.wind.rotation.z = Math.sin(t * 1.3) * 0.32;
          }
          if (ud.jukeboxNote) {
            spinning = true;
            const sp = ud.jukeboxNote;
            const cyc = (t * 0.65) % 1;
            sp.position.y = 0.66 + cyc * 0.52;
            sp.material.opacity = cyc < 0.7 ? 0.92 : (1 - (cyc - 0.7) / 0.3) * 0.92;
          }
          if (ud.lightningSparks && ud.lightningSparks.visible) {
            spinning = true;
            const chs = ud.lightningSparks.children;
            ud.lightningSparks.rotation.y = t * 5.2;
            for (let si = 0; si < chs.length; si++) {
              const sp = chs[si];
              const bp = sp.userData.basePos;
              const j = Math.sin(t * 28 + si * 2.1);
              sp.position.set(bp[0] * (1 + j * 0.18), bp[1] + Math.cos(t * 22 + si * 1.7) * 0.045, bp[2] * (1 - j * 0.18));
              sp.rotation.z = j * 0.65;
            }
          }
          if (ud.wetSpongeDropsIM) {
            spinning = true;
            const dIM = ud.wetSpongeDropsIM;
            const xzs = dIM.userData.dropXZ || [];
            const dM = new THREE.Matrix4();
            const dQ = new THREE.Quaternion();
            const dP = this._tmpVec3;
            const dS = this._tmpVec3b;
            for (let di = 0; di < xzs.length; di++) {
              const cyc = (t * 0.55 + di * 0.33) % 1;
              dP.set(xzs[di][0], -0.52 - cyc * 0.46, xzs[di][1]);
              dS.set(0.048, 0.055 + cyc * 0.045, 0.048);
              dM.compose(dP, dQ, dS);
              dIM.setMatrixAt(di, dM);
            }
            dIM.instanceMatrix.needsUpdate = true;
          }
          if (ud.redstoneOreSparks && ud.redstoneOreSparks.visible) {
            spinning = true;
            const sIM = ud.redstoneOreSparks;
            const bps = sIM.userData.basePositions || [];
            const sM = new THREE.Matrix4();
            const sQ = new THREE.Quaternion();
            const sP = this._tmpVec3;
            const sS = this._tmpVec3b;
            for (let si = 0; si < bps.length; si++) {
              const bp = bps[si];
              const cyc = (t * 0.75 + si * 0.25) % 1;
              const sc = cyc < 0.75 ? 0.062 : (1 - (cyc - 0.75) / 0.25) * 0.062;
              const sVal = Math.max(0.005, sc);
              sP.set(bp[0], -0.35 + cyc * 0.92, bp[2]);
              sS.set(sVal, sVal, sVal);
              sM.compose(sP, sQ, sS);
              sIM.setMatrixAt(si, sM);
            }
            sIM.instanceMatrix.needsUpdate = true;
          }
          if (ud.spawnerAnim) {
            spinning = true;
            const sa = ud.spawnerAnim;
            sa.mobPivot.rotation.y = t * 2.6;
            sa.mobPivot.position.y = Math.sin(t * 2.0) * 0.04;
            sa.flameGrp.rotation.y = -t * 0.85;
            if (sa.ejectGlow) {
              const p = 0.5 + 0.5 * Math.sin(t * 5.0);
              sa.ejectGlow.material.opacity = 0.22 + p * 0.42;
              sa.ejectGlow.scale.y = 0.46 + p * 0.24;
            }
          }
          if (ud.vaultAnim) {
            spinning = true;
            const va = ud.vaultAnim;
            va.previewPivot.rotation.y = t * 1.9;
            va.previewPivot.position.y = Math.sin(t * 2.4) * 0.05;
            if (va.keyholeGlow) {
              va.keyholeGlow.material.opacity = 0.45 + 0.5 * (0.5 + 0.5 * Math.sin(t * 6.0));
            }
          }
          if (ud.bellPivot) {
            spinning = true;
            ud.bellPivot.rotation.z = Math.sin(t * 8.5) * 0.42;
          }
          if (ud.shriekerRings) {
            spinning = true;
            for (let ri = 0; ri < ud.shriekerRings.length; ri++) {
              const rm = ud.shriekerRings[ri];
              const cyc = (t * 0.6 + (rm.userData.phase || 0)) % 1;
              rm.position.y = 0.12 + cyc * 1.05;
              const s = 0.75 + cyc * 0.95;
              rm.scale.set(s, 1, s);
              rm.material.opacity = (1 - cyc) * 0.72;
            }
          }
          if (ud.enchantBook) {
            spinning = true;
            ud.enchantBook.position.y = 0.56 + Math.sin(t * 1.9) * 0.055;
            ud.enchantBook.rotation.y = Math.PI / 4 + t * 0.72;
          }
          if (ud.enchantGlyphs) {
            spinning = true;
            const { points, seeds } = ud.enchantGlyphs;
            const arr = points.geometry.attributes.position.array;
            for (let gi = 0; gi < seeds.length; gi++) {
              const sd = seeds[gi];
              const cyc = (t * 0.38 + sd.phase) % 1;
              const u = cyc * cyc;
              arr[gi * 3] = sd.sx * (1 - u);
              arr[gi * 3 + 1] = sd.sy * (1 - cyc) + 0.62 * cyc + Math.sin(cyc * Math.PI) * 0.42;
              arr[gi * 3 + 2] = sd.sz * (1 - u);
            }
            points.geometry.attributes.position.needsUpdate = true;
          }
          if (ud.brewBubbles) {
            spinning = true;
            for (let bi = 0; bi < ud.brewBubbles.length; bi++) {
              const bm = ud.brewBubbles[bi];
              const cyc = (t * 0.85 + (bm.userData.phase || 0)) % 1;
              bm.position.set(bm.userData.bx + Math.sin(t * 4 + bi) * 0.03, 0.22 + cyc * 0.55, bm.userData.bz);
              bm.material.opacity = cyc < 0.7 ? 0.82 : (1 - (cyc - 0.7) / 0.3) * 0.82;
            }
          }
        }
      }

      // Transient Note Block floating pitch-colored 8-bit musical note particles
      if (this._noteParticles.length > 0) {
        spinning = true;
        for (let pi = this._noteParticles.length - 1; pi >= 0; pi--) {
          const p = this._noteParticles[pi];
          p.age += dt;
          if (p.age >= p.life) {
            this.fxGroup.remove(p.sprite);
            p.sprite.material.dispose();
            this._noteParticles.splice(pi, 1);
          } else {
            p.sprite.position.y += p.vy * dt;
            const frac = p.age / p.life;
            p.sprite.material.opacity = frac < 0.55 ? 0.96 : (1 - (frac - 0.55) / 0.45) * 0.96;
          }
        }
      }

      if (this._shadowUpdatePending && !this._isOrbitDragging && now - this._lastShadowUpdateMs >= this._shadowIntervalMs) {
        this._markShadowDirty(true);
      }

      let splineActive = false;
      if (this.splineAnim) {
        splineActive = true;
        const s = this.splineAnim;
        const u = Math.min(1, (now - s.start) / s.durationMs);
        this.camera.position.copy(s.posCurve.getPoint(u));
        this.controls.target.copy(s.tgtCurve.getPoint(u));
        if (s.onTick && now - s.lastStepTime >= 80) {
          s.lastStepTime = now;
          s.onTick();
        }
        if (u >= 1) {
          const done = s.onDone;
          this.splineAnim = null;
          if (done) done();
        }
      }

      this._inUpdate = true;
      const controlsMoved = this.controls.update();
      this._inUpdate = false;

      const shouldRender = hadPending || flyMoved || spinning || splineActive || controlsMoved || this._needsRender;

      if (shouldRender) {
        if (this.callbacks.onCameraChange) {
          const q = this.camera.quaternion;
          const qk = `${q.x.toFixed(3)},${q.y.toFixed(3)},${q.z.toFixed(3)},${q.w.toFixed(3)}`;
          if (qk !== this._lastQuatKey) {
            this._lastQuatKey = qk;
            this.callbacks.onCameraChange({ x: q.x, y: q.y, z: q.z, w: q.w });
          }
        }

        this.renderer.render(this.scene, this.camera);

        this._frames++;
        if (now - this._fpsTime >= 500) {
          this.fps = Math.round((this._frames * 1000) / (now - this._fpsTime));
          this._frames = 0;
          this._fpsTime = now;
          // Rolling-FPS adaptive DPR clamping (1.5 -> 1.0 if FPS < 35; recovers when smooth >= 52 FPS)
          if (this.fps > 0 && this.fps < 35) {
            this._lowFpsStreak++;
            this._highFpsStreak = 0;
            if (this._lowFpsStreak >= 2 && this._currentDpr > 1.0) {
              this._currentDpr = 1.0;
              this.renderer.setPixelRatio(1.0);
              this._lowFpsStreak = 0;
            }
          } else if (this.fps >= 52) {
            this._highFpsStreak++;
            this._lowFpsStreak = 0;
            if (this._highFpsStreak >= 4 && this._currentDpr < this._baseMaxDpr) {
              this._currentDpr = this._baseMaxDpr;
              this.renderer.setPixelRatio(this._currentDpr);
              this._highFpsStreak = 0;
            }
          } else {
            this._lowFpsStreak = 0;
            this._highFpsStreak = 0;
          }
          if (this.callbacks.onFps) this.callbacks.onFps(this.fps);
        }
      }

      // Stop scheduling rAF completely when idle or backgrounded; restarts immediately on requestRender()
      const keepRunning =
        !(typeof document !== 'undefined' && document.hidden) &&
        (this._needsRender ||
          controlsMoved ||
          flyMoved ||
          this._hasFlyKeyDown() ||
          spinning ||
          this.splineAnim !== null);

      if (keepRunning) {
        this._needsRender = true;
        this._rafId = requestAnimationFrame(this._loop);
      }
    };
  }

  _animate() {
    this.requestRender();
  }
}
