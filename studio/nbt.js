/**
 * Zero-dependency Binary NBT + Minecraft Schematic I/O for Browser & Node.js.
 * Supports:
 *   - Litematica (.litematic) read & write (exact 64-bit BigInt packed LongArray + negative sizes + TileEntities)
 *   - Sponge Schematic v2 & v3 (.schem) read & write
 *   - Vanilla Minecraft Structure (.nbt) read
 *   - Minecraft .mcfunction export
 *   - RSEngineMC .json read & write
 */

import { ENTITY_FIELDS } from './entity_fields.js';

const TAG_END = 0;
const TAG_BYTE = 1;
const TAG_SHORT = 2;
const TAG_INT = 3;
const TAG_LONG = 4;
const TAG_FLOAT = 5;
const TAG_DOUBLE = 6;
const TAG_BYTE_ARRAY = 7;
const TAG_STRING = 8;
const TAG_LIST = 9;
const TAG_COMPOUND = 10;
const TAG_INT_ARRAY = 11;
const TAG_LONG_ARRAY = 12;

const BEDROCK_BLOCK_VERSION = 18163713;

const OPPOSITE_DIR = {
  north: 'south',
  south: 'north',
  east: 'west',
  west: 'east',
  up: 'down',
  down: 'up',
};

const WOOL_COLORS = [
  'minecraft:smooth_stone',
  'minecraft:white_wool',
  'minecraft:orange_wool',
  'minecraft:magenta_wool',
  'minecraft:light_blue_wool',
  'minecraft:yellow_wool',
  'minecraft:lime_wool',
  'minecraft:pink_wool',
  'minecraft:gray_wool',
  'minecraft:light_gray_wool',
  'minecraft:cyan_wool',
  'minecraft:purple_wool',
  'minecraft:blue_wool',
  'minecraft:brown_wool',
  'minecraft:green_wool',
  'minecraft:red_wool',
  'minecraft:black_wool',
];

const DIRECT_MC_BLOCKS = new Set([
  'stone', 'smooth_stone', 'cobblestone', 'deepslate', 'dirt', 'grass_block',
  'oak_planks', 'oak_log', 'bricks', 'sandstone', 'quartz_block',
  'iron_block', 'gold_block', 'diamond_block', 'netherite_block',
  'amethyst_block', 'hay_block', 'bedrock', 'crying_obsidian',
  'ice', 'packed_ice', 'blue_ice', 'soul_sand', 'magma_block',
  'sea_lantern', 'tinted_glass', 'sand', 'red_sand', 'gravel', 'anvil', 'tnt',
]);

const DEPENDENT_TYPES = new Set([
  'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'rail',
  'oak_pressure_plate', 'stone_pressure_plate',
  'light_weighted_pressure_plate', 'heavy_weighted_pressure_plate', 'tripwire',
]);

const utf8Enc = new TextEncoder();
const utf8Dec = new TextDecoder('utf-8');

async function gunzipBytes(bytes) {
  const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (u8.length < 2 || u8[0] !== 0x1f || u8[1] !== 0x8b) return u8;
  if (typeof DecompressionStream !== 'undefined') {
    const ds = new DecompressionStream('gzip');
    const stream = new Blob([u8]).stream().pipeThrough(ds);
    const buf = await new Response(stream).arrayBuffer();
    return new Uint8Array(buf);
  }
  const zlib = await import('node:zlib');
  return new Uint8Array(zlib.gunzipSync(u8));
}

async function gzipBytes(bytes) {
  const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (typeof CompressionStream !== 'undefined') {
    const cs = new CompressionStream('gzip');
    const stream = new Blob([u8]).stream().pipeThrough(cs);
    const buf = await new Response(stream).arrayBuffer();
    return new Uint8Array(buf);
  }
  const zlib = await import('node:zlib');
  return new Uint8Array(zlib.gzipSync(u8));
}

async function zlibInflateBytes(bytes) {
  const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (typeof DecompressionStream !== 'undefined') {
    const ds = new DecompressionStream('deflate');
    const stream = new Blob([u8]).stream().pipeThrough(ds);
    const buf = await new Response(stream).arrayBuffer();
    return new Uint8Array(buf);
  }
  const zlib = await import('node:zlib');
  return new Uint8Array(zlib.inflateSync(u8));
}

// --- Binary NBT Reader (Big-Endian Java & Little-Endian Bedrock) ---
class NbtReader {
  constructor(u8, littleEndian = false) {
    this.u8 = u8;
    this.view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
    this.pos = 0;
    this.le = !!littleEndian;
  }
  u8Read() { return this.view.getUint8(this.pos++); }
  i8Read() { return this.view.getInt8(this.pos++); }
  i16Read() { const v = this.view.getInt16(this.pos, this.le); this.pos += 2; return v; }
  u16Read() { const v = this.view.getUint16(this.pos, this.le); this.pos += 2; return v; }
  i32Read() { const v = this.view.getInt32(this.pos, this.le); this.pos += 4; return v; }
  i64Read() { const v = this.view.getBigInt64(this.pos, this.le); this.pos += 8; return v; }
  f32Read() { const v = this.view.getFloat32(this.pos, this.le); this.pos += 4; return v; }
  f64Read() { const v = this.view.getFloat64(this.pos, this.le); this.pos += 8; return v; }
  strRead() {
    const n = this.u16Read();
    const s = utf8Dec.decode(this.u8.subarray(this.pos, this.pos + n));
    this.pos += n;
    return s;
  }
  payload(type) {
    switch (type) {
      case TAG_BYTE: return this.i8Read();
      case TAG_SHORT: return this.i16Read();
      case TAG_INT: return this.i32Read();
      case TAG_LONG: return this.i64Read();
      case TAG_FLOAT: return this.f32Read();
      case TAG_DOUBLE: return this.f64Read();
      case TAG_BYTE_ARRAY: {
        const n = this.i32Read();
        const slice = this.u8.slice(this.pos, this.pos + n);
        this.pos += n;
        return slice;
      }
      case TAG_STRING: return this.strRead();
      case TAG_LIST: {
        const elemType = this.u8Read();
        const n = this.i32Read();
        const arr = [];
        for (let i = 0; i < n; i++) arr.push(this.payload(elemType));
        return arr;
      }
      case TAG_COMPOUND: {
        const obj = {};
        while (true) {
          const t = this.u8Read();
          if (t === TAG_END) break;
          const k = this.strRead();
          obj[k] = this.payload(t);
        }
        return obj;
      }
      case TAG_INT_ARRAY: {
        const n = this.i32Read();
        const arr = new Int32Array(n);
        for (let i = 0; i < n; i++) arr[i] = this.i32Read();
        return Array.from(arr);
      }
      case TAG_LONG_ARRAY: {
        const n = this.i32Read();
        const arr = new BigInt64Array(n);
        for (let i = 0; i < n; i++) arr[i] = this.i64Read();
        return arr;
      }
      default:
        throw new Error(`Unsupported NBT tag type: ${type}`);
    }
  }
}

export async function readNbt(rawBytes) {
  const u8 = await gunzipBytes(rawBytes);
  const r = new NbtReader(u8, false);
  const rootType = r.u8Read();
  if (rootType !== TAG_COMPOUND) throw new Error(`Expected root TAG_COMPOUND, got ${rootType}`);
  const rootName = r.strRead();
  const root = r.payload(TAG_COMPOUND);
  return { rootName, root };
}

export async function readNbtLe(rawBytes) {
  const u8 = await gunzipBytes(rawBytes);
  const r = new NbtReader(u8, true);
  const rootType = r.u8Read();
  if (rootType !== TAG_COMPOUND) throw new Error(`Expected root TAG_COMPOUND (LE), got ${rootType}`);
  const rootName = r.strRead();
  const root = r.payload(TAG_COMPOUND);
  return { rootName, root };
}

// --- Binary NBT Writer (Big-Endian Java & Little-Endian Bedrock) ---
class NbtWriter {
  constructor(littleEndian = false) {
    this.chunks = [];
    this.size = 0;
    this.le = !!littleEndian;
  }
  pushBytes(u8) { this.chunks.push(u8); this.size += u8.length; }
  u8(v) { this.pushBytes(new Uint8Array([v & 0xff])); }
  i8(v) { const b = new ArrayBuffer(1); new DataView(b).setInt8(0, v); this.pushBytes(new Uint8Array(b)); }
  i16(v) { const b = new ArrayBuffer(2); new DataView(b).setInt16(0, v, this.le); this.pushBytes(new Uint8Array(b)); }
  u16(v) { const b = new ArrayBuffer(2); new DataView(b).setUint16(0, v, this.le); this.pushBytes(new Uint8Array(b)); }
  i32(v) { const b = new ArrayBuffer(4); new DataView(b).setInt32(0, v, this.le); this.pushBytes(new Uint8Array(b)); }
  i64(v) { const b = new ArrayBuffer(8); new DataView(b).setBigInt64(0, BigInt(v), this.le); this.pushBytes(new Uint8Array(b)); }
  f32(v) { const b = new ArrayBuffer(4); new DataView(b).setFloat32(0, Number(v), this.le); this.pushBytes(new Uint8Array(b)); }
  f64(v) { const b = new ArrayBuffer(8); new DataView(b).setFloat64(0, Number(v), this.le); this.pushBytes(new Uint8Array(b)); }
  str(s) {
    const enc = utf8Enc.encode(String(s));
    this.u16(enc.length);
    this.pushBytes(enc);
  }
  header(type, name) {
    this.u8(type);
    this.str(name);
  }
  payload(type, val) {
    switch (type) {
      case TAG_BYTE: this.i8(val); break;
      case TAG_SHORT: this.i16(val); break;
      case TAG_INT: this.i32(val); break;
      case TAG_LONG: this.i64(val); break;
      case TAG_FLOAT: this.f32(val); break;
      case TAG_DOUBLE: this.f64(val); break;
      case TAG_STRING: this.str(val); break;
      case TAG_BYTE_ARRAY: {
        const u8 = val instanceof Uint8Array ? val : new Uint8Array(val);
        this.i32(u8.length);
        this.pushBytes(u8);
        break;
      }
      case TAG_INT_ARRAY: {
        this.i32(val.length);
        for (const x of val) this.i32(x);
        break;
      }
      case TAG_LONG_ARRAY: {
        this.i32(val.length);
        for (const x of val) this.i64(x);
        break;
      }
      case TAG_LIST: {
        this.u8(val.elemType);
        this.i32(val.items.length);
        for (const it of val.items) this.payload(val.elemType, it);
        break;
      }
      case TAG_COMPOUND: {
        for (const [k, v] of Object.entries(val)) {
          if (v && typeof v === 'object' && '__nbtType' in v) {
            this.header(v.__nbtType, k);
            this.payload(v.__nbtType, v.value);
          } else if (typeof v === 'string') {
            this.header(TAG_STRING, k);
            this.str(v);
          } else if (typeof v === 'number') {
            this.header(TAG_INT, k);
            this.i32(v);
          } else if (typeof v === 'bigint') {
            this.header(TAG_LONG, k);
            this.i64(v);
          } else if (v && typeof v === 'object') {
            this.header(TAG_COMPOUND, k);
            this.payload(TAG_COMPOUND, v);
          }
        }
        this.u8(TAG_END);
        break;
      }
      default:
        throw new Error(`Unsupported writer tag: ${type}`);
    }
  }
  finish() {
    const out = new Uint8Array(this.size);
    let off = 0;
    for (const c of this.chunks) { out.set(c, off); off += c.length; }
    return out;
  }
}

const tByte = (v) => ({ __nbtType: TAG_BYTE, value: v });
const tShort = (v) => ({ __nbtType: TAG_SHORT, value: v });
const tInt = (v) => ({ __nbtType: TAG_INT, value: v });
const tLong = (v) => ({ __nbtType: TAG_LONG, value: BigInt(v) });
const tFloat = (v) => ({ __nbtType: TAG_FLOAT, value: Number(v) });
const tDouble = (v) => ({ __nbtType: TAG_DOUBLE, value: Number(v) });
const tStr = (v) => ({ __nbtType: TAG_STRING, value: String(v) });
// Java 1.21.4 stores names as JSON text components inside a string tag.
const tText = (v) => tStr(JSON.stringify({ text: String(v) }));
const tList = (elemType, items) => ({ __nbtType: TAG_LIST, value: { elemType, items } });
const tByteArr = (v) => ({ __nbtType: TAG_BYTE_ARRAY, value: v });
const tIntArr = (v) => ({ __nbtType: TAG_INT_ARRAY, value: v });
const tLongArr = (v) => ({ __nbtType: TAG_LONG_ARRAY, value: v });

const VALID_RAIL_SHAPES = new Set([
  'north_south', 'east_west',
  'ascending_east', 'ascending_west', 'ascending_north', 'ascending_south',
  'south_east', 'south_west', 'north_west', 'north_east',
]);

const LEGACY_RAIL_SHAPES = [
  'north_south', 'east_west',
  'ascending_east', 'ascending_west', 'ascending_north', 'ascending_south',
  'south_east', 'south_west', 'north_west', 'north_east',
];

function getMcId(blk) {
  return (blk?.props?._mc_id || blk?._mc_id || '');
}

export function buildWaterloggedSet(circuit) {
  const set = new Set();
  const list = circuit?.waterlogged;
  if (!Array.isArray(list)) return set;
  for (let i = 0; i < list.length; i++) {
    const item = list[i];
    const p = Array.isArray(item) ? item : (Array.isArray(item?.pos) ? item.pos : null);
    if (p && p.length >= 3) {
      set.add(`${Math.trunc(Number(p[0]) || 0)},${Math.trunc(Number(p[1]) || 0)},${Math.trunc(Number(p[2]) || 0)}`);
    }
  }
  return set;
}

function applyWaterloggedToBlock(blk, wlSet) {
  if (!blk || !wlSet || !wlSet.size || !Array.isArray(blk.pos) || blk.pos.length < 3) return blk;
  if (isWaterloggedBlock(blk)) return blk;
  if (blk.type === 'water' || blk.type === 'lava' || blk.type === 'air' || blk.type === 'bubble_column') return blk;
  const key = `${Math.trunc(Number(blk.pos[0]) || 0)},${Math.trunc(Number(blk.pos[1]) || 0)},${Math.trunc(Number(blk.pos[2]) || 0)}`;
  if (!wlSet.has(key)) return blk;
  return { ...blk, waterlogged: true, props: { ...(blk.props || {}), waterlogged: 'true' } };
}

function isWaterloggedBlock(blk, wlSet = null) {
  if (!blk) return false;
  if (blk.waterlogged === true || blk.props?.waterlogged === 'true') return true;
  if (wlSet && wlSet.size && Array.isArray(blk.pos) && blk.pos.length >= 3) {
    return wlSet.has(`${Math.trunc(Number(blk.pos[0]) || 0)},${Math.trunc(Number(blk.pos[1]) || 0)},${Math.trunc(Number(blk.pos[2]) || 0)}`);
  }
  return false;
}

function formatBlockstate(mcId, propObj = null) {
  const id = mcId.includes(':') ? mcId : `minecraft:${mcId}`;
  if (!propObj) return id;
  const keys = Object.keys(propObj).filter((k) => k !== '_mc_id' && propObj[k] !== undefined && propObj[k] !== null);
  if (!keys.length) return id;
  keys.sort();
  return `${id}[${keys.map((k) => `${k}=${propObj[k]}`).join(',')}]`;
}

function attachWaterlogged(blk, props) {
  if (!blk || !props) return blk;
  if (String(props.waterlogged || '').toLowerCase() === 'true') {
    blk.waterlogged = true;
    blk.props = { ...(blk.props || {}), waterlogged: 'true' };
  }
  return blk;
}

// --- Blockstate Conversions ---
export function parseBlockstateString(str) {
  const s = String(str).trim();
  const idx = s.indexOf('[');
  if (idx !== -1 && s.endsWith(']')) {
    const name = s.slice(0, idx).trim();
    const inner = s.slice(idx + 1, -1).trim();
    const props = {};
    if (inner) {
      for (const pair of inner.split(',')) {
        const eq = pair.indexOf('=');
        if (eq !== -1) props[pair.slice(0, eq).trim()] = pair.slice(eq + 1).trim();
      }
    }
    return { name, props };
  }
  return { name: s, props: {} };
}

// ---------- which way redstone dust points ----------
// A paste does not always work the shape out again, and dust written without sides arrives as a dot, which powers
// nothing next to it. So every export writes the sides, by the rules of RedStoneWireBlock (Java 1.16 and later).
const HORIZONTAL = [['north', 0, -1], ['east', 1, 0], ['south', 0, 1], ['west', -1, 0]];
const DUST_SOURCES = new Set([
  'dust', 'torch', 'lever', 'button', 'redstone_block', 'target', 'comparator', 'daylight_detector', 'lectern',
  'sculk_sensor', 'calibrated_sculk_sensor', 'lightning_rod', 'trapped_chest', 'tripwire_hook', 'jukebox',
]);
const NOT_CONDUCTIVE = new Set([
  'air', 'water', 'lava', 'bubble_column', 'fire', 'soul_fire', 'dust', 'torch', 'repeater', 'comparator', 'lever', 'button', 'rail',
  'tripwire', 'tripwire_hook', 'trapdoor', 'glass', 'tinted_glass', 'top_slab', 'slab', 'glowstone', 'sea_lantern', 'redstone_block', 'observer',
  'piston', 'sticky_piston', 'piston_head', 'moving_piston', 'tnt', 'copper_bulb', 'honey', 'honey_block', 'hopper', 'chest',
  'trapped_chest', 'ender_chest', 'lectern', 'cauldron', 'composter', 'shulker_box', 'daylight_detector', 'sculk_sensor',
  'calibrated_sculk_sensor', 'sculk_shrieker', 'farmland', 'dirt_path', 'ladder', 'ice', 'frosted_ice', 'beacon', 'spawner',
  'lightning_rod', 'end_rod', 'cactus', 'bamboo', 'sugar_cane', 'kelp', 'seagrass', 'cobweb', 'snow', 'bell', 'cake', 'grindstone',
  'stonecutter', 'brewing_stand', 'enchanting_table', 'conduit', 'scaffolding', 'chain', 'iron_bars', 'pointed_dripstone', 'nether_portal',
]);
const NOT_CONDUCTIVE_NAME = /(_glass|_pane|_slab|_stairs|_fence|_fence_gate|_wall|_leaves|_carpet|_door|_trapdoor|_torch|_rail|_sign|_button|_plate|_pressure_plate|candle|lantern|anvil|_bed|_banner|_skull|_head|_coral|_coral_fan|_sapling|campfire|flower|_bulb|_grate|shulker_box|_cauldron|_crop|_stem|_roots|_vines|_egg|_amethyst_bud)$/;
const STURDY_TOP = new Set([
  'glass', 'tinted_glass', 'top_slab', 'slab', 'glowstone', 'sea_lantern', 'redstone_block', 'observer', 'tnt', 'copper_bulb', 'hopper', 'ice',
  'frosted_ice', 'beacon', 'spawner', 'shulker_box',
]);
const kindOf = (b) => (b ? (b.type === 'container' ? b.kind || 'barrel' : b.type || 'air') : 'air');

function isConductive(b) {
  const t = kindOf(b);
  return !NOT_CONDUCTIVE.has(t) && !NOT_CONDUCTIVE_NAME.test(t);
}

function carriesDust(b) {
  const t = kindOf(b);
  if (t === 'piston' || t === 'sticky_piston') return !b.extended || b.facing === 'down';
  if (t !== 'top_slab' && (t.endsWith('_slab') || t.endsWith('_stairs'))) return b.props?.type === 'top' || b.props?.type === 'double' || b.props?.half === 'top';
  return isConductive(b) || STURDY_TOP.has(t) || /(_glass|_leaves|_bulb|_grate|shulker_box)$/.test(t);
}

// Dust climbs a full side of a block. Next to a slab, a hopper or the open side of stairs it only points there.
function fullSide(b, side) {
  const t = kindOf(b);
  if (t.endsWith('_stairs')) return b.props?.facing === side;
  return !(t === 'slab' || t === 'hopper' || (t.endsWith('_slab') && b.props?.type !== 'double'));
}

function dustReaches(b, dir) {
  const t = kindOf(b);
  if (t === 'repeater') return b.facing === dir || b.facing === OPPOSITE_DIR[dir];
  if (t === 'observer') return (b.facing || 'west') === dir;
  if (t === 'rail') return b.kind === 'detector';
  return DUST_SOURCES.has(t) || t.endsWith('pressure_plate') || t.endsWith('_button');
}

/** `east=side,north=none,...` for the dust at x, y, z. `at(x, y, z)` gives the block there, or nothing. */
export function dustSides(blk, x, y, z, at) {
  const open = !isConductive(at(x, y + 1, z));
  const side = {};
  let n = 0;
  for (const [dir, dx, dz] of HORIZONTAL) {
    const b = at(x + dx, y, z + dz);
    let v = 'none';
    if (open && carriesDust(b) && kindOf(at(x + dx, y + 1, z + dz)) === 'dust') v = fullSide(b, OPPOSITE_DIR[dir]) ? 'up' : 'side';
    else if (dustReaches(b, dir) || (!isConductive(b) && kindOf(at(x + dx, y - 1, z + dz)) === 'dust')) v = 'side';
    if (v !== 'none') n++;
    side[dir] = v;
  }
  if (n === 0 && !blk.dot) for (const d of HORIZONTAL) side[d[0]] = 'side'; // nothing around: a cross
  if (n === 1) for (const [d] of HORIZONTAL) if (side[d] !== 'none' && side[OPPOSITE_DIR[d]] === 'none') { side[OPPOSITE_DIR[d]] = 'side'; break; } // one neighbour: a line
  return `east=${side.east},north=${side.north},south=${side.south},west=${side.west}`;
}

// A wire arm reaches another wire, or a hook that faces back along it (TripWireBlock.shouldConnectTo).
function tripwireJoins(nb, dir) {
  if (!nb) return false;
  if (nb.type === 'tripwire') return true;
  return nb.type === 'tripwire_hook' && (nb.facing || nb.props?.facing) === OPPOSITE_DIR[dir];
}

export const blockLookup = (blocks) => {
  const m = new Map(blocks.map((b) => [`${b.pos[0]},${b.pos[1]},${b.pos[2]}`, b]));
  return (x, y, z) => m.get(`${x},${y},${z}`);
};

/** The block state of `blk`. With `at` (see dustSides) redstone dust gets its sides too. */
export function toMinecraftBlockstate(blk, wlSet = null, at = null) {
  if (!blk) return 'minecraft:air';
  if (wlSet && wlSet.size) blk = applyWaterloggedToBlock(blk, wlSet);
  let t = blk.type || 'air';
  if (t === 'air') return 'minecraft:air';
  if (t === 'solid') return WOOL_COLORS[(blk.color | 0) % WOOL_COLORS.length];
  if (DIRECT_MC_BLOCKS.has(t) || t.endsWith('_wool') || t.endsWith('_concrete') || t.endsWith('_concrete_powder')) {
    return isWaterloggedBlock(blk) ? `minecraft:${t}[waterlogged=true]` : `minecraft:${t}`;
  }
  if (t === 'water' || t === 'lava') return `minecraft:${t}[level=${blk.level | 0}]`;
  if (t === 'bubble_column') return `minecraft:bubble_column[drag=${blk.upward === false ? 'true' : 'false'}]`;
  if (t === 'oak_pressure_plate' || t === 'stone_pressure_plate') {
    return `minecraft:${t}[powered=${(blk.power | 0) > 0 ? 'true' : 'false'}]`;
  }
  if (t === 'light_weighted_pressure_plate' || t === 'heavy_weighted_pressure_plate') {
    return `minecraft:${t}[power=${blk.power | 0}]`;
  }
  if (t === 'tripwire') {
    const tp = blk.props || {};
    const out = { powered: (blk.triggered || tp.powered === 'true') ? 'true' : 'false' };
    for (const k of ['attached', 'disarmed', 'north', 'east', 'south', 'west']) {
      if (tp[k] !== undefined) out[k] = String(tp[k]) === 'true' ? 'true' : 'false';
    }
    if (at && Array.isArray(blk.pos)) {
      for (const [dir, dx, dz] of HORIZONTAL) {
        if (out[dir] === undefined && tripwireJoins(at(blk.pos[0] + dx, blk.pos[1], blk.pos[2] + dz), dir)) out[dir] = 'true';
      }
    }
    return formatBlockstate('tripwire', out);
  }
  if (t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') {
    const p = blk.power | 0;
    const phase = p > 0 ? 'active' : 'inactive';
    const wl = isWaterloggedBlock(blk);
    if (t === 'calibrated_sculk_sensor') {
      return formatBlockstate('calibrated_sculk_sensor', {
        facing: blk.facing || blk.props?.facing || 'north',
        power: p,
        sculk_sensor_phase: phase,
        ...(wl ? { waterlogged: 'true' } : {}),
      });
    }
    return formatBlockstate('sculk_sensor', {
      power: p,
      sculk_sensor_phase: phase,
      ...(wl ? { waterlogged: 'true' } : {}),
    });
  }
  if (t === 'daylight_detector') {
    return `minecraft:daylight_detector[inverted=${blk.inverted ? 'true' : 'false'},power=${blk.power | 0}]`;
  }
  if (t === 'dispenser') return `minecraft:dispenser[facing=${blk.facing || 'east'},triggered=${blk.triggered ? 'true' : 'false'}]`;
  if (t === 'iron_door' || t === 'oak_door' || t.endsWith('_door')) {
    const mcId = getMcId(blk) || t;
    const op = (blk.open || blk.props?.open === 'true') ? 'true' : 'false';
    const facing = blk.facing || blk.props?.facing || 'north';
    const half = blk.props?.half || 'lower';
    const hinge = blk.props?.hinge || 'left';
    const powered = blk.props?.powered !== undefined ? String(blk.props.powered) : op;
    return formatBlockstate(mcId, { facing, half, hinge, open: op, powered });
  }
  if (t === 'oak_fence_gate' || t.endsWith('_fence_gate')) {
    const mcId = getMcId(blk) || t;
    const op = (blk.open || blk.props?.open === 'true') ? 'true' : 'false';
    const facing = blk.facing || blk.props?.facing || 'north';
    const inWall = blk.props?.in_wall === 'true' ? 'true' : 'false';
    const powered = blk.props?.powered !== undefined ? String(blk.props.powered) : op;
    return formatBlockstate(mcId, { facing, in_wall: inWall, open: op, powered });
  }
  if (
    ['barrel', 'chest', 'trapped_chest', 'furnace', 'blast_furnace', 'smoker', 'lectern', 'composter', 'cauldron', 'water_cauldron', 'lava_cauldron', 'powder_snow_cauldron', 'crafter', 'shulker_box'].includes(t) ||
    t.endsWith('_shulker_box')
  ) {
    const nextProps = blk.props ? { ...blk.props } : {};
    if (!nextProps._mc_id) nextProps._mc_id = getMcId(blk) || t;
    const kind = (t === 'trapped_chest') ? 'chest'
      : (t === 'blast_furnace' || t === 'smoker') ? 'furnace'
      : (t === 'water_cauldron' || t === 'lava_cauldron' || t === 'powder_snow_cauldron') ? 'cauldron'
      : t.endsWith('_shulker_box') ? 'shulker_box'
      : t;
    blk = { ...blk, kind, props: nextProps };
    t = 'container';
  }
  if (t === 'glass') return 'minecraft:glass';
  if (t === 'top_slab') {
    return formatBlockstate('smooth_stone_slab', {
      type: 'top',
      ...(isWaterloggedBlock(blk) ? { waterlogged: 'true' } : {}),
    });
  }
  if (t === 'glowstone') return 'minecraft:glowstone';
  if (t === 'target') return `minecraft:target[power=${blk.power | 0}]`;
  if (t === 'redstone_block') return 'minecraft:redstone_block';
  if (t === 'obsidian') return 'minecraft:obsidian';
  if (t === 'glazed_terracotta') return 'minecraft:cyan_glazed_terracotta';
  if (t === 'slime') return 'minecraft:slime_block';
  if (t === 'honey') return 'minecraft:honey_block';
  if (t === 'dust') return `minecraft:redstone_wire[${at && blk.pos ? dustSides(blk, blk.pos[0], blk.pos[1], blk.pos[2], at) + ',' : ''}power=${blk.power | 0}]`;
  if (t === 'torch') {
    const att = blk.attached || 'down';
    const lit = blk.lit !== false ? 'true' : 'false';
    if (att === 'down') return `minecraft:redstone_torch[lit=${lit}]`;
    return `minecraft:redstone_wall_torch[facing=${OPPOSITE_DIR[att] || 'east'},lit=${lit}]`;
  }
  if (t === 'repeater') {
    const mcFacing = OPPOSITE_DIR[blk.facing || 'east'] || 'west';
    return `minecraft:repeater[delay=${blk.delay || 1},facing=${mcFacing},locked=${blk.locked ? 'true' : 'false'},powered=${blk.powered ? 'true' : 'false'}]`;
  }
  if (t === 'comparator') {
    const mcFacing = OPPOSITE_DIR[blk.facing || 'east'] || 'west';
    return `minecraft:comparator[facing=${mcFacing},mode=${blk.mode || 'compare'},powered=${(blk.output | 0) > 0 ? 'true' : 'false'}]`;
  }
  if (t === 'observer') return `minecraft:observer[facing=${blk.facing || 'west'},powered=${blk.powered ? 'true' : 'false'}]`;
  if (t === 'piston' || t === 'sticky_piston') {
    return `minecraft:${t}[extended=${blk.extended ? 'true' : 'false'},facing=${blk.facing || 'east'}]`;
  }
  if (t === 'piston_head') return `minecraft:piston_head[facing=${blk.facing || 'east'},type=${blk.sticky ? 'sticky' : 'normal'}]`;
  if (t === 'lamp') return `minecraft:redstone_lamp[lit=${blk.lit ? 'true' : 'false'}]`;
  if (t === 'copper_bulb' || t.endsWith('_copper_bulb')) {
    const mcId = getMcId(blk) || t;
    return formatBlockstate(mcId, {
      lit: (blk.lit || blk.props?.lit === 'true') ? 'true' : 'false',
      powered: (blk.powered || blk.props?.powered === 'true') ? 'true' : 'false',
    });
  }
  if (t === 'lever') {
    const att = blk.attached || 'down';
    const pw = blk.powered ? 'true' : 'false';
    if (att === 'down') return `minecraft:lever[face=floor,facing=north,powered=${pw}]`;
    if (att === 'up') return `minecraft:lever[face=ceiling,facing=north,powered=${pw}]`;
    return `minecraft:lever[face=wall,facing=${OPPOSITE_DIR[att] || 'east'},powered=${pw}]`;
  }
  if (t === 'button') {
    const att = blk.attached || 'down';
    const pw = blk.powered ? 'true' : 'false';
    const mat = blk.wood ? 'minecraft:oak_button' : 'minecraft:stone_button';
    if (att === 'down') return `${mat}[face=floor,facing=north,powered=${pw}]`;
    if (att === 'up') return `${mat}[face=ceiling,facing=north,powered=${pw}]`;
    return `${mat}[face=wall,facing=${OPPOSITE_DIR[att] || 'east'},powered=${pw}]`;
  }
  if (t === 'container') {
    const ck = blk.kind || 'barrel';
    const bp = blk.props || {};
    const wl = isWaterloggedBlock(blk);
    if (ck === 'lectern') {
      const facing = blk.facing || bp.facing || 'north';
      const hasBook = bp.has_book !== undefined ? String(bp.has_book) : ((blk.signal | 0) > 0 ? 'true' : 'false');
      const powered = bp.powered !== undefined ? String(bp.powered) : 'false';
      return formatBlockstate('lectern', { facing, has_book: hasBook, powered });
    }
    if (ck === 'chest' || ck === 'trapped_chest') {
      const mcId = getMcId(blk) || (ck === 'trapped_chest' ? 'trapped_chest' : 'chest');
      const facing = blk.facing || bp.facing || 'north';
      const cType = bp.type || 'single';
      return formatBlockstate(mcId, { facing, type: cType, ...(wl ? { waterlogged: 'true' } : {}) });
    }
    if (ck === 'furnace' || ck === 'blast_furnace' || ck === 'smoker') {
      const mcId = getMcId(blk) || (ck === 'blast_furnace' || ck === 'smoker' ? ck : 'furnace');
      const facing = blk.facing || bp.facing || 'north';
      const lit = (blk.lit === true || bp.lit === 'true') ? 'true' : 'false';
      return formatBlockstate(mcId, { facing, lit });
    }
    if (ck === 'composter') return `minecraft:composter[level=${Math.min(8, Number(bp.level ?? blk.signal ?? 0))}]`;
    if (ck === 'cauldron') {
      const mcId = getMcId(blk) || '';
      if (mcId === 'lava_cauldron') return 'minecraft:lava_cauldron';
      const lvl = Math.min(3, Math.max(0, Number(bp.level ?? blk.signal ?? 0)));
      if (mcId === 'powder_snow_cauldron') {
        return lvl === 0 ? 'minecraft:cauldron' : `minecraft:powder_snow_cauldron[level=${lvl}]`;
      }
      return lvl === 0 ? 'minecraft:cauldron' : `minecraft:water_cauldron[level=${lvl}]`;
    }
    if (ck === 'crafter') {
      const orientation = bp.orientation || `${blk.facing || bp.facing || 'north'}_up`;
      const triggered = (blk.triggered === true || bp.triggered === 'true') ? 'true' : 'false';
      const crafting = bp.crafting === 'true' ? 'true' : undefined;
      return formatBlockstate('crafter', { orientation, triggered, ...(crafting ? { crafting } : {}) });
    }
    if (ck === 'shulker_box' || ck.endsWith('_shulker_box')) {
      const mcId = getMcId(blk) || (ck.endsWith('_shulker_box') ? ck : 'shulker_box');
      const facing = blk.facing || bp.facing || 'up';
      return formatBlockstate(mcId, { facing });
    }
    const facing = blk.facing || bp.facing || 'up';
    const open = (blk.open === true || bp.open === 'true') ? 'true' : 'false';
    return formatBlockstate('barrel', { facing, open });
  }
  if (t === 'hopper') return `minecraft:hopper[enabled=${blk.locked ? 'false' : 'true'},facing=${blk.facing || 'down'}]`;
  if (t === 'dropper') return `minecraft:dropper[facing=${blk.facing || 'east'},triggered=${blk.triggered ? 'true' : 'false'}]`;
  if (t === 'note_block') return `minecraft:note_block[note=${blk.note | 0},powered=${blk.powered ? 'true' : 'false'}]`;
  if (t === 'rail' || t === 'powered_rail' || t === 'activator_rail' || t === 'detector_rail') {
    const rk = blk.kind || (t === 'powered_rail' ? 'powered' : t === 'activator_rail' ? 'activator' : t === 'detector_rail' ? 'detector' : 'normal');
    const mcId = { normal: 'rail', powered: 'powered_rail', activator: 'activator_rail', detector: 'detector_rail' }[rk] || 'rail';
    const rawShape = blk.props?.shape || blk.axis || 'north_south';
    const shape = VALID_RAIL_SHAPES.has(rawShape) ? rawShape : 'north_south';
    const wl = isWaterloggedBlock(blk);
    const props = rk === 'normal'
      ? { shape, ...(wl ? { waterlogged: 'true' } : {}) }
      : { powered: blk.powered ? 'true' : 'false', shape, ...(wl ? { waterlogged: 'true' } : {}) };
    return formatBlockstate(mcId, props);
  }
  if (t === 'trapdoor' || t.endsWith('_trapdoor')) {
    const mcId = getMcId(blk) || (t === 'trapdoor' ? 'iron_trapdoor' : t);
    const op = (blk.open || blk.props?.open === 'true') ? 'true' : 'false';
    const facing = blk.facing || blk.props?.facing || 'north';
    const half = blk.props?.half || 'bottom';
    const powered = blk.props?.powered !== undefined ? String(blk.props.powered) : op;
    const wl = isWaterloggedBlock(blk);
    return formatBlockstate(mcId, { facing, half, open: op, powered, ...(wl ? { waterlogged: 'true' } : {}) });
  }
  if (t === 'chiseled_bookshelf') {
    const facing = blk.facing || blk.props?.facing || 'north';
    const props = { facing };
    for (let i = 0; i < 6; i++) {
      const occ = typeof blk.occupied_slots === 'number'
        ? (((blk.occupied_slots >> i) & 1) !== 0)
        : (blk.props?.[`slot_${i}_occupied`] === 'true' || blk.props?.[`slot_${i}_occupied`] === true);
      props[`slot_${i}_occupied`] = occ ? 'true' : 'false';
    }
    return formatBlockstate('chiseled_bookshelf', props);
  }
  if (t === 'brewing_stand') {
    const bp = blk.props || {};
    return formatBlockstate('brewing_stand', {
      has_bottle_0: bp.has_bottle_0 === 'true' ? 'true' : 'false',
      has_bottle_1: bp.has_bottle_1 === 'true' ? 'true' : 'false',
      has_bottle_2: bp.has_bottle_2 === 'true' ? 'true' : 'false',
    });
  }
  // Universal Minecraft 1.21.4 block preservation (all 1,097+ blocks + blockstate properties)
  if (/^[a-z0-9_]+$/.test(t)) {
    const mcId = getMcId(blk) || t;
    const props = blk.props && typeof blk.props === 'object' ? { ...blk.props } : {};
    if (blk.waterlogged === true) props.waterlogged = 'true';
    delete props._mc_id;
    return formatBlockstate(mcId, props);
  }
  return 'minecraft:smooth_stone';
}

function stripNs(s) {
  const i = s.indexOf(':');
  return i >= 0 ? s.slice(i + 1).toLowerCase() : s.toLowerCase();
}

export function fromMinecraftBlockstate(name, props = {}) {
  const short = stripNs(name);
  if (short === 'air' || short === 'cave_air' || short === 'void_air' || short === 'structure_void') return null;
  const bProp = (k, d = false) => (k in props ? String(props[k]).toLowerCase() === 'true' : d);
  const iProp = (k, d = 0) => (k in props ? (parseInt(props[k], 10) || 0) : d);

  if (short === 'redstone_wire') {
    const dot = ['north', 'east', 'south', 'west'].every((d) => props[d] === 'none');
    return { type: 'dust', power: iProp('power', 0), ...(dot ? { dot: true } : {}) };
  }
  if (short === 'redstone_torch') return { type: 'torch', attached: 'down', lit: bProp('lit', true) };
  if (short === 'redstone_wall_torch') {
    return { type: 'torch', attached: OPPOSITE_DIR[props.facing || 'east'] || 'west', lit: bProp('lit', true) };
  }
  if (short === 'repeater') {
    return {
      type: 'repeater',
      facing: OPPOSITE_DIR[props.facing || 'west'] || 'east',
      delay: Math.max(1, Math.min(4, iProp('delay', 1))),
      powered: bProp('powered', false),
      locked: bProp('locked', false),
    };
  }
  if (short === 'comparator') {
    return {
      type: 'comparator',
      facing: OPPOSITE_DIR[props.facing || 'west'] || 'east',
      mode: props.mode === 'subtract' ? 'subtract' : 'compare',
      output: bProp('powered', false) ? 15 : 0,
    };
  }
  if (short === 'observer') return { type: 'observer', facing: props.facing || 'west', powered: bProp('powered', false) };
  if (short === 'piston' || short === 'sticky_piston') {
    return { type: short, facing: props.facing || 'east', extended: bProp('extended', false) };
  }
  if (short === 'piston_head') return { type: 'piston_head', facing: props.facing || 'east', sticky: props.type === 'sticky' };
  if (short === 'redstone_lamp') return { type: 'lamp', lit: bProp('lit', false) };
  if (short.endsWith('copper_bulb')) {
    const out = { type: 'copper_bulb', lit: bProp('lit', false), powered: bProp('powered', false) };
    if (short !== 'copper_bulb') out.props = { _mc_id: short };
    return out;
  }
  if (short === 'lever') {
    const face = props.face || 'floor';
    const att = face === 'floor' ? 'down' : face === 'ceiling' ? 'up' : (OPPOSITE_DIR[props.facing || 'east'] || 'west');
    return { type: 'lever', attached: att, powered: bProp('powered', false) };
  }
  if (short.endsWith('_button')) {
    const face = props.face || 'floor';
    const att = face === 'floor' ? 'down' : face === 'ceiling' ? 'up' : (OPPOSITE_DIR[props.facing || 'east'] || 'west');
    return { type: 'button', attached: att, wood: short !== 'stone_button', powered: bProp('powered', false) };
  }
  if (short === 'hopper') return { type: 'hopper', facing: props.facing || 'down', locked: !bProp('enabled', true), items: 0, cooldown: 0 };
  if (short === 'dropper') return { type: 'dropper', facing: props.facing || 'east', triggered: bProp('triggered', false), items: 0 };
  if (short === 'dispenser') return { type: 'dispenser', facing: props.facing || 'east', triggered: bProp('triggered', false) };
  if (short === 'shulker_box' || short.endsWith('_shulker_box')) {
    const facing = props.facing || 'up';
    return { type: 'container', kind: 'shulker_box', signal: 0, facing, props: { ...props, facing, _mc_id: short } };
  }
  if (short === 'barrel') {
    const facing = props.facing || 'up';
    const open = bProp('open', false);
    return { type: 'container', kind: 'barrel', signal: 0, facing, open, props: { ...props, facing, open: open ? 'true' : 'false', _mc_id: 'barrel' } };
  }
  if (short === 'chest' || short === 'trapped_chest') {
    const facing = props.facing || 'north';
    const cType = props.type || 'single';
    return attachWaterlogged({
      type: 'container',
      kind: 'chest',
      signal: 0,
      facing,
      props: { ...props, facing, type: cType, _mc_id: short },
    }, props);
  }
  if (short === 'furnace' || short === 'blast_furnace' || short === 'smoker') {
    const facing = props.facing || 'north';
    const lit = bProp('lit', false);
    return {
      type: 'container',
      kind: 'furnace',
      signal: 0,
      facing,
      lit,
      props: { ...props, facing, lit: lit ? 'true' : 'false', _mc_id: short },
    };
  }
  if (short === 'lectern') {
    const facing = props.facing || 'north';
    const hasBook = bProp('has_book', false);
    const powered = bProp('powered', false);
    return {
      type: 'container',
      kind: 'lectern',
      signal: hasBook ? 1 : 0,
      facing,
      props: { ...props, facing, has_book: hasBook ? 'true' : 'false', powered: powered ? 'true' : 'false', _mc_id: 'lectern' },
    };
  }
  if (short === 'composter') return { type: 'container', kind: 'composter', signal: iProp('level', 0) };
  if (short === 'cauldron' || short === 'water_cauldron') {
    const lvl = iProp('level', 0);
    return { type: 'container', kind: 'cauldron', signal: lvl, props: { _mc_id: short, ...(lvl > 0 ? { level: String(lvl) } : {}) } };
  }
  if (short === 'lava_cauldron') {
    return { type: 'container', kind: 'cauldron', signal: 3, props: { _mc_id: 'lava_cauldron' } };
  }
  if (short === 'powder_snow_cauldron') {
    const lvl = iProp('level', 1);
    return { type: 'container', kind: 'cauldron', signal: lvl, props: { _mc_id: 'powder_snow_cauldron', level: String(lvl) } };
  }
  if (short === 'chiseled_bookshelf') {
    let occ = 0;
    const cleanProps = { facing: props.facing || 'north' };
    for (let i = 0; i < 6; i++) {
      const has = bProp(`slot_${i}_occupied`, false);
      if (has) occ |= (1 << i);
      cleanProps[`slot_${i}_occupied`] = has ? 'true' : 'false';
    }
    return { type: 'chiseled_bookshelf', facing: cleanProps.facing, occupied_slots: occ, props: cleanProps };
  }
  if (short === 'brewing_stand') {
    return {
      type: 'brewing_stand',
      props: {
        has_bottle_0: bProp('has_bottle_0', false) ? 'true' : 'false',
        has_bottle_1: bProp('has_bottle_1', false) ? 'true' : 'false',
        has_bottle_2: bProp('has_bottle_2', false) ? 'true' : 'false',
      },
    };
  }
  if (short === 'crafter') {
    const orientation = props.orientation || 'north_up';
    const triggered = bProp('triggered', false);
    const facing = orientation.split('_')[0] || 'north';
    return {
      type: 'container',
      kind: 'crafter',
      signal: 0,
      facing,
      triggered,
      props: { ...props, orientation, triggered: triggered ? 'true' : 'false', _mc_id: 'crafter' },
    };
  }
  if (short === 'redstone_block') return { type: 'redstone_block' };
  if (short === 'target') return { type: 'target', power: iProp('power', 0) };
  if (short === 'slime_block') return { type: 'slime' };
  if (short === 'honey_block') return { type: 'honey' };
  if (short === 'obsidian') return { type: 'obsidian' };
  if (short === 'glowstone') return { type: 'glowstone' };
  if (short === 'glass') return { type: 'glass' };
  if (short === 'note_block') return { type: 'note_block', note: iProp('note', 0), powered: bProp('powered', false) };
  if (short === 'powered_rail' || short === 'activator_rail' || short === 'detector_rail' || short === 'rail') {
    const rk = { powered_rail: 'powered', activator_rail: 'activator', detector_rail: 'detector' }[short] || 'normal';
    const shape = VALID_RAIL_SHAPES.has(props.shape) ? props.shape : 'north_south';
    return attachWaterlogged({
      type: 'rail',
      kind: rk,
      axis: shape,
      powered: rk === 'normal' ? false : bProp('powered', false),
      props: { shape },
    }, props);
  }
  if (short === 'iron_trapdoor' || short.endsWith('_trapdoor')) {
    const open = bProp('open', false);
    const facing = props.facing || 'north';
    const half = props.half || 'bottom';
    return attachWaterlogged({
      type: 'trapdoor',
      open,
      facing,
      props: { ...props, facing, half, open: open ? 'true' : 'false', _mc_id: short },
    }, props);
  }
  if (short === 'iron_door' || short.endsWith('_door')) {
    const open = bProp('open', false);
    const facing = props.facing || 'north';
    const half = props.half || 'lower';
    const hinge = props.hinge || 'left';
    return {
      type: short === 'iron_door' ? 'iron_door' : 'oak_door',
      open,
      facing,
      props: { ...props, facing, half, hinge, open: open ? 'true' : 'false', _mc_id: short },
    };
  }
  if (short.endsWith('_fence_gate')) {
    const open = bProp('open', false);
    const facing = props.facing || 'north';
    return {
      type: 'oak_fence_gate',
      open,
      facing,
      props: { ...props, facing, in_wall: bProp('in_wall', false) ? 'true' : 'false', open: open ? 'true' : 'false', _mc_id: short },
    };
  }
  if (short === 'light_weighted_pressure_plate' || short === 'heavy_weighted_pressure_plate') {
    return { type: short, power: iProp('power', 0) };
  }
  if (short.endsWith('_pressure_plate')) {
    return { type: short.includes('stone') ? 'stone_pressure_plate' : 'oak_pressure_plate', power: bProp('powered', false) ? 15 : 0 };
  }
  if (short === 'tripwire') {
    const wire = { type: 'tripwire', triggered: bProp('powered', false) };
    const kept = {};
    for (const k of ['attached', 'disarmed', 'north', 'east', 'south', 'west']) {
      if (props[k] !== undefined) kept[k] = bProp(k, false) ? 'true' : 'false';
    }
    if (Object.keys(kept).length) wire.props = kept;
    return wire;
  }
  if (short === 'sculk_sensor') return attachWaterlogged({ type: 'sculk_sensor', power: iProp('power', 0) }, props);
  if (short === 'calibrated_sculk_sensor') return attachWaterlogged({ type: 'calibrated_sculk_sensor', facing: props.facing || 'north', power: iProp('power', 0) }, props);
  if (short === 'daylight_detector') return { type: 'daylight_detector', inverted: bProp('inverted', false), power: iProp('power', 0) };
  if (short === 'water' || short === 'lava') return { type: short, level: iProp('level', 0) };
  if (short === 'bubble_column') return { type: 'bubble_column', upward: !bProp('drag', false) };
  // Universal lossless preservation for ALL 1,097 Minecraft 1.21.4 blocks!
  // (Includes stained glass, glazed terracotta, slabs, stairs, logs, planks, fences, walls, lanterns, plants, copper, etc.)
  if (/^[a-z0-9_]+$/.test(short)) {
    const cleanProps = {};
    let waterlogged = false;
    for (const [k, v] of Object.entries(props || {})) {
      if (k === 'waterlogged') {
        if (String(v).toLowerCase() === 'true') {
          waterlogged = true;
          cleanProps.waterlogged = 'true';
        }
      } else {
        cleanProps[k] = String(v);
      }
    }
    const blk = Object.keys(cleanProps).length ? { type: short, props: cleanProps } : { type: short };
    if (waterlogged) blk.waterlogged = true;
    return blk;
  }
  return { type: 'smooth_stone' };
}

function maxStackForItem(id) {
  const s = stripNs(id);
  if (/(sword|pickaxe|axe|shovel|hoe|bow|crossbow|trident|helmet|chestplate|leggings|boots|elytra|shield|minecart|boat|shulker_box|potion|totem|saddle|horse_armor|[a-z]_bucket$)/.test(s)) return 1;
  if (/(ender_pearl|snowball|egg|bucket|sign|banner|honey_bottle|armor_stand)/.test(s)) return 16;
  return 64;
}

function defaultSlotsForBlock(blk) {
  const t = blk.type;
  if (t === 'hopper' || t === 'brewing_stand') return 5;
  if (t === 'chiseled_bookshelf') return 6;
  if (t === 'dropper' || t === 'dispenser' || t === 'crafter') return 9;
  if (t === 'furnace' || t === 'blast_furnace' || t === 'smoker' || t === 'shelf') return 3;
  if (t === 'container') {
    if (blk.kind === 'crafter') return 9;
    if (blk.kind === 'furnace' || blk.kind === 'blast_furnace' || blk.kind === 'smoker' || blk.kind === 'shelf') return 3;
  }
  return 27;
}

function isSignBlock(blk) {
  const id = getMcId(blk) || blk?.type || '';
  return id.endsWith('_sign') || id.endsWith('_hanging_sign');
}

function isBannerBlock(blk) {
  const id = getMcId(blk) || blk?.type || '';
  return id.endsWith('_banner') || id.endsWith('_wall_banner') || id === 'banner';
}

function isCommandBlock(blk) {
  const id = getMcId(blk) || blk?.type || '';
  return id === 'command_block' || id === 'repeating_command_block' || id === 'chain_command_block';
}

const DYE_INT_TO_NAME = [
  'white', 'orange', 'magenta', 'light_blue', 'yellow', 'lime', 'pink', 'gray',
  'light_gray', 'cyan', 'purple', 'blue', 'brown', 'green', 'red', 'black',
];
const DYE_NAME_TO_INT = Object.fromEntries(DYE_INT_TO_NAME.map((n, i) => [n, i]));

const LEGACY_BANNER_PATTERN_MAP = {
  b: 'base', bs: 'stripe_bottom', ts: 'stripe_top', ls: 'stripe_left', rs: 'stripe_right',
  cs: 'stripe_center', ms: 'stripe_middle', drs: 'stripe_downright', dls: 'stripe_downleft',
  ss: 'small_stripes', cr: 'cross', sc: 'straight_cross', ld: 'diagonal_left',
  rud: 'diagonal_up_right', lud: 'diagonal_up_left', rd: 'diagonal_right',
  vh: 'half_vertical', vhr: 'half_vertical_right', hh: 'half_horizontal', hhb: 'half_horizontal_bottom',
  bl: 'square_bottom_left', br: 'square_bottom_right', tl: 'square_top_left', tr: 'square_top_right',
  bt: 'triangle_bottom', tt: 'triangle_top', bts: 'triangles_bottom', tts: 'triangles_top',
  mc: 'circle', mr: 'rhombus', bo: 'border', cbo: 'curly_border', bri: 'bricks',
  gra: 'gradient', gru: 'gradient_up', cre: 'creeper', sku: 'skull', flo: 'flower',
  moj: 'mojang', glb: 'globe', pig: 'piglin', flw: 'flow', gus: 'guster',
};

const LEGACY_BEACON_EFFECT_MAP = {
  1: 'speed', 3: 'haste', 5: 'strength', 8: 'jump_boost', 10: 'regeneration', 11: 'resistance',
};

function flattenTextComponent(c) {
  if (c === undefined || c === null) return '';
  if (Array.isArray(c)) return c.map(flattenTextComponent).join('');
  if (typeof c === 'object') return flattenTextComponent(c.text) + flattenTextComponent(c.extra);
  return String(c);
}

function parseNbtTextValue(raw) {
  if (raw === undefined || raw === null) return '';
  if (typeof raw === 'object') return flattenTextComponent(raw);
  const s = String(raw).trim();
  if (/^(\{[\s\S]*\}|\[[\s\S]*\]|"[\s\S]*")$/.test(s)) {
    try {
      const obj = JSON.parse(s);
      if (typeof obj === 'string' || Array.isArray(obj) || typeof obj?.text === 'string' || Array.isArray(obj?.extra)) {
        return flattenTextComponent(obj);
      }
    } catch {}
  }
  return s;
}

function normalizeDyeColorName(val, fallback = 'white') {
  if (typeof val === 'number' && Number.isFinite(val)) {
    return DYE_INT_TO_NAME[Math.max(0, Math.min(15, Math.round(val)))] || fallback;
  }
  const s = stripNs(String(val || '')).toLowerCase();
  if (s in DYE_NAME_TO_INT) return s;
  const n = Number(s);
  if (Number.isFinite(n) && s !== '') {
    return DYE_INT_TO_NAME[Math.max(0, Math.min(15, Math.round(n)))] || fallback;
  }
  return fallback;
}

function extractNestedContainerItems(it) {
  const out = [];
  // Modern 1.20.5+ / 1.21.4 Data Components: components["minecraft:container"]
  const compList = it?.components?.['minecraft:container'];
  if (Array.isArray(compList)) {
    for (const entry of compList) {
      if (!entry || typeof entry !== 'object') continue;
      const itemObj = entry.item || entry;
      const id = stripNs(String(itemObj.id || ''));
      const count = Number(itemObj.count ?? itemObj.Count ?? 1);
      if (id && count > 0) {
        const ms = maxStackForItem(id);
        out.push({ slot: Number(entry.slot ?? entry.Slot ?? out.length), item: id, count: Math.min(count, ms), max_stack: ms });
      }
    }
  }
  // Legacy <1.20.5 BlockEntityTag.Items
  if (!out.length) {
    const legacy = it?.tag?.BlockEntityTag?.Items;
    if (Array.isArray(legacy)) {
      for (const entry of legacy) {
        if (!entry || typeof entry !== 'object') continue;
        const id = stripNs(String(entry.id || ''));
        const count = Number(entry.count ?? entry.Count ?? 1);
        if (id && count > 0) {
          const ms = maxStackForItem(id);
          out.push({ slot: Number(entry.Slot ?? entry.slot ?? out.length), item: id, count: Math.min(count, ms), max_stack: ms });
        }
      }
    }
  }
  return out;
}

function extractSignTextSide(rawSide) {
  if (!rawSide || typeof rawSide !== 'object') return null;
  const msgs = Array.isArray(rawSide.messages) ? rawSide.messages.map((m) => String(m ?? '')) : [];
  return {
    messages: msgs.slice(0, 4),
    color: String(rawSide.color || 'black'),
    has_glowing_text: !!rawSide.has_glowing_text,
  };
}

function extractInventory(te, blk) {
  if (!te || typeof te !== 'object') return null;
  const mcId = getMcId(blk) || blk.type || '';

  // 1. Lectern
  if (blk.type === 'lectern' || (blk.type === 'container' && blk.kind === 'lectern')) {
    const page = Number(te.Page || 0);
    blk.signal = 'Book' in te ? Math.max(1, Math.min(15, page + 1)) : 0;
    if ('Book' in te) {
      blk.props = { ...(blk.props || {}), has_book: 'true' };
    }
    return null;
  }

  // 2. Signs & Hanging Signs (front_text / back_text + legacy Text1..4)
  if (isSignBlock(blk)) {
    const front = extractSignTextSide(te.front_text);
    const back = extractSignTextSide(te.back_text);
    let legacyMsgs = null;
    if (!front && ('Text1' in te || 'Text2' in te || 'Text3' in te || 'Text4' in te)) {
      legacyMsgs = [te.Text1, te.Text2, te.Text3, te.Text4].map((s) => String(s ?? ''));
    }
    if (front || back || legacyMsgs) {
      blk.block_entity = {
        id: mcId.includes('hanging_sign') ? 'hanging_sign' : 'sign',
        front_text: front || { messages: legacyMsgs || ['', '', '', ''], color: String(te.Color || 'black'), has_glowing_text: !!te.GlowingText },
        ...(back ? { back_text: back } : {}),
        is_waxed: !!te.is_waxed,
      };
    }
    return null;
  }

  // 3. Jukebox
  if (mcId === 'jukebox') {
    if (te.RecordItem && typeof te.RecordItem === 'object') {
      blk.block_entity = {
        id: 'jukebox',
        record_item: stripNs(String(te.RecordItem.id || 'music_disc_13')),
        record_count: Number(te.RecordItem.count ?? te.RecordItem.Count ?? 1),
        ticks_since_song_started: Number(te.ticks_since_song_started ?? 0),
      };
      blk.props = { ...(blk.props || {}), has_record: 'true' };
    }
    return null;
  }

  // 4. Decorated Pot
  if (mcId === 'decorated_pot') {
    const sherds = Array.isArray(te.sherds) ? te.sherds.map((s) => stripNs(String(s))) : [];
    const item = te.item && typeof te.item === 'object'
      ? { item: stripNs(String(te.item.id || 'brick')), count: Number(te.item.count ?? te.item.Count ?? 1) }
      : null;
    if (sherds.length || item) {
      blk.block_entity = { id: 'decorated_pot', ...(sherds.length ? { sherds } : {}), ...(item ? { item } : {}) };
    }
    return null;
  }

  // 5. Beehive / Bee Nest
  if (mcId === 'beehive' || mcId === 'bee_nest') {
    const rawBees = Array.isArray(te.bees) ? te.bees : (Array.isArray(te.Bees) ? te.Bees : []);
    if (rawBees.length) {
      blk.block_entity = {
        id: 'beehive',
        bees: rawBees.map((bee) => ({
          min_ticks_in_hive: Number(bee.min_ticks_in_hive ?? bee.MinOccupationTicks ?? 2400),
          ticks_in_hive: Number(bee.ticks_in_hive ?? bee.TicksInHive ?? 0),
          entity_id: stripNs(String(bee.entity_data?.id || bee.EntityData?.id || 'bee')),
        })),
      };
    }
    return null;
  }

  // 5b. Banners (1.20.5+ `patterns` + legacy `Patterns`)
  if (isBannerBlock(blk)) {
    const rawPats = Array.isArray(te.patterns) ? te.patterns : (Array.isArray(te.Patterns) ? te.Patterns : []);
    const patterns = [];
    for (const p of rawPats) {
      if (!p || typeof p !== 'object') continue;
      let patId = p.pattern ?? p.Pattern ?? '';
      if (patId && typeof patId === 'object') patId = patId.asset_id || patId.id || '';
      patId = stripNs(String(patId)).toLowerCase();
      if (patId in LEGACY_BANNER_PATTERN_MAP) patId = LEGACY_BANNER_PATTERN_MAP[patId];
      if (!patId) continue;
      const color = normalizeDyeColorName(p.color ?? p.Color, 'white');
      patterns.push({ pattern: patId, color });
    }
    const customName = te.CustomName !== undefined ? parseNbtTextValue(te.CustomName) : '';
    if (patterns.length || customName) {
      blk.block_entity = {
        id: 'banner',
        patterns,
        ...(customName ? { custom_name: customName } : {}),
      };
    }
    return null;
  }

  // 5c. Beacon BlockEntity (1.20.5+ `primary_effect`/`secondary_effect` + legacy `Primary`/`Secondary` + `Levels`)
  if (mcId === 'beacon') {
    let primary = te.primary_effect ? stripNs(String(te.primary_effect)) : '';
    if (!primary && te.Primary !== undefined && Number(te.Primary) > 0) {
      primary = LEGACY_BEACON_EFFECT_MAP[Number(te.Primary)] || String(te.Primary);
    }
    let secondary = te.secondary_effect ? stripNs(String(te.secondary_effect)) : '';
    if (!secondary && te.Secondary !== undefined && Number(te.Secondary) > 0) {
      secondary = LEGACY_BEACON_EFFECT_MAP[Number(te.Secondary)] || String(te.Secondary);
    }
    const levels = te.Levels !== undefined ? Number(te.Levels) : undefined;
    const customName = te.CustomName !== undefined ? parseNbtTextValue(te.CustomName) : '';
    if (primary || secondary || levels !== undefined || customName) {
      blk.block_entity = {
        id: 'beacon',
        ...(primary ? { primary_effect: primary } : {}),
        ...(secondary ? { secondary_effect: secondary } : {}),
        ...(levels !== undefined ? { levels } : {}),
        ...(customName ? { custom_name: customName } : {}),
      };
    }
    return null;
  }

  // 5d. Command Block BlockEntity (`Command`, `auto`, `powered`, `conditionMet`, `TrackOutput`, `SuccessCount`)
  if (isCommandBlock(blk)) {
    const command = te.Command !== undefined ? String(te.Command) : '';
    const auto = Number(te.auto || 0) !== 0;
    const powered = Number(te.powered || 0) !== 0;
    const conditionMet = Number(te.conditionMet || 0) !== 0;
    const trackOutput = te.TrackOutput === undefined ? true : Number(te.TrackOutput) !== 0;
    const successCount = Number(te.SuccessCount || 0);
    const customName = te.CustomName !== undefined ? parseNbtTextValue(te.CustomName) : '';
    if (command || auto || powered || conditionMet || successCount || customName || te.TrackOutput !== undefined) {
      blk.block_entity = {
        id: 'command_block',
        command,
        auto,
        powered,
        condition_met: conditionMet,
        track_output: trackOutput,
        success_count: successCount,
        ...(customName ? { custom_name: customName } : {}),
      };
    }
    return null;
  }

  // 5e. Campfire / Soul Campfire BlockEntity (`Items`, `CookingTimes`, `CookingTotalTimes`)
  if (mcId === 'campfire' || mcId === 'soul_campfire') {
    const rawItems = Array.isArray(te.Items) ? te.Items : [];
    const items = [];
    const cookingSlots = [];
    for (let i = 0; i < rawItems.length; i++) {
      const it = rawItems[i];
      if (!it || typeof it !== 'object') continue;
      const slot = Number(it.Slot ?? it.slot ?? i);
      const id = stripNs(String(it.id || it.item || ''));
      const count = Number(it.count ?? it.Count ?? 1);
      if (id && count > 0) {
        items.push({ slot, item: id, count });
        cookingSlots[slot] = id;
      }
    }
    const cookingTimes = Array.isArray(te.CookingTimes) ? te.CookingTimes.map((v) => Number(v) | 0) : [];
    const cookingTotalTimes = Array.isArray(te.CookingTotalTimes) ? te.CookingTotalTimes.map((v) => Number(v) | 0) : [];
    if (items.length || cookingTimes.length || cookingTotalTimes.length) {
      blk.block_entity = {
        id: 'campfire',
        ...(items.length ? { items } : {}),
        ...(cookingTimes.length ? { cooking_times: cookingTimes } : {}),
        ...(cookingTotalTimes.length ? { cooking_total_times: cookingTotalTimes } : {}),
      };
      if (cookingSlots.some(Boolean)) {
        blk.cooking_slots = cookingSlots.map((s) => s || '');
      }
    }
    return null;
  }

  // 5f. Monster Spawner & Trial Spawner BlockEntity (`SpawnData`, `Delay`)
  if (mcId === 'spawner' || mcId === 'trial_spawner') {
    const sd = te.SpawnData || te.spawn_data || null;
    const rawMobId = sd?.entity?.id || sd?.id || te.EntityId || te.EntityIdentifier || '';
    const spawnMob = rawMobId ? stripNs(String(rawMobId)).toLowerCase() : '';
    const delay = te.Delay !== undefined ? Number(te.Delay) : (te.delay !== undefined ? Number(te.delay) : undefined);
    if (spawnMob || delay !== undefined) {
      blk.block_entity = {
        id: mcId === 'trial_spawner' ? 'trial_spawner' : 'mob_spawner',
        ...(spawnMob ? { spawn_mob: spawnMob, spawn_data: { entity: { id: `minecraft:${spawnMob}` } } } : {}),
        ...(delay !== undefined ? { delay } : {}),
      };
      if (spawnMob) blk.spawn_mob = spawnMob;
      if (delay !== undefined) blk.delay = delay;
    }
    return null;
  }

  // 6. Standard Container / Brewing Stand / Furnace / Chiseled Bookshelf / Shulker Box Inventories
  const nSlots = defaultSlotsForBlock(blk);
  const items = Array.isArray(te.Items) ? te.Items : [];
  const slots = [];
  let total = 0;
  for (const it of items) {
    if (!it || typeof it !== 'object') continue;
    const slot = Number(it.Slot ?? it.slot ?? 0);
    if (slot >= 0 && slot < nSlots) {
      const id = stripNs(String(it.id || 'stone'));
      const count = Number(it.count ?? it.Count ?? 1);
      if (count > 0) {
        const ms = maxStackForItem(id);
        const clamped = Math.min(count, ms);
        const slotEntry = { slot, item: id, count: clamped, max_stack: ms };
        const nested = extractNestedContainerItems(it);
        if (nested.length) slotEntry.contents = nested;
        slots.push(slotEntry);
        total += clamped;
      }
    }
  }

  // Brewing Stand BE metadata + has_bottle_0..2 sync
  if (mcId === 'brewing_stand') {
    const brewTime = Number(te.BrewTime ?? 0);
    const fuel = Number(te.Fuel ?? 0);
    const nextProps = { ...(blk.props || {}) };
    for (let bi = 0; bi < 3; bi++) {
      if (slots.some((s) => s.slot === bi)) nextProps[`has_bottle_${bi}`] = 'true';
    }
    blk.props = nextProps;
    if (total === 0 && brewTime === 0 && fuel === 0) return null;
    const inv = { size: 5, is_shulker: false, slots };
    if (brewTime) inv.brew_time = brewTime;
    if (fuel) inv.fuel = fuel;
    return inv;
  }

  // Furnace / Blast Furnace / Smoker BE metadata (`BurnTime`, `CookTime`, `CookTimeTotal`)
  const isFurnace = mcId === 'furnace' || mcId === 'blast_furnace' || mcId === 'smoker' || blk.kind === 'furnace' || blk.kind === 'blast_furnace' || blk.kind === 'smoker';
  if (isFurnace) {
    const burnTime = te.BurnTime !== undefined ? Number(te.BurnTime) : (te.lit_time_remaining !== undefined ? Number(te.lit_time_remaining) : undefined);
    const cookTime = te.CookTime !== undefined ? Number(te.CookTime) : (te.cooking_time_spent !== undefined ? Number(te.cooking_time_spent) : undefined);
    const cookTimeTotal = te.CookTimeTotal !== undefined ? Number(te.CookTimeTotal) : (te.cooking_total_time !== undefined ? Number(te.cooking_total_time) : undefined);
    if (burnTime !== undefined || cookTime !== undefined || cookTimeTotal !== undefined) {
      blk.block_entity = {
        ...(blk.block_entity || {}),
        id: (mcId === 'blast_furnace' || mcId === 'smoker') ? mcId : 'furnace',
        ...(burnTime !== undefined ? { burn_time: burnTime } : {}),
        ...(cookTime !== undefined ? { cook_time: cookTime } : {}),
        ...(cookTimeTotal !== undefined ? { cook_time_total: cookTimeTotal } : {}),
      };
    }
    if (total === 0) return null;
    const inv = { size: 3, is_shulker: false, slots };
    if (burnTime !== undefined) inv.burn_time = burnTime;
    if (cookTime !== undefined) inv.cook_time = cookTime;
    if (cookTimeTotal !== undefined) inv.cook_time_total = cookTimeTotal;
    return inv;
  }

  // Chiseled Bookshelf BE metadata + occupied_slots sync
  if (mcId === 'chiseled_bookshelf') {
    let occ = typeof blk.occupied_slots === 'number' ? blk.occupied_slots : 0;
    const nextProps = { ...(blk.props || {}) };
    for (const s of slots) {
      if (s.slot >= 0 && s.slot < 6) {
        occ |= (1 << s.slot);
        nextProps[`slot_${s.slot}_occupied`] = 'true';
      }
    }
    blk.occupied_slots = occ;
    blk.props = nextProps;
    const lastSlot = te.last_interacted_slot !== undefined ? Number(te.last_interacted_slot) : -1;
    if (lastSlot >= 0) blk.block_entity = { ...(blk.block_entity || {}), id: 'chiseled_bookshelf', last_interacted_slot: lastSlot };
    if (total === 0) return null;
    const inv = { size: 6, is_shulker: false, slots };
    if (lastSlot >= 0) inv.last_interacted_slot = lastSlot;
    return inv;
  }

  let lockedSlots = 0;
  if (Array.isArray(te.disabled_slots)) {
    for (const ds of te.disabled_slots) {
      const idx = Number(ds);
      if (idx >= 0 && idx < 9) lockedSlots |= (1 << idx);
    }
  }
  if (total === 0 && lockedSlots === 0) return null;
  if (blk.type === 'hopper' || blk.type === 'dropper') blk.items = total;
  const isShulker =
    blk.type === 'shulker_box' ||
    blk.type?.endsWith('_shulker_box') ||
    (blk.type === 'container' && blk.kind === 'shulker_box') ||
    mcId.endsWith('_shulker_box');
  const inv = { size: nSlots, is_shulker: isShulker, slots };
  if (lockedSlots) inv.locked_slots = lockedSlots;
  return inv;
}

// Blocks that always carry a block entity whose id is the block id and that Studio has no fields for.
const SELF_NAMED_BLOCK_ENTITIES = new Set(['conduit', 'bell', 'enchanting_table']);

function blockEntityIdForBlock(blk) {
  const mcId = getMcId(blk);
  if (mcId) {
    if (mcId === 'shulker_box' || mcId.endsWith('_shulker_box')) return 'minecraft:shulker_box';
    if (mcId.endsWith('_hanging_sign')) return 'minecraft:hanging_sign';
    if (mcId.endsWith('_sign')) return 'minecraft:sign';
    if (mcId.endsWith('_banner') || mcId.endsWith('_wall_banner') || mcId === 'banner') return 'minecraft:banner';
    if (mcId === 'beacon') return 'minecraft:beacon';
    if (mcId === 'command_block' || mcId === 'repeating_command_block' || mcId === 'chain_command_block') return 'minecraft:command_block';
    if (mcId === 'bee_nest' || mcId === 'beehive') return 'minecraft:beehive';
    if (mcId === 'campfire' || mcId === 'soul_campfire') return 'minecraft:campfire';
    if (mcId === 'spawner') return 'minecraft:mob_spawner';
    if (mcId === 'trial_spawner') return 'minecraft:trial_spawner';
    if (SELF_NAMED_BLOCK_ENTITIES.has(mcId)) return `minecraft:${mcId}`;
    if (['chest', 'trapped_chest', 'furnace', 'blast_furnace', 'smoker', 'barrel', 'hopper', 'dropper', 'dispenser', 'crafter', 'lectern', 'brewing_stand', 'chiseled_bookshelf', 'jukebox', 'decorated_pot', 'shelf'].includes(mcId)) {
      return `minecraft:${mcId}`;
    }
  }
  if (blk?.type) {
    if (blk.type === 'shulker_box' || blk.type.endsWith('_shulker_box')) return 'minecraft:shulker_box';
    if (blk.type.endsWith('_hanging_sign')) return 'minecraft:hanging_sign';
    if (blk.type.endsWith('_sign')) return 'minecraft:sign';
    if (blk.type.endsWith('_banner') || blk.type.endsWith('_wall_banner') || blk.type === 'banner') return 'minecraft:banner';
    if (blk.type === 'beacon') return 'minecraft:beacon';
    if (blk.type === 'command_block' || blk.type === 'repeating_command_block' || blk.type === 'chain_command_block') return 'minecraft:command_block';
    if (blk.type === 'bee_nest' || blk.type === 'beehive') return 'minecraft:beehive';
    if (blk.type === 'campfire' || blk.type === 'soul_campfire') return 'minecraft:campfire';
    if (blk.type === 'spawner') return 'minecraft:mob_spawner';
    if (blk.type === 'trial_spawner') return 'minecraft:trial_spawner';
    if (SELF_NAMED_BLOCK_ENTITIES.has(blk.type)) return `minecraft:${blk.type}`;
    if (['hopper', 'dropper', 'dispenser', 'barrel', 'chest', 'trapped_chest', 'furnace', 'blast_furnace', 'smoker', 'crafter', 'lectern', 'brewing_stand', 'chiseled_bookshelf', 'jukebox', 'decorated_pot', 'shelf'].includes(blk.type)) {
      return `minecraft:${blk.type}`;
    }
    if (blk.type === 'container') {
      const ck = blk.kind || 'barrel';
      if (ck === 'shulker_box' || ck.endsWith('_shulker_box')) return 'minecraft:shulker_box';
      return `minecraft:${ck}`;
    }
  }
  return 'minecraft:barrel';
}

function buildItemsNbtList(slots) {
  const items = [];
  (slots || []).forEach((st, sIdx) => {
    if (!st) return;
    const slotNum = st.slot !== undefined ? Number(st.slot) : sIdx;
    const nm = String(st.item || 'stone');
    const itemTag = {
      Slot: tByte(slotNum),
      id: tStr(nm.includes(':') ? nm : `minecraft:${nm}`),
      count: tInt(st.count || 1),
    };
    // Modern 1.21.4 nested Shulker Box container data component
    if (Array.isArray(st.contents) && st.contents.length) {
      const containerEntries = st.contents.map((sub, subIdx) => {
        const subName = String(sub.item || 'stone');
        return {
          slot: tInt(sub.slot !== undefined ? Number(sub.slot) : subIdx),
          item: {
            id: tStr(subName.includes(':') ? subName : `minecraft:${subName}`),
            count: tInt(sub.count || 1),
          },
        };
      });
      itemTag.components = {
        'minecraft:container': tList(TAG_COMPOUND, containerEntries),
      };
    }
    items.push(itemTag);
  });
  return items;
}

function buildSignSideNbt(side) {
  const msgs = Array.isArray(side?.messages) ? side.messages.slice(0, 4) : ['', '', '', ''];
  while (msgs.length < 4) msgs.push('');
  return {
    messages: tList(TAG_STRING, msgs.map((m) => String(m ?? ''))),
    color: tStr(String(side?.color || 'black')),
    has_glowing_text: tByte(side?.has_glowing_text ? 1 : 0),
  };
}

function buildBlockEntityPayload(blk, inv) {
  const teId = blockEntityIdForBlock(blk);
  const fields = {};
  const mcId = getMcId(blk) || blk?.type || '';
  const be = blk?.block_entity;

  // 1. Lectern
  const isLectern = blk && (blk.type === 'lectern' || (blk.type === 'container' && blk.kind === 'lectern'));
  if (isLectern) {
    const sig = blk.signal | 0;
    const hasBook = sig > 0 || blk.props?.has_book === 'true';
    if (!hasBook && !inv) return null;
    fields.Page = tInt(Math.max(0, sig - 1));
    fields.Book = { id: tStr('minecraft:written_book'), count: tInt(1) };
    return { teId: 'minecraft:lectern', fields };
  }

  // 2. Signs & Hanging Signs
  if (isSignBlock(blk) && be) {
    if (be.front_text) fields.front_text = buildSignSideNbt(be.front_text);
    if (be.back_text) fields.back_text = buildSignSideNbt(be.back_text);
    fields.is_waxed = tByte(be.is_waxed ? 1 : 0);
    return { teId, fields };
  }

  // 3. Jukebox
  if (mcId === 'jukebox' && be?.record_item) {
    const rName = String(be.record_item);
    fields.RecordItem = {
      id: tStr(rName.includes(':') ? rName : `minecraft:${rName}`),
      count: tInt(be.record_count || 1),
    };
    fields.ticks_since_song_started = tLong(BigInt(Math.max(0, Math.floor(Number(be.ticks_since_song_started || 0)))));
    return { teId: 'minecraft:jukebox', fields };
  }

  // 4. Decorated Pot
  if (mcId === 'decorated_pot' && be) {
    if (Array.isArray(be.sherds) && be.sherds.length) {
      fields.sherds = tList(TAG_STRING, be.sherds.map((s) => (s.includes(':') ? s : `minecraft:${s}`)));
    }
    if (be.item?.item) {
      const iName = String(be.item.item);
      fields.item = {
        id: tStr(iName.includes(':') ? iName : `minecraft:${iName}`),
        count: tInt(be.item.count || 1),
      };
    }
    return { teId: 'minecraft:decorated_pot', fields };
  }

  // 5. Beehive / Bee Nest
  if ((mcId === 'beehive' || mcId === 'bee_nest') && Array.isArray(be?.bees) && be.bees.length) {
    fields.bees = tList(TAG_COMPOUND, be.bees.map((b) => {
      const eid = String(b.entity_id || 'bee');
      return {
        min_ticks_in_hive: tInt(b.min_ticks_in_hive ?? 2400),
        ticks_in_hive: tInt(b.ticks_in_hive ?? 0),
        entity_data: { id: tStr(eid.includes(':') ? eid : `minecraft:${eid}`) },
      };
    }));
    return { teId: 'minecraft:beehive', fields };
  }

  // 5b. Banner
  if (isBannerBlock(blk) && be) {
    if (Array.isArray(be.patterns) && be.patterns.length) {
      fields.patterns = tList(TAG_COMPOUND, be.patterns.map((p) => {
        const pat = String(p.pattern || 'base');
        return {
          pattern: tStr(pat.includes(':') ? pat : `minecraft:${pat}`),
          color: tStr(normalizeDyeColorName(p.color, 'white')),
        };
      }));
    }
    if (be.custom_name) fields.CustomName = tStr(String(be.custom_name));
    return { teId: 'minecraft:banner', fields };
  }

  // 5c. Beacon
  if (mcId === 'beacon' && be) {
    if (be.primary_effect) {
      const pe = String(be.primary_effect);
      fields.primary_effect = tStr(pe.includes(':') ? pe : `minecraft:${pe}`);
    }
    if (be.secondary_effect) {
      const se = String(be.secondary_effect);
      fields.secondary_effect = tStr(se.includes(':') ? se : `minecraft:${se}`);
    }
    if (be.levels !== undefined) fields.Levels = tInt(Number(be.levels));
    if (be.custom_name) fields.CustomName = tStr(String(be.custom_name));
    return { teId: 'minecraft:beacon', fields };
  }

  // 5d. Command Block
  if (isCommandBlock(blk) && be) {
    fields.Command = tStr(String(be.command || ''));
    fields.auto = tByte(be.auto ? 1 : 0);
    fields.powered = tByte(be.powered ? 1 : 0);
    fields.conditionMet = tByte(be.condition_met ? 1 : 0);
    fields.TrackOutput = tByte(be.track_output === false ? 0 : 1);
    fields.SuccessCount = tInt(Number(be.success_count || 0));
    if (be.custom_name) fields.CustomName = tStr(String(be.custom_name));
    return { teId: 'minecraft:command_block', fields };
  }

  // 5e. Campfire / Soul Campfire (`Items`, `CookingTimes`, `CookingTotalTimes`)
  if (mcId === 'campfire' || mcId === 'soul_campfire') {
    const rawSlots = Array.isArray(be?.items)
      ? be.items
      : (Array.isArray(be?.Items)
        ? be.Items.map((it, idx) => ({ slot: it.Slot ?? it.slot ?? idx, item: stripNs(String(it.id || it.item || '')), count: Number(it.count ?? it.Count ?? 1) }))
        : (Array.isArray(blk?.cooking_slots)
          ? blk.cooking_slots.map((s, idx) => (s ? { slot: idx, item: typeof s === 'string' ? stripNs(s) : stripNs(String(s.item || s.id || '')), count: 1 } : null)).filter(Boolean)
          : (inv?.slots || [])));
    const ct = Array.isArray(be?.cooking_times) ? be.cooking_times : (Array.isArray(be?.CookingTimes) ? be.CookingTimes : null);
    const ctt = Array.isArray(be?.cooking_total_times) ? be.cooking_total_times : (Array.isArray(be?.CookingTotalTimes) ? be.CookingTotalTimes : null);
    if (!rawSlots.length && !ct && !ctt) return null;
    if (rawSlots.length) fields.Items = tList(TAG_COMPOUND, buildItemsNbtList(rawSlots));
    if (ct) fields.CookingTimes = tIntArr(ct.map((n) => Math.trunc(Number(n) || 0)));
    if (ctt) fields.CookingTotalTimes = tIntArr(ctt.map((n) => Math.trunc(Number(n) || 0)));
    return { teId: 'minecraft:campfire', fields };
  }

  // 5f. Spawner & Trial Spawner (`SpawnData`, `Delay`)
  if (mcId === 'spawner' || mcId === 'trial_spawner') {
    const spawnMob = be?.spawn_mob || be?.mob || stripNs(String(be?.spawn_data?.entity?.id || be?.SpawnData?.entity?.id || blk?.spawn_mob || ''));
    const delay = be?.delay ?? be?.Delay ?? blk?.delay;
    if (!spawnMob && delay === undefined) return null;
    if (spawnMob) {
      const fullId = spawnMob.includes(':') ? spawnMob : `minecraft:${spawnMob}`;
      fields.SpawnData = { entity: { id: tStr(fullId) } };
    }
    if (delay !== undefined) fields.Delay = tShort(Math.trunc(Number(delay) || 0));
    return { teId: mcId === 'trial_spawner' ? 'minecraft:trial_spawner' : 'minecraft:mob_spawner', fields };
  }

  // 5g. Furnace / Blast Furnace / Smoker (even when empty if BurnTime/CookTime/CookTimeTotal set!)
  const isFurnaceBlock = mcId === 'furnace' || mcId === 'blast_furnace' || mcId === 'smoker' || blk?.kind === 'furnace' || blk?.kind === 'blast_furnace' || blk?.kind === 'smoker';
  if (isFurnaceBlock) {
    const burnTime = be?.burn_time ?? inv?.burn_time ?? be?.BurnTime;
    const cookTime = be?.cook_time ?? inv?.cook_time ?? be?.CookTime;
    const cookTimeTotal = be?.cook_time_total ?? inv?.cook_time_total ?? be?.CookTimeTotal;
    const hasItems = !!(inv?.slots?.length);
    if (!hasItems && burnTime === undefined && cookTime === undefined && cookTimeTotal === undefined) return null;
    if (hasItems) fields.Items = tList(TAG_COMPOUND, buildItemsNbtList(inv.slots));
    if (burnTime !== undefined) fields.BurnTime = tShort(Math.trunc(Number(burnTime) || 0));
    if (cookTime !== undefined) fields.CookTime = tShort(Math.trunc(Number(cookTime) || 0));
    if (cookTimeTotal !== undefined) fields.CookTimeTotal = tShort(Math.trunc(Number(cookTimeTotal) || 0));
    return { teId, fields };
  }

  if (!inv && be && Array.isArray(be.Items) && be.Items.length) {
    const slots = be.Items.map((it, idx) => ({
      slot: it.Slot ?? it.slot ?? idx,
      item: String(it.id || it.item || 'stone').replace(/^minecraft:/, ''),
      count: Number(it.Count ?? it.count ?? 1),
    }));
    fields.Items = tList(TAG_COMPOUND, buildItemsNbtList(slots));
    return { teId: be.id || teId, fields };
  }
  if (SELF_NAMED_BLOCK_ENTITIES.has(mcId)) {
    if (mcId === 'enchanting_table' && be?.custom_name) fields.CustomName = tText(be.custom_name);
    return { teId, fields };
  }

  if (!inv) return null;
  const items = buildItemsNbtList(inv.slots);
  fields.Items = tList(TAG_COMPOUND, items);

  // 6. Brewing Stand BE fields
  if (mcId === 'brewing_stand') {
    fields.BrewTime = tShort(inv.brew_time ?? 0);
    fields.Fuel = tByte(inv.fuel ?? 0);
    return { teId: 'minecraft:brewing_stand', fields };
  }

  // 7. Chiseled Bookshelf BE fields
  if (mcId === 'chiseled_bookshelf') {
    const last = inv.last_interacted_slot ?? be?.last_interacted_slot;
    if (last !== undefined && last !== null) fields.last_interacted_slot = tInt(Number(last));
    return { teId: 'minecraft:chiseled_bookshelf', fields };
  }

  const isCrafter = blk && (blk.type === 'crafter' || (blk.type === 'container' && blk.kind === 'crafter'));
  if (isCrafter && (inv.locked_slots | 0) !== 0) {
    const disabled = [];
    for (let i = 0; i < 9; i++) {
      if ((inv.locked_slots >> i) & 1) disabled.push(i);
    }
    fields.disabled_slots = tIntArr(disabled);
  }
  return { teId, fields };
}

function collectBlockEntities(circuit, posMap, minX, minY, minZ) {
  const invByRel = new Map();
  for (const inv of circuit.inventories || []) {
    if (!inv?.pos) continue;
    const rx = inv.pos[0] - minX, ry = inv.pos[1] - minY, rz = inv.pos[2] - minZ;
    invByRel.set(`${rx},${ry},${rz}`, { rx, ry, rz, inv });
  }
  const out = [];
  const seen = new Set();
  for (const [k, { rx, ry, rz, inv }] of invByRel.entries()) {
    const blk = posMap.get(k) || {};
    const built = buildBlockEntityPayload(blk, inv);
    if (built) {
      out.push({ key: k, rx, ry, rz, ...built });
      seen.add(k);
    }
  }
  for (const [k, blk] of posMap.entries()) {
    if (seen.has(k)) continue;
    const isLectern = blk.type === 'lectern' || (blk.type === 'container' && blk.kind === 'lectern');
    const needsBe = !!blk.block_entity
      || (isLectern && ((blk.signal | 0) > 0 || blk.props?.has_book === 'true'))
      || (Array.isArray(blk.cooking_slots) && blk.cooking_slots.some(Boolean))
      || !!blk.spawn_mob
      || SELF_NAMED_BLOCK_ENTITIES.has(getMcId(blk) || blk.type);
    if (needsBe) {
      const built = buildBlockEntityPayload(blk, null);
      if (built) {
        out.push({
          key: k,
          rx: blk.pos[0] - minX,
          ry: blk.pos[1] - minY,
          rz: blk.pos[2] - minZ,
          ...built,
        });
      }
    }
  }
  return out;
}

// --- Engine entity fields <-> entity NBT (tables in entity_fields.js) ---
// The Python SDK does the same in python/rsforge/schematics.py.
const KIND_FIELDS = new Set(Object.values(ENTITY_FIELDS.kind_fields).flat());
const FIELD_TYPE = Object.fromEntries(
  [ENTITY_FIELDS.fields, ENTITY_FIELDS.kind_fields].flatMap((sec) => Object.entries(sec).flatMap(([t, names]) => names.map((f) => [f, t]))),
);
const FIELD_DEFAULTS = {
  ...Object.fromEntries(Object.entries(FIELD_TYPE).filter(([f]) => !KIND_FIELDS.has(f)).map(([f, t]) => [f, t === 'string' ? '' : 0])),
  ...ENTITY_FIELDS.defaults,
};
const FIELD_NAMES = ENTITY_FIELDS.names;
const ENGINE_TAGS = Object.fromEntries(Object.keys(FIELD_TYPE).map((f) => [
  f,
  (KIND_FIELDS.has(f) || ENTITY_FIELDS.prefixed.includes(f) ? 'RSEngine' : '') + f.split('_').map((w) => w[0].toUpperCase() + w.slice(1)).join(''),
]));
const ENTITY_REF_FIELDS = Object.keys(FIELD_TYPE).filter((f) => FIELD_TYPE[f] === 'entity' || FIELD_TYPE[f] === 'entity_list');
const VERBATIM_STRINGS = new Set(['custom_name', 'owner']);
const TAG_LIMITS = { byte: 0x7f, short: 0x7fff, int: 0x7fffffff };
const EFFECT_BY_ID = new Map(ENTITY_FIELDS.effects.filter((r) => r[0]).map((r) => [r[0], r]));
const EFFECT_BY_BEDROCK_ID = new Map(ENTITY_FIELDS.effects.filter((r) => r[3]).map((r) => [r[3], r]));
// Numeric ids of Java before 1.20.2 where they differ from Bedrock.
const EFFECT_BY_LEGACY_JAVA_ID = new Map([
  ...[...EFFECT_BY_BEDROCK_ID].filter(([n]) => n < 24),
  [24, EFFECT_BY_ID.get('glowing')], [25, EFFECT_BY_ID.get('levitation')], [30, EFFECT_BY_ID.get('dolphins_grace')],
]);
const POTION_BY_EFFECT = Object.fromEntries(Object.entries(ENTITY_FIELDS.potions).map(([p, e]) => [e, p]));
const CONTAINER_SLOTS = { hopper_minecart: 5, mob_inventory: 15 };
const LLAMAS = new Set(['llama', 'trader_llama']);
const EQUID_MOBS = new Set(['horse', 'donkey', 'mule', 'camel', ...LLAMAS]);
const PACK_MOBS = new Set(['donkey', 'mule', ...LLAMAS]);
/** Strength 1..5; the engine takes 3 when it is not set. */
export const llamaStrength = (ent) => Math.max(1, Math.min(5, Math.trunc(Number(ent.llama_strength ?? ent.strength) || 3)));
const HELMET_MAX_DURABILITY = {
  leather_helmet: 55, golden_helmet: 77, chainmail_helmet: 165, iron_helmet: 165, turtle_helmet: 275, diamond_helmet: 363, netherite_helmet: 407,
};
const withNs = (s) => (String(s).includes(':') ? String(s) : `minecraft:${s}`);
const shortId = (s) => stripNs(String(s ?? '')).trim().toLowerCase();
const isSet = (v) => v !== undefined && v !== null;
const tWhole = (v) => (Math.abs(v) <= 0x7fffffff ? tInt(v) : tLong(Math.trunc(v)));

const entityTableCache = new Map();
/** The game tags, aliases and engine tags that apply to one kind of entity. */
function entityTables(et, mob) {
  const key = `${et}:${mob}`;
  let hit = entityTableCache.get(key);
  if (hit) return hit;
  const applies = (scope) => scope.split(' ').some((w) => w === '*' || w === et
    || (et === 'mob' && (w === mob || (ENTITY_FIELDS.groups[w] || []).includes(mob))));
  const aliases = {};
  for (const [field, alias, scope, onImport] of ENTITY_FIELDS.aliases) {
    if (applies(scope)) (aliases[field] ||= []).push([alias, onImport]);
  }
  // `charged` of a wither skull is an alias, not the creeper field of that name.
  const taken = new Set(Object.values(aliases).flat().map(([a]) => a));
  if (et === 'mob') taken.add('item').add('inventory');
  hit = {
    rows: ENTITY_FIELDS.game_tags.filter((r) => applies(r[1])),
    aliases,
    tags: Object.entries(ENGINE_TAGS).filter(([f]) => !taken.has(f)),
  };
  entityTableCache.set(key, hit);
  return hit;
}

const MINECART_TYPES = new Set(['minecart', 'hopper_minecart', 'chest_minecart', 'tnt_minecart', 'furnace_minecart']);

/** [entity type, mob kind or ''] of an engine entity, whichever of the accepted spellings it uses. */
function entityKind(ent) {
  let et = shortId(ent.type || ent.kind);
  if (et === 'projectile') et = shortId(ent.projectile || 'snowball');
  if (et === 'mob') return ['mob', shortId(ent.mob || 'sheep')];
  if (et === 'minecart' && MINECART_TYPES.has(`${ent.variant}_minecart`)) et = `${ent.variant}_minecart`;
  else if (et === 'tnt') et = 'primed_tnt';
  else if (et === 'fireball') et = 'large_fireball';
  else if (et === 'boat' && (ent.inventory || ent.items?.length)) et = 'chest_boat';
  return [et, ''];
}

/** Stacks of `ent[field]` by slot; the `items` shorthand of carts and boats fills in over them. */
function containerSlots(ent, field = 'inventory') {
  const inv = ent[field];
  const bySlot = new Map();
  for (const group of [Array.isArray(inv) ? inv : inv?.slots, field === 'inventory' ? ent.items : null]) {
    if (!Array.isArray(group)) continue;
    group.forEach((st, i) => {
      if (st?.item) bySlot.set(Number(st.slot ?? i), { ...st, slot: Number(st.slot ?? i) });
    });
  }
  return [...bySlot.values()].sort((a, b) => a.slot - b.slot);
}

/** One spelling for each value of a field, so that two entities can be compared. NaN or undefined when malformed. */
function comparableField(ent, field, raw, et) {
  const type = FIELD_TYPE[field];
  const list = (v) => (Array.isArray(v) ? v : []);
  switch (type) {
    case 'int':
    case 'bool': {
      if (typeof raw === 'string') raw = FIELD_NAMES[field]?.[shortId(raw) === 'grey' ? 'gray' : shortId(raw)] ?? (raw.trim() === '' ? NaN : Number(raw));
      if (type === 'bool') return Number(raw) ? 1 : 0;
      return raw === true && field === 'on_fire' ? 100 : Math.trunc(Number(raw));
    }
    case 'float': case 'height': return Number(raw);
    case 'entity': return Math.trunc(Number(raw));
    case 'string': {
      const s = typeof raw === 'object' ? (raw.item || raw.id || raw.effect || '') : raw;
      return VERBATIM_STRINGS.has(field) ? String(s) : shortId(s);
    }
    case 'block_pos': return list(raw).slice(0, 3).map((v) => Math.floor(Number(v)));
    case 'block_pos_list': return list(raw).map((p) => list(p).slice(0, 3).map((v) => Math.floor(Number(v))));
    case 'point': case 'floats': case 'entity_list': return list(raw).map(Number);
    case 'stack': {
      const st = Array.isArray(raw) ? raw[0] : raw;
      return st?.item ? [shortId(st.item), Number(st.count ?? 1)] : undefined;
    }
    default: {
      const slots = containerSlots(ent, field).map((st) => {
        const item = shortId(st.item);
        return [st.slot, item, Number(st.count ?? 1), Number(st.max_stack || maxStackForItem(item))];
      });
      const size = CONTAINER_SLOTS[field] || CONTAINER_SLOTS[et] || 27;
      const out = [Number(raw?.size || size), Number(raw?.locked_slots || 0), raw?.is_shulker ? 1 : 0, slots];
      return out[0] === size && !out[1] && !out[2] && !slots.length ? undefined : out;
    }
  }
}

/** Comparable value of an engine field, or null when it is absent, at its default or malformed. */
function fieldValue(ent, field, et, mob) {
  let raw = ent[field];
  if (!isSet(raw)) {
    for (const [alias] of entityTables(et, mob).aliases[field] || []) if (!isSet(raw)) raw = ent[alias];
    if (!isSet(raw) && field === 'inventory') raw = ent.items;
  }
  if (!isSet(raw)) return null;
  const val = comparableField(ent, field, raw, et);
  if (val === undefined || Number.isNaN(val) || val === FIELD_DEFAULTS[field]) return null;
  if (Array.isArray(val) && (!val.length || (FIELD_TYPE[field] === 'floats' && !val.some(Boolean)))) return null;
  return val;
}

function sameValue(a, b) {
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) <= 1e-6 * Math.max(Math.abs(a), Math.abs(b), 1e-3);
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => sameValue(x, b[i]));
  return a === b;
}

/** Tag for a comparable value; positions are written relative to `off`. null stands for the default. */
function engineTag(field, val, off) {
  const type = FIELD_TYPE[field];
  if (val === null) {
    if (type === 'string') return tStr('');
    if (!['bool', 'int', 'float', 'height'].includes(type)) return tByte(0);
    val = FIELD_DEFAULTS[field] ?? 0;
  }
  switch (type) {
    case 'bool': return tByte(val);
    case 'int': case 'entity': return tWhole(val);
    case 'float': return tDouble(val);
    case 'string': return tStr(val);
    case 'height': return tDouble(val - off[1]);
    case 'block_pos': return tIntArr(val.map((v, i) => v - off[i]));
    case 'block_pos_list': return tIntArr(val.flatMap((p) => p.map((v, i) => v - off[i])));
    case 'point': return tList(TAG_DOUBLE, val.map((v, i) => v - off[i]));
    case 'floats': return tList(TAG_DOUBLE, val);
    case 'entity_list': return tIntArr(val);
    case 'stack': return { item: tStr(val[0]), count: tInt(val[1]) };
    default: return {
      size: tInt(val[0]),
      locked_slots: tInt(val[1]),
      is_shulker: tByte(val[2]),
      slots: tList(TAG_COMPOUND, val[3].map(([slot, item, count, max]) => ({ slot: tInt(slot), item: tStr(item), count: tInt(count), max_stack: tInt(max) }))),
    };
  }
}

/** Inverse of engineTag, in the form the engine reads. null when the tag holds the default. */
function fieldFromTag(field, raw, off) {
  const type = FIELD_TYPE[field];
  if (typeof raw === 'boolean' || typeof raw === 'bigint') raw = Number(raw);
  const list = (v) => Array.from(v, Number);
  if (raw === FIELD_DEFAULTS[field] || (!['bool', 'int', 'float', 'height', 'entity'].includes(type) && !raw)) return null;
  switch (type) {
    case 'bool': return !!raw;
    case 'int': case 'entity': return typeof raw === 'string' ? FIELD_NAMES[field]?.[shortId(raw)] ?? Number(raw) : Math.trunc(Number(raw));
    case 'float': return Number(raw);
    case 'string': return VERBATIM_STRINGS.has(field) ? String(raw) : shortId(raw);
    case 'height': return Number(raw) + off[1];
    case 'block_pos': case 'point': return list(raw).map((v, i) => v + off[i]);
    case 'block_pos_list': {
      const flat = list(raw);
      return Array.from({ length: Math.floor(flat.length / 3) }, (_, i) => off.map((o, k) => flat[3 * i + k] + o));
    }
    case 'floats': case 'entity_list': return list(raw);
    case 'stack': return { item: String(raw.item), count: Number(raw.count) };
    default: return {
      size: Number(raw.size),
      ...(Number(raw.locked_slots || 0) ? { locked_slots: Number(raw.locked_slots) } : {}),
      ...(Number(raw.is_shulker || 0) ? { is_shulker: true } : {}),
      slots: (raw.slots || []).map((s) => ({ slot: Number(s.slot), item: String(s.item), count: Number(s.count), max_stack: Number(s.max_stack) })),
    };
  }
}

/** Sets an engine field and the keys that repeat it; null removes them. */
function setEntityField(ent, field, val, et, mob) {
  const aliases = entityTables(et, mob).aliases[field] || [];
  if (val === null) {
    for (const k of [field, ...aliases.map(([a]) => a)]) delete ent[k];
    return;
  }
  if (field === 'inventory') {
    // Keep what the engine does not model, such as the contents of a stored shulker box.
    const known = new Map(containerSlots(ent).map((s) => [`${s.slot}:${s.item}`, s]));
    val.slots = val.slots.map((s) => ({ ...known.get(`${s.slot}:${s.item}`), ...s }));
    delete ent.items;
  }
  ent[field] = val;
  for (const [alias, onImport] of aliases) {
    if ((!onImport && !isSet(ent[alias])) || (ent[alias] && typeof ent[alias] === 'object')) continue;
    const byName = ['variant', 'oxidation', 'color', 'mooshroom_type'].includes(alias) ? FIELD_NAMES[field] : null;
    ent[alias] = byName ? Object.keys(byName).find((n) => byName[n] === Number(val)) ?? String(val) : val;
  }
}

/** New values for every position an entity stores in its fields (its own `pos` and riders excluded). */
export function mapEntityPositions(ent, onBlock, onPoint) {
  const out = {};
  for (const [field, type] of Object.entries(FIELD_TYPE)) {
    const raw = ent[field];
    if (!isSet(raw)) continue;
    if (type === 'height') out[field] = onPoint([0, Number(raw), 0])[1];
    else if (!Array.isArray(raw)) continue;
    else if (type === 'block_pos' && raw.length >= 3) out[field] = onBlock(raw);
    else if (type === 'point' && raw.length >= 3) out[field] = onPoint(raw);
    else if (type === 'block_pos_list') out[field] = raw.map(onBlock);
  }
  return out;
}

function shiftEntityPos(e, dx, dy, dz) {
  const shift = (p) => [p[0] + dx, p[1] + dy, p[2] + dz];
  const out = { ...e, ...mapEntityPositions(e, shift, shift), pos: shift(e.pos) };
  if (Array.isArray(e.passengers) && e.passengers.length) {
    out.passengers = e.passengers.map((p) => shiftEntityPos(p, dx, dy, dz));
  }
  return out;
}

const tGlobalPos = (p, off) => ({ dimension: tStr('minecraft:overworld'), pos: tIntArr(p.map((v, i) => v - off[i])) });

function writeGameTags(data, ent, et, mob, off) {
  const memories = {};
  for (const [field, , tag, ntype, a, b, lo, hi, condition] of entityTables(et, mob).rows) {
    let val = fieldValue(ent, field, et, mob);
    if (condition) {
      const negated = condition.startsWith('!');
      if ((fieldValue(ent, condition.replace('!', ''), et, mob) === null) !== negated) continue;
      if (!negated) val ??= 0;
    }
    if (val === null) continue;
    let out;
    if (ntype === 'pos') out = tag[0] === '@' ? tGlobalPos(val, off) : tIntArr(val.map((v, i) => v - off[i]));
    else if (ntype === 'pos list') out = tList(TAG_COMPOUND, val.map((p) => tGlobalPos(p, off)));
    else if (ntype === 'float') out = tFloat(a * val + b);
    else {
      const num = Math.trunc(Math.min(Math.max(a * val + b, lo ?? 0), hi ?? Infinity, TAG_LIMITS[ntype] ?? Infinity));
      out = ({ byte: tByte, short: tShort, int: tInt }[ntype] || tLong)(num);
    }
    if (tag[0] !== '@') data[tag] = out;
    else if (ntype.endsWith('ttl')) memories[`minecraft:${tag.slice(1)}`] = { value: ntype === 'true ttl' ? tByte(1) : {}, ttl: out };
    else memories[`minecraft:${tag.slice(1)}`] = { value: ntype === 'unit' ? {} : out };
  }
  if (Object.keys(memories).length) data.Brain = { memories };
}

function readGameTags(nbt, ent, et, mob, off) {
  const memories = nbt.Brain?.memories || {};
  const place = (p) => Array.from(p).slice(0, 3).map((v, i) => Number(v) + off[i]);
  for (const [field, , tag, ntype, a, b, lo, hi, condition] of entityTables(et, mob).rows) {
    let raw = nbt[tag];
    if (tag[0] === '@') {
      const memory = memories[`minecraft:${tag.slice(1)}`] ?? memories[tag.slice(1)];
      raw = ntype.endsWith('ttl') ? memory?.ttl : memory?.value ?? memory;
      if (ntype === 'unit' && memory) raw = 1;
    }
    if (!isSet(raw)) continue;
    if (ntype === 'pos') {
      const p = raw.pos ?? raw;
      if (p.length >= 3) setEntityField(ent, field, place(p), et, mob);
      continue;
    }
    if (ntype === 'pos list') {
      const spots = Array.isArray(raw) ? raw.filter((p) => p?.pos?.length >= 3).map((p) => place(p.pos)) : [];
      if (spots.length) setEntityField(ent, field, spots, et, mob);
      continue;
    }
    const num = Number(raw);
    if (!(num >= (lo ?? 0)) || (isSet(hi) && num > hi)) continue;
    const val = ntype === 'float' ? (num - b) / a : Math.floor((num - b) / a);
    if (condition && !condition.startsWith('!')) ent[condition] = true;
    if (val !== (FIELD_DEFAULTS[field] ?? null)) setEntityField(ent, field, FIELD_TYPE[field] === 'bool' ? !!val : val, et, mob);
  }
}

/** Status effects by id, from the `*_ticks` fields and from an explicit `active_effects` array. */
function entityEffects(ent) {
  const effects = new Map();
  for (const ef of Array.isArray(ent.active_effects) ? ent.active_effects : []) {
    const id = shortId(typeof ef === 'string' ? ef : ef?.id || ef?.effect || ef?.name);
    if (id) {
      effects.set(ENTITY_FIELDS.potions[id] || id, {
        amp: Math.max(0, Number(ef.amplifier ?? 0)),
        ticks: Math.max(1, Math.round(Number(ef.duration ?? ef.ticks ?? 200))),
      });
    }
  }
  return effects;
}

function writeEffects(data, ent) {
  const effects = entityEffects(ent);
  const named = fieldValue(ent, 'potion_effect', 'mob', '');
  if (named) effects.set(ENTITY_FIELDS.potions[named] || named, { amp: 0, ticks: 600 });
  for (const [id, ticksField, ampField] of ENTITY_FIELDS.effects) {
    const ticks = Math.round(Number(ent[ticksField] || 0));
    if (ticks > 0 && id) effects.set(id, { amp: Number((ampField && ent[ampField]) ?? effects.get(id)?.amp ?? 0) || 0, ticks });
  }
  if (effects.size) {
    data.active_effects = tList(TAG_COMPOUND, [...effects].map(([id, { amp, ticks }]) => ({
      id: tStr(withNs(id)), amplifier: tByte(Math.min(127, amp)), duration: tInt(ticks), show_particles: tByte(1),
    })));
  }
}

function readEffects(nbt, ent, bedrock) {
  const raw = [nbt.active_effects, nbt.ActiveEffects].find(Array.isArray) || [];
  const list = [];
  for (const ef of raw) {
    const rawId = ef?.id ?? ef?.Id ?? ef?.effect;
    if (!isSet(rawId) || rawId === '') continue;
    const numeric = typeof rawId === 'number';
    const row = numeric ? (bedrock ? EFFECT_BY_BEDROCK_ID : EFFECT_BY_LEGACY_JAVA_ID).get(rawId) : EFFECT_BY_ID.get(shortId(rawId));
    const duration = Number(ef.duration ?? ef.Duration ?? 200);
    const amplifier = Number(ef.amplifier ?? ef.Amplifier ?? 0);
    const id = numeric ? row?.[0] : shortId(rawId);
    if (id) list.push({ id, duration, amplifier });
    if (!row) {
      if (id && !ent.potion_effect) ent.potion_effect = POTION_BY_EFFECT[id] || id;
    } else if (duration !== 0) {
      // An endless effect is saved as -1; the engine counts in 16 bits.
      ent[row[1]] = duration > 0 && duration < 0xffff ? duration : 0xffff;
      if (row[2] && amplifier > 0) ent[row[2]] = amplifier;
    }
  }
  if (list.length) ent.active_effects = list;
}

/** Fields the game has no tag for. They come last because they also correct what a game tag cannot hold. */
function readEngineTags(nbt, ent, et, mob, off) {
  for (const [field, tag] of entityTables(et, mob).tags) {
    const raw = nbt[tag] ?? (tag.startsWith('RSEngine') ? undefined : nbt[field]);
    if (!isSet(raw)) continue;
    const val = fieldFromTag(field, raw, off);
    if (!Number.isNaN(val)) setEntityField(ent, field, val, et, mob);
  }
}

/** What reading back a written tag yields. */
function plainNbt(v) {
  if (v === null || typeof v !== 'object') return v;
  if (v.__nbtType === undefined) {
    return Array.isArray(v) ? v.map(plainNbt) : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, plainNbt(x)]));
  }
  if (v.__nbtType === TAG_LIST) return v.value.items.map(plainNbt);
  return v.__nbtType === TAG_FLOAT ? Math.fround(v.value) : v.value;
}

/** Adds a tag of our own, which the game ignores, for each field that the tags written so far do not give back. */
function writeEngineTags(data, ent, et, mob, off, idTags) {
  const back = extractEntityFromNbt({ ...plainNbt(data), ...idTags, Pos: [0, 0, 0] }, ...off) || {};
  const { aliases, tags } = entityTables(et, mob);
  const mentions = (e, field) => isSet(e[field]) || (aliases[field] || []).some(([a]) => isSet(e[a])) || (field === 'inventory' && isSet(e.items));
  for (const [field, tag] of tags) {
    if (!mentions(ent, field) && (KIND_FIELDS.has(field) || !mentions(back, field))) continue;
    const want = fieldValue(ent, field, et, mob);
    if (!sameValue(want, fieldValue(back, field, et, mob))) data[tag] = engineTag(field, want, off);
  }
}

// --- Bedrock spellings ---
const BEDROCK_ENTITY_IDS = {
  end_crystal: 'ender_crystal', wind_charge: 'wind_charge_projectile', trident: 'thrown_trident', firework_rocket: 'fireworks_rocket',
  fishing_bobber: 'fishing_hook', experience_bottle: 'xp_bottle', experience_orb: 'xp_orb', spectral_arrow: 'arrow',
};
const ENTITY_ID_FROM_BEDROCK = {
  ...Object.fromEntries(Object.entries(BEDROCK_ENTITY_IDS).filter(([k]) => k !== 'spectral_arrow').map(([k, v]) => [v, k])),
  villager_v2: 'villager', zombie_villager_v2: 'zombie_villager',
};
// Bedrock boat `Variant`, in order.
const BEDROCK_BOAT_WOODS = ['oak', 'spruce', 'birch', 'jungle', 'acacia', 'dark_oak', 'mangrove', 'bamboo', 'cherry', 'pale_oak'];
const BEDROCK_ATTRIBUTE_IDS = { max_health: 'health', jump_strength: 'horse.jump_strength', movement_speed: 'movement' };
const CAT_VARIANTS = ['tabby', 'black', 'red', 'siamese', 'british_shorthair', 'calico', 'persian', 'ragdoll', 'white', 'jellie', 'all_black'];

/** Bedrock item stack from a Java one, both as tags to write. */
function toBedrockItem(it) {
  if (!it?.id) return { Name: tStr(''), Count: tByte(0), Damage: tShort(0) };
  const c = it.components || {};
  const tag = {};
  const damage = c['minecraft:damage']?.value || 0;
  if (c['minecraft:damage']) tag.Damage = tInt(damage);
  if (c['minecraft:max_damage']) tag.MaxDamage = c['minecraft:max_damage'];
  if (c['minecraft:potion_contents']) tag.Potion = c['minecraft:potion_contents'].potion;
  if (c['minecraft:fireworks']) tag.Fireworks = { Flight: c['minecraft:fireworks'].flight_duration };
  const frost = c['minecraft:enchantments']?.levels?.['minecraft:frost_walker'];
  if (frost) tag.ench = tList(TAG_COMPOUND, [{ id: tShort(25), lvl: tShort(frost.value) }]);
  if (c['minecraft:container']) {
    tag.Items = tList(TAG_COMPOUND, c['minecraft:container'].value.items.map((e) => ({ ...toBedrockItem(e.item), Slot: tByte(e.slot.value) })));
  }
  return {
    Name: it.id,
    Count: tByte(Math.min(127, it.count?.value ?? 1)),
    Damage: tShort(Math.min(0x7fff, damage)),
    WasPickedUp: tByte(0),
    ...(it.Slot ? { Slot: it.Slot } : {}),
    ...(Object.keys(tag).length ? { tag } : {}),
  };
}

/** Java item stack from a Bedrock one, both as read. Java ones pass through. */
function fromBedrockItem(it) {
  if (!it || typeof it !== 'object' || it.id || it.Name === undefined) return it;
  if (!it.Name) return {};
  const t = it.tag || {};
  const components = {};
  const damage = t.Damage ?? (it.Damage || undefined);
  if (damage !== undefined) components['minecraft:damage'] = damage;
  if (t.MaxDamage !== undefined) components['minecraft:max_damage'] = t.MaxDamage;
  if (t.Potion) components['minecraft:potion_contents'] = { potion: t.Potion };
  if (t.Fireworks?.Flight !== undefined) components['minecraft:fireworks'] = { flight_duration: t.Fireworks.Flight };
  const frost = Array.isArray(t.ench) && t.ench.find((e) => Number(e?.id) === 25);
  if (frost) components['minecraft:enchantments'] = { levels: { 'minecraft:frost_walker': frost.lvl } };
  if (Array.isArray(t.Items) && t.Items.length) components['minecraft:container'] = t.Items.map((s, i) => ({ slot: s.Slot ?? i, item: fromBedrockItem(s) }));
  if (t.display?.Name) components['minecraft:custom_name'] = t.display.Name;
  return { id: it.Name, count: it.Count ?? 1, ...(it.Slot !== undefined ? { Slot: it.Slot } : {}), components };
}

/** Rewrites the tags of one entity (not its riders) that Bedrock spells differently. Returns its Bedrock id. */
function toBedrockEntityTags(ent, et, mob, javaId, data) {
  const items = (v) => v.value.items.map(toBedrockItem);
  const move = (from, to, fn = (v) => v) => {
    if (data[from] === undefined) return;
    const v = fn(data[from]);
    delete data[from];
    data[to] = v;
  };
  if (data.CustomName) data.CustomName = tStr(String(ent.custom_name));
  move('PersistenceRequired', 'Persistent');
  move('Items', 'ChestItems', (v) => tList(TAG_COMPOUND, items(v)));
  move('Inventory', 'Inventory', (v) => tList(TAG_COMPOUND, items(v)));
  move('ArmorItems', 'Armor', (v) => tList(TAG_COMPOUND, items(v).reverse()));
  if (data.HandItems) {
    const [main, off] = items(data.HandItems);
    delete data.HandItems;
    if (main?.Name.value) data.Mainhand = tList(TAG_COMPOUND, [main]);
    if (off?.Name.value) data.Offhand = tList(TAG_COMPOUND, [off]);
  }
  move('Item', 'Item', toBedrockItem);
  move('FireworksItem', 'Item', toBedrockItem);
  if (et === 'arrow') move('item', 'item', toBedrockItem);
  else delete data.item;
  move('body_armor_item', 'body_armor_item', toBedrockItem);
  if (data.active_effects) {
    const numbered = data.active_effects.value.items
      .map((e) => [EFFECT_BY_ID.get(shortId(e.id.value))?.[3], e]).filter(([n]) => n);
    const poison = Math.round(Number(ent.fatal_poison_ticks || 0));
    if (poison > 0) numbered.push([25, { amplifier: tByte(0), duration: tInt(poison) }]);
    delete data.active_effects;
    if (numbered.length) {
      data.ActiveEffects = tList(TAG_COMPOUND, numbered.map(([n, e]) => ({
        Id: tByte(n), Amplifier: e.amplifier, Duration: e.duration, Ambient: tByte(0), ShowParticles: tByte(1),
      })));
    }
  }
  if (data.attributes) {
    const attrs = data.attributes.value.items.map((a) => {
      const name = shortId(a.id.value);
      const now = name === 'max_health' && isSet(ent.health) ? ent.health : a.base.value;
      return { Name: tStr(`minecraft:${BEDROCK_ATTRIBUTE_IDS[name]}`), Base: tFloat(a.base.value), Current: tFloat(now), Max: tFloat(a.base.value) };
    });
    delete data.attributes;
    data.Attributes = tList(TAG_COMPOUND, attrs);
  }
  if (EQUID_MOBS.has(mob)) {
    move('Tame', 'IsTamed');
    move('SaddleItem', 'Saddled', () => tByte(1));
    move('ChestedHorse', 'Chested');
    if (mob === 'horse' && data.Variant) {
      data.MarkVariant = tInt((data.Variant.value >> 8) & 0xff);
      data.Variant = tInt(data.Variant.value & 0xff);
    }
  } else if (mob === 'creeper' && data.powered) data.IsPowered = tByte(1);
  else if (mob === 'copper_golem') move('weather_state', 'oxidation');
  else if (mob === 'slime' || mob === 'magma_cube') move('Size', 'Size', (v) => tInt(v.value + 1));
  else if (mob === 'mooshroom' && data.Type) data.Variant = tInt(data.Type.value === 'brown' ? 1 : 0);
  else if (mob === 'fox' && data.Type) data.Variant = tInt(data.Type.value === 'snow' ? 1 : 0);
  else if (mob === 'cat' && CAT_VARIANTS.includes(shortId(data.variant?.value))) data.Variant = tInt(CAT_VARIANTS.indexOf(shortId(data.variant.value)));
  else if (mob === 'frog' && data.variant) data.Variant = tInt(FIELD_NAMES.frog_variant[shortId(data.variant.value)] ?? 0);
  else if (mob === 'parrot' && ent.parrot_tamed) data.IsTamed = tByte(1);
  if (et === 'primed_tnt') move('fuse', 'Fuse', (v) => tByte(Math.min(127, v.value)));
  else if (et === 'tnt_minecart') move('fuse', 'TNTFuse');
  else if (et === 'xp_orb') data['experience value'] = tInt(Number(ent.value ?? 5));
  else if (et === 'falling_block') move('BlockState', 'FallingBlock', (v) => ({ name: v.Name, states: {}, version: tInt(BEDROCK_BLOCK_VERSION) }));
  else if (et === 'splash_potion' || et === 'lingering_potion') {
    data.Potion = data.Item.tag.Potion;
    return et;
  } else if (et === 'boat' || et === 'chest_boat') {
    const wood = BEDROCK_BOAT_WOODS.indexOf(shortId(ent.wood || 'oak'));
    if (wood >= 0) data.Variant = tInt(wood);
    return et;
  } else if (et === 'wither_skull' && data.dangerous) return 'wither_skull_dangerous';
  return BEDROCK_ENTITY_IDS[javaId] || javaId;
}

/** Java view of a Bedrock entity as read. Tags that are already in the Java form stay as they are. */
function fromBedrockEntityTags(nbt, id) {
  const out = { ...nbt };
  const list = (v) => (Array.isArray(v) ? v.map(fromBedrockItem) : undefined);
  if (Array.isArray(nbt.Armor) && !nbt.ArmorItems) out.ArmorItems = list(nbt.Armor).slice(0, 4).reverse();
  if ((nbt.Mainhand || nbt.Offhand) && !nbt.HandItems) out.HandItems = [nbt.Mainhand, nbt.Offhand].map((v) => fromBedrockItem(Array.isArray(v) ? v[0] : v) || {});
  if (nbt.ChestItems && !nbt.Items) out.Items = list(nbt.ChestItems);
  if (nbt.Inventory) out.Inventory = list(nbt.Inventory);
  if (nbt.Item) out.Item = fromBedrockItem(nbt.Item);
  if (nbt.item) out.item = fromBedrockItem(nbt.item);
  if (nbt.body_armor_item) out.body_armor_item = fromBedrockItem(nbt.body_armor_item);
  if (nbt.FallingBlock && !nbt.BlockState) out.BlockState = { Name: nbt.FallingBlock.name ?? nbt.FallingBlock.Name };
  if (nbt['experience value'] !== undefined) out.Value = nbt['experience value'];
  if (Number(nbt.Persistent || 0)) out.PersistenceRequired = 1;
  if (Number(nbt.IsPowered || 0)) out.powered = 1;
  if (nbt.Size !== undefined && (id === 'slime' || id === 'magma_cube')) out.Size = Number(nbt.Size) - 1;
  return out;
}

/** Tags the entities that others refer to, and drops references to entities that are not in the list. */
function markReferences(list, byId) {
  const targets = new Map();
  const out = list.map((e) => {
    const fixed = {};
    for (const f of ENTITY_REF_FIELDS) {
      if (!isSet(e[f])) continue;
      const found = [e[f]].flat().map((r) => byId.get(Number(r))).filter(isSet);
      found.forEach((t) => targets.set(t, 0));
      fixed[f] = Array.isArray(e[f]) ? found : found[0];
    }
    return Object.keys(fixed).length ? { ...e, ...fixed } : e;
  });
  // Entity NBT has no engine ids, so a file carries its own numbers: the ids where those fit an NBT int.
  const fits = (id) => id > 0 && id <= 0x7fffffff;
  const taken = new Set([...byId.keys()].filter(fits));
  let spare = 1;
  for (const [id, idx] of byId) {
    if (!targets.has(idx)) continue;
    while (!fits(id) && taken.has(spare)) spare++;
    targets.set(idx, fits(id) ? id : spare++);
  }
  return out.map((e, idx) => {
    const refs = ENTITY_REF_FIELDS.filter((f) => f in e && e !== list[idx]);
    if (!refs.length && !targets.has(idx)) return e;
    const copy = { ...e };
    for (const f of refs) {
      if (!isSet(copy[f]) || copy[f].length === 0) delete copy[f];
      else copy[f] = Array.isArray(copy[f]) ? copy[f].map((t) => targets.get(t)) : targets.get(copy[f]);
    }
    if (targets.has(idx)) copy.engine_ref_id = targets.get(idx);
    return copy;
  });
}

/** Entities to write: riders linked by id nested under what they ride, other references marked. */
function exportableEntities(circuit) {
  const given = (circuit?.entities || []).filter((e) => e && typeof e === 'object');
  // Without an `id` the engine numbers entities from 1 in list order.
  const byId = new Map();
  given.forEach((e, i) => {
    const id = Number(e.id ?? i + 1);
    if (!byId.has(id)) byId.set(id, i);
  });
  const list = markReferences(given, byId);
  const vehicleOf = new Map();
  const ridersOf = new Map();
  const seat = (rider, vehicle) => {
    if (rider === undefined || vehicle === undefined || vehicleOf.has(rider)) return;
    for (let up = vehicle; up !== undefined; up = vehicleOf.get(up)) if (up === rider) return;
    vehicleOf.set(rider, vehicle);
    ridersOf.set(vehicle, [...(ridersOf.get(vehicle) || []), rider]);
  };
  const ref = (v) => (isSet(v) ? byId.get(Number(v)) : undefined);
  list.forEach((e, i) => [e.passenger, e.passenger2].forEach((id) => seat(ref(id), i)));
  // A rider that names its vehicle while the vehicle does not name it.
  list.forEach((e, i) => { if ((ridersOf.get(ref(e.vehicle))?.length || 0) < 2) seat(i, ref(e.vehicle)); });
  const build = (i) => (ridersOf.has(i)
    ? { ...list[i], linked_riders: true, passengers: [...(list[i].passengers || []), ...ridersOf.get(i).map(build)] }
    : list[i]);
  return list.map((_, i) => i).filter((i) => !vehicleOf.has(i)).map(build);
}

/**
 * The engine links entities by id, so nested passengers become entities of their own, and references point at
 * the new ids or are dropped when their entity did not come along.
 */
function linkPassengersById(circuit) {
  const list = circuit?.entities;
  if (!Array.isArray(list)) return circuit;
  const linked = list.some((e) => e?.passengers?.length || isSet(e?.engine_ref_id));
  if (!linked && !list.some((e) => ENTITY_REF_FIELDS.some((f) => isSet(e?.[f])))) return circuit;
  let nextId = Math.max(0, ...list.map((e) => Number(e.id) || 0)) + 1;
  const out = [];
  const add = (e, vehicle) => {
    const { passengers, ...ent } = e;
    if (linked) ent.id ??= nextId++;
    if (isSet(vehicle)) ent.vehicle = vehicle;
    out.push(ent);
    (passengers || []).slice(0, 2).forEach((p, i) => { ent[i ? 'passenger2' : 'passenger'] = add(p, ent.id); });
    if (passengers?.length > 2) ent.passengers = passengers.slice(2);
    return ent.id;
  };
  list.forEach((e) => add(e));
  const byMark = new Map();
  for (const e of out) if (isSet(e.engine_ref_id)) byMark.set(e.engine_ref_id, [...(byMark.get(e.engine_ref_id) || []), e]);
  const dist = (a, b) => Math.hypot(...a.pos.map((v, i) => v - b.pos[i]));
  // A build pasted twice carries each mark twice: the nearest one is its own.
  const resolve = (mark, e) => byMark.get(Number(mark))?.reduce((a, b) => (dist(b, e) < dist(a, e) ? b : a)).id;
  for (const e of out) {
    for (const f of ENTITY_REF_FIELDS) {
      if (!isSet(e[f])) continue;
      const ids = [e[f]].flat().map((m) => resolve(m, e)).filter(isSet);
      if (!ids.length) delete e[f];
      else e[f] = Array.isArray(e[f]) ? ids : ids[0];
    }
  }
  for (const e of out) delete e.engine_ref_id;
  return { ...circuit, entities: out };
}

/** Entities of two circuits in one list, keeping id links inside each. */
function joinEntities(base, added) {
  const linkFields = ['passenger', 'passenger2', 'vehicle', ...ENTITY_REF_FIELDS];
  if (![...base, ...added].some((e) => ['id', ...linkFields].some((f) => isSet(e?.[f])))) return [...base, ...added];
  const out = base.map((e, i) => ({ ...e, id: Number(e.id ?? i + 1) }));
  const top = Math.max(0, ...out.map((e) => e.id));
  const ids = new Map();
  added.forEach((e, i) => { if (!ids.has(Number(e.id ?? i + 1))) ids.set(Number(e.id ?? i + 1), top + i + 1); });
  added.forEach((e, i) => {
    const copy = { ...e, id: top + i + 1 };
    for (const f of linkFields) {
      if (!isSet(copy[f])) continue;
      const found = [copy[f]].flat().map((r) => ids.get(Number(r))).filter(isSet);
      if (!found.length) delete copy[f];
      else copy[f] = Array.isArray(copy[f]) ? found : found[0];
    }
    out.push(copy);
  });
  return out;
}

// --- Entities ---
const ITEM_FRAME_FACING_BYTE = { down: 0, up: 1, north: 2, south: 3, west: 4, east: 5 };
const ITEM_FRAME_BYTE_TO_FACING = ['down', 'up', 'north', 'south', 'west', 'east'];
const ARMOR_STAND_POSE_KEYS = ['Head', 'Body', 'LeftArm', 'RightArm', 'LeftLeg', 'RightLeg'];
const ARMOR_STAND_FLAGS = [['ShowArms', 'show_arms'], ['NoBasePlate', 'no_base_plate'], ['Small', 'small'], ['Invisible', 'invisible'], ['Marker', 'marker']];
const COMMON_FLAGS = [
  ['CustomNameVisible', 'custom_name_visible'], ['PersistenceRequired', 'persistence_required'], ['NoAI', 'no_ai'], ['Silent', 'silent'],
  ['Invulnerable', 'invulnerable'], ['NoGravity', 'no_gravity'], ['Glowing', 'glowing'],
];
// [tag, field, NBT type] of state that only clouds or shulker bullets have.
const CLOUD_TAGS = [
  ['Radius', 'radius', tFloat], ['RadiusPerTick', 'radius_per_tick', tFloat], ['RadiusOnUse', 'radius_on_use', tFloat],
  ['Duration', 'duration', tInt], ['WaitTime', 'wait_time', tInt], ['ReapplicationDelay', 'reapplication_delay', tInt],
];
const SHULKER_BULLET_TAGS = [['Steps', 'steps', tInt], ['Dir', 'dir', tInt], ['TXD', 'txd', tDouble], ['TYD', 'tyd', tDouble], ['TZD', 'tzd', tDouble]];
const ARMOR_FIELDS = ['boots', 'leggings', 'chestplate', 'helmet'];
const ATTRIBUTE_FIELDS = [['max_health', 'max_health'], ['horse_jump_strength', 'jump_strength'], ['horse_speed', 'movement_speed']];

/** Item tag of a stack given as an object or by name alone; {} for none. */
function itemNbt(st) {
  const stack = typeof st === 'string' ? { item: st } : st;
  if (!stack?.item) return {};
  const { Slot, ...item } = buildItemsNbtList([{ ...stack, count: Math.max(1, Number(stack.count || 1)) }])[0];
  return item;
}

function itemStack(raw) {
  return raw?.id ? { item: stripNs(String(raw.id)), count: Number(raw.count ?? raw.Count ?? 1) } : null;
}

/** Raw item tags [feet, legs, chest, head] and [main hand, off hand], also from the `equipment` of Java 1.21.5+. */
function rawEquipment(nbt) {
  const pick = (list, names) => names.map((n, i) => (Array.isArray(list) && list[i]?.id ? list[i] : nbt.equipment?.[n]));
  return [pick(nbt.ArmorItems, ['feet', 'legs', 'chest', 'head']), pick(nbt.HandItems, ['mainhand', 'offhand'])];
}

function itemEnchantLevel(item, ench) {
  const encs = item?.components?.['minecraft:enchantments'];
  const lv = encs?.levels || encs;
  const v = lv?.[`minecraft:${ench}`] ?? lv?.[ench]
    ?? (item?.tag?.Enchantments || []).find?.((e) => stripNs(String(e?.id || '')) === ench)?.lvl;
  return Number(v || 0);
}

const potionItem = (item, potion) => ({
  id: tStr(`minecraft:${item}`), count: tInt(1), components: { 'minecraft:potion_contents': { potion: tStr(`minecraft:${potion}`) } },
});
const potionOfItem = (it) => {
  const contents = it?.components?.['minecraft:potion_contents'];
  return shortId(contents?.potion ?? (typeof contents === 'string' ? contents : it?.tag?.Potion));
};

/** [number, name] of a variant given either way; the number is null for an unknown name. */
function namedVariant(field, raw) {
  const names = FIELD_NAMES[field];
  const given = shortId(raw) === 'grey' ? 'gray' : shortId(raw);
  if (!/^-?\d+$/.test(given)) return [names[given] ?? null, given];
  const known = Object.values(names);
  const num = known.includes(Number(given)) ? Number(given) : Math.max(0, Math.min(Math.max(...known.filter((v) => v < 99)), Number(given)));
  return [num, Object.keys(names).find((n) => names[n] === num)];
}

/** [boat or chest_boat, wood] of a boat or raft entity id, null for anything else. */
function boatFromId(id) {
  const m = /^(.+_)?(?:boat|raft)$/.exec(id);
  if (!m) return null;
  const wood = (m[1] || '').slice(0, -1);
  return /(^|_)chest$/.test(wood) ? ['chest_boat', wood.replace(/_?chest$/, '')] : ['boat', wood];
}

const cartAxis = (yaw) => {
  const turned = ((Number(yaw) % 180) + 180) % 180;
  return turned >= 45 && turned < 135 ? 'north_south' : 'east_west';
};

/** Armor tags [feet, legs, chest, head]; the leather and gold piece counts fill the slots left empty. */
function armorNbt(ent) {
  const slots = ARMOR_FIELDS.map((f, i) => {
    const given = Array.isArray(ent.armor_items) ? ent.armor_items[i] : null;
    const named = shortId(ent[f]?.item ?? ent[f]);
    return named && shortId(given?.item) !== named ? { item: named } : given?.item ? given : null;
  });
  for (const [field, prefix] of [['leather_armor_pieces', 'leather'], ['gold_armor_pieces', 'golden']]) {
    let missing = Math.min(4, Number(ent[field] || 0)) - slots.filter((s) => s && shortId(s.item).startsWith(`${prefix}_`)).length;
    for (const i of [2, 1, 0, 3]) {
      if (missing > 0 && !slots[i]) {
        slots[i] = { item: `${prefix}_${ARMOR_FIELDS[i]}` };
        missing--;
      }
    }
  }
  if (!slots.some(Boolean)) return null;
  const out = slots.map(itemNbt);
  const frost = Number(ent.frost_walker_level || 0);
  if (frost > 0 && out[0].id) {
    out[0].components = { ...out[0].components, 'minecraft:enchantments': { levels: { 'minecraft:frost_walker': tInt(frost) } } };
  }
  if (out[3].id && isSet(ent.helmet_durability)) {
    const left = Math.max(0, Number(ent.helmet_durability));
    const full = HELMET_MAX_DURABILITY[shortId(slots[3].item)] || 0;
    out[3].components = {
      ...out[3].components,
      'minecraft:damage': tInt(Math.max(0, full - left)),
      ...(left > full ? { 'minecraft:max_damage': tInt(left) } : {}),
    };
  }
  return tList(TAG_COMPOUND, out);
}

/** `trader_offers` as the game's `Offers`. The engine keeps one enchantment level instead of the list. */
function offersNbt(offers) {
  return {
    Recipes: tList(TAG_COMPOUND, offers.map(({ buy, sell, uses, max_uses: max, price_multiplier: multiplier }) => {
      const sold = itemNbt({ item: sell.item, count: sell.count ?? 1 });
      if (sell.enchant_level) sold.components = { 'minecraft:custom_data': { RSEngineEnchantLevel: tInt(sell.enchant_level) } };
      return {
        buy: itemNbt({ item: buy.item, count: buy.count ?? 1 }),
        sell: sold,
        uses: tInt(uses || 0),
        maxUses: tInt(max ?? 1),
        rewardExp: tByte(1),
        xp: tInt(1),
        priceMultiplier: tFloat(multiplier ?? 0.05),
        demand: tInt(0),
        specialPrice: tInt(0),
      };
    })),
  };
}

function offersFromNbt(raw) {
  const stack = (st) => ({ item: stripNs(String(st.id)), count: Number(st.count ?? st.Count ?? 1) });
  return (Array.isArray(raw?.Recipes) ? raw.Recipes : []).filter((r) => r?.buy?.id && r?.sell?.id).map((r) => {
    const sell = stack(r.sell);
    const level = Number(r.sell.components?.['minecraft:custom_data']?.RSEngineEnchantLevel || 0);
    if (level) sell.enchant_level = level;
    return {
      buy: stack(r.buy),
      sell,
      uses: Number(r.uses || 0),
      max_uses: Number(r.maxUses ?? 1),
      price_multiplier: Math.round(Number(r.priceMultiplier ?? 0.05) * 1e4) / 1e4,
    };
  });
}

/** Mob state whose tags need more than the one-to-one rows of ENTITY_FIELDS.game_tags. */
function writeMobNbt(ent, mob, data) {
  const value = (f) => fieldValue(ent, f, 'mob', mob);
  const variant = shortId(ent.variant);
  if (isSet(ent.health)) data.Health = tFloat(ent.health);
  const attrs = ATTRIBUTE_FIELDS.filter(([f]) => isSet(ent[f]) && (f === 'max_health' || EQUID_MOBS.has(mob)));
  if (attrs.length) data.attributes = tList(TAG_COMPOUND, attrs.map(([f, id]) => ({ id: tStr(`minecraft:${id}`), base: tDouble(ent[f]) })));
  const armor = armorNbt(ent);
  if (armor) data.ArmorItems = armor;
  const named = [ent.held_item || ent.allay_held_item || ent.hand_item, ent.offhand_item || ent.off_hand || ent.offhand];
  const hands = named.map((st, i) => {
    const given = Array.isArray(ent.hand_items) ? ent.hand_items[i] : null;
    return st && shortId(given?.item) !== shortId(st.item ?? st) ? itemNbt(st) : itemNbt(given);
  });
  if (hands.some((h) => h.id)) data.HandItems = tList(TAG_COMPOUND, hands);
  const carried = mob === 'allay' ? value('allay_carrying') : null;
  const items = PACK_MOBS.has(mob) ? [] : containerSlots(ent);
  if (carried) data.Inventory = tList(TAG_COMPOUND, buildItemsNbtList([{ ...items[0], item: carried[0], count: carried[1] }]));
  else if (items.length) data.Inventory = tList(TAG_COMPOUND, buildItemsNbtList(items));
  writeEffects(data, ent);
  if (value('air_lost') !== null && mob !== 'axolotl') data.Air = tShort(Math.max(-20, 300 - value('air_lost')));
  if (isSet(ent.crackiness) && ent.crackiness !== '') data.crackiness = typeof ent.crackiness === 'number' ? tInt(ent.crackiness) : tStr(ent.crackiness);
  if (isSet(ent.variant_type)) data.Type = typeof ent.variant_type === 'number' ? tInt(ent.variant_type) : tStr(ent.variant_type);
  const color = mob === 'sheep' ? ent.sheep_color ?? ent.color : ent.color;
  if (isSet(color)) data.Color = tByte(DYE_NAME_TO_INT[normalizeDyeColorName(color)]);

  if (EQUID_MOBS.has(mob)) {
    data.Tame = tByte(ent.tamed ? 1 : 0);
    if (ent.saddled) data.SaddleItem = itemNbt('saddle');
  }
  switch (mob) {
    case 'creeper':
      if (value('charged')) data.powered = tByte(1);
      if (isSet(ent.fuse)) data.Fuse = tShort(Math.min(0x7fff, Number(ent.fuse)));
      if (isSet(ent.explosion_radius)) data.ExplosionRadius = tByte(Number(ent.explosion_radius));
      if (ent.creeper_ignited) data.ignited = tByte(1);
      break;
    case 'snow_golem':
      if (isSet(ent.sheared)) data.Pumpkin = tByte(ent.sheared ? 0 : 1);
      break;
    case 'goat':
      data.HasLeftHorn = tByte(value('goat_left_horn') === null ? 1 : 0);
      data.HasRightHorn = tByte(value('goat_right_horn') === null ? 1 : 0);
      if (value('goat_screaming')) data.IsScreamingGoat = tByte(1);
      break;
    case 'pufferfish':
      if (isSet(ent.puffer_state ?? ent.puff_state)) data.PuffState = tInt(Math.min(2, value('puffer_state') || 0));
      break;
    case 'mooshroom': {
      const kind = value('mooshroom_brown') ? 'brown' : variant || shortId(ent.mooshroom_type);
      if (kind || isSet(ent.mooshroom_brown)) data.Type = tStr(kind || 'red');
      break;
    }
    case 'villager':
    case 'zombie_villager': {
      const given = ent.villager_data || {};
      const profession = value('villager_profession') || shortId(given.profession);
      const kind = shortId(ent.villager_type || given.type);
      const level = ent.villager_level ?? given.level;
      if (profession || kind || isSet(level)) {
        data.VillagerData = { profession: tStr(withNs(profession || 'none')), type: tStr(withNs(kind || 'plains')), level: tInt(Number(level ?? 1)) };
      }
      break;
    }
    case 'wandering_trader':
      if (ent.trader_offers?.length) data.Offers = offersNbt(ent.trader_offers);
      break;
    case 'copper_golem':
      if (isSet(ent.copper_oxidation ?? ent.oxidation)) {
        const level = value('copper_oxidation') || 0;
        data.weather_state = tStr(Object.keys(FIELD_NAMES.copper_oxidation)[level] || 'oxidized');
      }
      break;
    case 'slime':
    case 'magma_cube':
      // Java saves one less than the size that the game code calls the size.
      if (value('slime_size') !== null) data.Size = tInt(value('slime_size') - 1);
      break;
    case 'phantom':
      if (isSet(ent.size)) data.Size = tInt(Number(ent.size));
      break;
    case 'armadillo':
      if (ent.armadillo_rolled) data.state = tStr('scared');
      break;
    case 'axolotl':
    case 'parrot':
    case 'frog':
    case 'rabbit': {
      const raw = ent[`${mob}_variant`] ?? (variant || null);
      if (raw === null) break;
      const [num, name] = namedVariant(`${mob}_variant`, raw);
      if (mob === 'rabbit' && num !== null) data.RabbitType = tInt(num);
      else if (mob === 'frog' || num === null) data.variant = tStr(withNs(name));
      else data.Variant = tInt(num);
      break;
    }
    case 'horse': {
      if (isSet(ent.horse_variant)) data.Variant = tInt(Number(ent.horse_variant) | 0);
      const worn = itemNbt(ent.horse_armor);
      if (worn.id) data.body_armor_item = worn;
      break;
    }
    case 'llama':
    case 'trader_llama': {
      // The game reads a missing strength as 1.
      data.Strength = tInt(llamaStrength(ent));
      const carpet = itemNbt(ent.llama_carpet);
      if (carpet.id) data.body_armor_item = carpet;
    }
    // falls through
    case 'donkey':
    case 'mule':
      data.ChestedHorse = tByte(ent.has_chest ? 1 : 0);
      if (ent.has_chest) data.Items = tList(TAG_COMPOUND, buildItemsNbtList(containerSlots(ent, 'mob_inventory')));
      break;
    case 'bat':
      if (!value('bat_flying')) data.BatFlags = tByte(1);
      break;
    case 'camel':
      // The game stores the time of the last pose change, negated while the camel sits.
      data.LastPoseTick = tLong(ent.camel_sitting ? -1 : 0);
      break;
    case 'fox':
      if (variant) data.Type = tStr(variant);
      break;
    case 'allay':
      if (value('allay_duplication_cooldown')) data.CanDuplicate = tByte(0);
      break;
    case 'shulker':
      if (isSet(ent.shulker_peek)) data.Peek = tByte(Math.max(0, Math.min(100, Math.round(Number(ent.shulker_peek)))));
      break;
    case 'enderman':
      if (value('enderman_held_block')) data.carriedBlockState = { Name: tStr(withNs(value('enderman_held_block'))) };
      break;
    default:
      if (variant) data.variant = typeof ent.variant === 'number' ? tInt(ent.variant) : tStr(withNs(variant));
  }
}

function readMobNbt(nbt, mob, ent, bedrock) {
  const num = (raw) => Number(raw || 0);
  if (nbt.Health !== undefined) ent.health = Number(nbt.Health);
  for (const a of [nbt.attributes, nbt.Attributes].find(Array.isArray) || []) {
    const name = shortId(a?.id ?? a?.Name).replace(/^(generic|horse)\./, '');
    const row = ATTRIBUTE_FIELDS.find(([, id]) => name === id || name === BEDROCK_ATTRIBUTE_IDS[id].replace('horse.', ''));
    if (!row || (row[0] !== 'max_health' && !EQUID_MOBS.has(mob))) continue;
    const base = Number((row[0] === 'max_health' ? a.Max : undefined) ?? a.base ?? a.Base);
    if (!Number.isNaN(base)) ent[row[0]] = base;
  }
  if (num(nbt.Sheared) || (mob === 'snow_golem' && nbt.Pumpkin !== undefined && !num(nbt.Pumpkin))) ent.sheared = true;
  if (num(nbt.Age) < 0) ent.baby = true;
  if (nbt.Type !== undefined) ent.variant_type = typeof nbt.Type === 'number' ? nbt.Type : stripNs(String(nbt.Type));
  const rawVariant = [nbt.variant, nbt.Variant].find((v) => isSet(v) && v !== '');
  if (rawVariant !== undefined) ent.variant = typeof rawVariant === 'number' ? rawVariant : shortId(rawVariant);
  if (nbt.Color !== undefined) ent.color = normalizeDyeColorName(nbt.Color, 'white');
  if (isSet(nbt.crackiness ?? nbt.Crackiness)) ent.crackiness = nbt.crackiness ?? nbt.Crackiness;
  if (nbt.Air !== undefined && Number(nbt.Air) < 300 && mob !== 'axolotl') ent.air_lost = 300 - Number(nbt.Air);

  const [rawArmor, rawHands] = rawEquipment(nbt);
  const armor = rawArmor.map(itemStack);
  if (armor.some(Boolean)) {
    ent.armor_items = armor;
    ARMOR_FIELDS.forEach((f, i) => { if (armor[i]) ent[f] = armor[i].item; });
    for (const [field, prefix] of [['leather_armor_pieces', 'leather_'], ['gold_armor_pieces', 'golden_']]) {
      const pieces = armor.filter((st) => st?.item.startsWith(prefix)).length;
      if (pieces) ent[field] = pieces;
    }
  }
  const frost = itemEnchantLevel(rawArmor[0], 'frost_walker');
  if (frost > 0) ent.frost_walker_level = frost;
  const helmet = rawArmor[3];
  const damage = helmet?.components?.['minecraft:damage'] ?? helmet?.tag?.Damage;
  const full = helmet?.components?.['minecraft:max_damage'] ?? HELMET_MAX_DURABILITY[ent.helmet];
  if (damage !== undefined && full !== undefined) ent.helmet_durability = Math.max(0, Number(full) - Number(damage));
  const hands = rawHands.map(itemStack);
  if (hands.some(Boolean)) {
    ent.hand_items = hands;
    if (hands[0]) ent.held_item = hands[0].item;
    if (hands[1]) ent.offhand_item = hands[1].item;
    if (mob === 'allay' && hands[0]) ent.allay_held_item = hands[0].item;
  }
  if (Array.isArray(nbt.Inventory) && nbt.Inventory.length) {
    const inv = extractInventory({ Items: nbt.Inventory.map((it, i) => ({ Slot: i, ...it })) }, { type: 'dropper' });
    if (inv?.slots.length) {
      ent.inventory = inv;
      if (mob === 'allay') ent.allay_carrying = { item: inv.slots[0].item, count: inv.slots[0].count };
    }
  }
  readEffects(nbt, ent, bedrock);

  if (EQUID_MOBS.has(mob)) {
    // Java 1.21.4 first, then 1.21.5+ `equipment`, older Java and Bedrock layouts.
    if (num(nbt.Tame ?? nbt.IsTamed)) ent.tamed = true;
    if (nbt.SaddleItem?.id || nbt.equipment?.saddle?.id || num(nbt.Saddle ?? nbt.Saddled)) ent.saddled = true;
  }
  switch (mob) {
    case 'creeper':
      if (num(nbt.powered)) ent.charged = true;
      if (nbt.Fuse !== undefined) ent.fuse = Number(nbt.Fuse);
      if (nbt.ExplosionRadius !== undefined) ent.explosion_radius = Number(nbt.ExplosionRadius);
      if (num(nbt.ignited)) ent.creeper_ignited = true;
      break;
    case 'goat':
      if (nbt.HasLeftHorn !== undefined) ent.goat_left_horn = !!num(nbt.HasLeftHorn);
      if (nbt.HasRightHorn !== undefined) ent.goat_right_horn = !!num(nbt.HasRightHorn);
      if (num(nbt.IsScreamingGoat)) ent.goat_screaming = true;
      break;
    case 'pufferfish':
      if (nbt.PuffState !== undefined) ent.puffer_state = Math.max(0, Math.min(2, num(nbt.PuffState)));
      break;
    case 'sheep':
      if (ent.color !== undefined) ent.sheep_color = DYE_NAME_TO_INT[ent.color];
      break;
    case 'mooshroom': {
      const raw = nbt.Type ?? rawVariant;
      if (raw === undefined) break;
      ent.variant = typeof raw === 'number' ? (raw === 1 ? 'brown' : 'red') : shortId(raw);
      if (ent.variant === 'brown') ent.mooshroom_brown = true;
      break;
    }
    case 'villager':
    case 'zombie_villager': {
      const vd = nbt.VillagerData;
      if (vd?.profession) ent.villager_profession = ent.profession = shortId(vd.profession);
      if (vd?.type) ent.villager_type = shortId(vd.type);
      if (vd?.level !== undefined) ent.villager_level = Number(vd.level);
      const offer = Array.isArray(nbt.Offers?.Recipes) ? nbt.Offers.Recipes[0] : null;
      for (const [tag, field] of [['uses', 'trade_uses'], ['maxUses', 'max_trade_uses'], ['demand', 'trade_demand']]) {
        if (num(offer?.[tag])) ent[field] = Number(offer[tag]);
      }
      const gossip = (Array.isArray(nbt.Gossips) ? nbt.Gossips : []).filter((g) => shortId(g?.Type) === 'major_positive').map((g) => num(g.Value));
      if (Math.max(0, ...gossip) > 0) ent.cured_count = Math.max(1, Math.floor(Math.max(...gossip) / 20));
      break;
    }
    case 'wandering_trader': {
      const offers = offersFromNbt(nbt.Offers);
      if (offers.length) ent.trader_offers = offers;
      break;
    }
    case 'copper_golem': {
      const raw = nbt.weather_state ?? nbt.oxidation ?? nbt.copper_oxidation;
      if (!isSet(raw) || raw === '') break;
      const [level, name] = namedVariant('copper_oxidation', raw);
      ent.oxidation = name;
      if (level) ent.copper_oxidation = level;
      break;
    }
    case 'slime':
    case 'magma_cube':
      if (nbt.Size !== undefined) ent.size = ent.slime_size = Number(nbt.Size) + 1;
      break;
    case 'phantom':
      if (nbt.Size !== undefined) ent.size = Number(nbt.Size);
      break;
    case 'armadillo':
      if (['scared', 'rolling', 'unrolling'].includes(shortId(nbt.state))) ent.armadillo_rolled = true;
      break;
    case 'axolotl':
    case 'parrot':
    case 'frog':
    case 'rabbit': {
      const raw = (mob === 'rabbit' ? nbt.RabbitType : undefined) ?? (mob === 'frog' ? nbt.variant : nbt.Variant) ?? rawVariant;
      if (mob === 'parrot' && (nbt.Owner || num(nbt.IsTamed))) ent.parrot_tamed = true;
      if (raw === undefined) break;
      const [n, name] = namedVariant(`${mob}_variant`, raw);
      ent.variant = name;
      if (n !== null) ent[`${mob}_variant`] = n;
      break;
    }
    case 'cat':
      if (typeof ent.variant === 'number') ent.variant = CAT_VARIANTS[ent.variant] || 'tabby';
      break;
    case 'fox':
      if (isSet(nbt.Type ?? rawVariant)) {
        const raw = nbt.Type ?? rawVariant;
        ent.variant = typeof raw === 'number' ? (raw === 1 ? 'snow' : 'red') : shortId(raw);
      }
      break;
    case 'horse': {
      if (nbt.Variant !== undefined) {
        ent.horse_variant = nbt.MarkVariant !== undefined ? (Number(nbt.Variant) & 0xff) | (Number(nbt.MarkVariant) << 8) : Number(nbt.Variant);
        delete ent.variant;
      }
      const worn = nbt.body_armor_item?.id || nbt.equipment?.body?.id || nbt.ArmorItem?.id;
      if (worn) ent.horse_armor = stripNs(String(worn));
      break;
    }
    case 'llama':
    case 'trader_llama': {
      delete ent.variant;
      const worn = stripNs(String(nbt.body_armor_item?.id || nbt.equipment?.body?.id || nbt.DecorItem?.id || ''));
      if (worn.endsWith('_carpet')) ent.llama_carpet = worn;
    }
    // falls through
    case 'donkey':
    case 'mule': {
      if (!num(nbt.ChestedHorse ?? nbt.Chested)) break;
      ent.has_chest = true;
      const items = (Array.isArray(nbt.Items) ? nbt.Items : []).filter((it) => it?.id);
      // Before 1.20.5 the chest started at slot 2, after the saddle and armour slots.
      const shift = !bedrock && items.some((it) => Number(it.Slot) > 14 || it.Count !== undefined) ? 2 : 0;
      const inv = extractInventory({ Items: items.map((it) => ({ ...it, Slot: num(it.Slot) - shift })) }, { type: 'chest' });
      const size = LLAMAS.has(mob) ? 3 * llamaStrength({ strength: nbt.Strength }) : 15;
      ent.mob_inventory = { size, slots: (inv?.slots || []).filter((s) => s.slot < size) };
      break;
    }
    case 'camel':
      if (num(nbt.LastPoseTick) < 0) ent.camel_sitting = true;
      break;
    case 'warden': {
      const suspects = nbt.anger?.suspects;
      const anger = Array.isArray(suspects) ? Math.max(0, ...suspects.map((s) => num(s?.anger))) : 0;
      if (anger > 0) ent.warden_anger = Math.min(150, anger);
      break;
    }
    case 'shulker':
      if (nbt.Peek !== undefined) ent.shulker_peek = Number(nbt.Peek);
      break;
    case 'enderman': {
      const held = nbt.carriedBlockState?.Name ?? nbt.carriedBlock?.name;
      if (held) ent.enderman_held_block = stripNs(String(held));
      break;
    }
    default:
  }
}

/** Studio spellings that are not engine keys, and effects given only as a list, as engine fields. */
function canonicalEntity(ent, et, mob) {
  const out = { ...ent };
  if (et === 'wither_skull' && ent.dangerous) out.wither_skull_charged ??= true;
  if (ent.reflected) out.fireball_reflected ??= true;
  if (et === 'arrow' && ent.flaming) out.arrow_on_fire ??= true;
  if (et === 'mob') {
    for (const [id, { amp, ticks }] of entityEffects(ent)) {
      const row = EFFECT_BY_ID.get(id);
      if (!row) continue;
      out[row[1]] ??= ticks;
      if (row[2] && amp) out[row[2]] ??= amp;
    }
    const [main, off] = Array.isArray(ent.hand_items) ? ent.hand_items : [];
    if (main?.item && !ent.held_item && !ent.allay_held_item) out.held_item = main.item;
    if (off?.item) out.offhand_item ||= off.item;
    if (mob === 'zombified_piglin' && ent.anger_time) out.zombified_piglin_anger ??= ent.anger_time;
  }
  return out;
}

/** {mcId, pos, data}: entity id, position relative to the minimum corner and the other tags. */
function entityToNbtData(given, minX, minY, minZ, bedrock = false) {
  if (!given || !given.pos) return null;
  const [et, mob] = entityKind(given);
  const ent = canonicalEntity(given, et, mob);
  const off = [minX, minY, minZ];
  const value = (f) => fieldValue(ent, f, et, mob);
  const vel = Array.isArray(ent.vel) && ent.vel.length >= 3 ? ent.vel.slice(0, 3).map(Number) : [0, 0, 0];
  let [yaw, pitch] = Array.isArray(ent.rotation) ? ent.rotation.map(Number) : [Number(ent.yaw || 0), Number(ent.pitch || 0)];
  if (MINECART_TYPES.has(et) && ent.axis && cartAxis(yaw) !== ent.axis) yaw = ent.axis === 'north_south' ? 90 : 0;
  const data = {
    Motion: tList(bedrock ? TAG_FLOAT : TAG_DOUBLE, vel),
    Rotation: tList(TAG_FLOAT, [yaw || 0, pitch || 0]),
  };
  let id = mob || et || 'item';

  if (et === 'mob') {
    writeMobNbt(ent, mob, data);
  } else if (et === 'armor_stand') {
    const stacks = (list, n) => tList(TAG_COMPOUND, Array.from({ length: n }, (_, i) => itemNbt(list[i])));
    if (Array.isArray(ent.armor_items) && ent.armor_items.length) data.ArmorItems = stacks(ent.armor_items, 4);
    if (Array.isArray(ent.hand_items) && ent.hand_items.length) data.HandItems = stacks(ent.hand_items, 2);
    for (const [tag, f] of ARMOR_STAND_FLAGS) if (ent[f]) data[tag] = tByte(1);
    const pose = {};
    for (const pk of ARMOR_STAND_POSE_KEYS) {
      const snake = pk.replace(/([a-z])([A-Z])/g, '$1_$2').toLowerCase();
      const arr = ent.pose?.[pk] || ent.pose?.[pk.toLowerCase()] || ent.pose?.[snake];
      if (Array.isArray(arr) && arr.length >= 3) pose[pk] = tList(TAG_FLOAT, arr.slice(0, 3).map((v) => Number(v || 0)));
    }
    if (Object.keys(pose).length) data.Pose = pose;
  } else if (et === 'item') {
    const contents = ent.shulker_contents?.slots || ent.contents;
    data.Item = itemNbt({ item: ent.item || 'stone', count: ent.count || 1, ...(contents ? { contents } : {}) });
  } else if (et === 'primed_tnt') {
    id = 'tnt';
    data.fuse = tShort(Math.max(0, Math.min(0x7fff, Number(ent.fuse ?? 80))));
  } else if (et === 'area_effect_cloud') {
    const cloud = { radius: 3, duration: 600, ...ent };
    for (const [tag, f, type] of CLOUD_TAGS) if (isSet(cloud[f])) data[tag] = type(Number(cloud[f]));
    const effect = value('effect') || shortId(ent.potion_effect);
    if (effect) data.potion_contents = { potion: tStr(withNs(effect)) };
    if (ent.is_dragon_breath) data.Particle = { type: tStr('minecraft:dragon_breath') };
    if (ent.color !== undefined) data.Color = tInt(Number(ent.color));
  } else if (et === 'shulker_bullet') {
    for (const [tag, f, type] of SHULKER_BULLET_TAGS) if (isSet(ent[f])) data[tag] = type(Number(ent[f]));
  } else if (et === 'falling_block') {
    data.BlockState = { Name: tStr(withNs(ent.block || 'sand')) };
  } else if (MINECART_TYPES.has(et) || et === 'boat' || et === 'chest_boat') {
    const slots = containerSlots(ent);
    if (slots.length) data.Items = tList(TAG_COMPOUND, buildItemsNbtList(slots));
    if (et === 'tnt_minecart' && isSet(ent.fuse)) data.fuse = tInt(Number(ent.fuse));
    if (et === 'boat' || et === 'chest_boat') {
      const wood = shortId(ent.wood || 'oak');
      id = `${wood}_${et}`;
      if (wood === 'bamboo') id = id.replace('boat', 'raft');
    }
  } else if (et === 'end_crystal') {
    data.ShowBottom = tByte(ent.show_bottom === false ? 0 : 1);
  } else if (et === 'item_frame' || et === 'glow_item_frame') {
    if (isSet(ent.glow)) id = ent.glow ? 'glow_item_frame' : 'item_frame';
    data.Facing = tByte(ITEM_FRAME_FACING_BYTE[ent.facing || 'north'] ?? 2);
    data.ItemRotation = tByte((ent.rotation | 0) & 7);
    if (ent.has_item !== false) data.Item = itemNbt(ent.item || 'diamond');
  } else if (et === 'xp_orb') {
    id = 'experience_orb';
    data.Value = tShort(Math.min(0x7fff, Number(ent.value ?? 5)));
  } else if (et === 'splash_potion' || et === 'lingering_potion') {
    id = 'potion';
    data.Item = potionItem(et, value('potion_effect') || shortId(ent.effect) || 'water');
  } else if (et === 'firework_rocket') {
    if (isSet(ent.shot_at_angle)) data.ShotAtAngle = tByte(ent.shot_at_angle ? 1 : 0);
    data.FireworksItem = {
      id: tStr('minecraft:firework_rocket'), count: tInt(1),
      components: { 'minecraft:fireworks': { flight_duration: tByte(Number(ent.flight_duration ?? 1)) } },
    };
  } else if (et === 'large_fireball') {
    id = 'fireball';
    data.ExplosionPower = tByte(Number(ent.explosion_power ?? 1));
  } else if (et === 'trident') {
    const levels = ['impaling', 'loyalty', 'channeling'].map((n) => [`minecraft:${n}`, value(`trident_${n}`)]).filter(([, v]) => v);
    data.item = itemNbt('trident');
    if (levels.length) data.item.components = { 'minecraft:enchantments': { levels: Object.fromEntries(levels.map(([n, v]) => [n, tInt(v)])) } };
  } else if (et === 'arrow' || et === 'spectral_arrow') {
    if (ent.arrow_is_spectral) id = 'spectral_arrow';
    const effect = value('arrow_effect') || value('potion_effect');
    if (effect) data.item = potionItem('tipped_arrow', effect);
  }
  if (et !== 'mob' && (ent.arrow_on_fire || ent.on_fire)) {
    data.Fire = tShort(Math.max(1, Math.min(0x7fff, ent.on_fire === true ? 100 : Number(ent.on_fire || 100))));
  }
  if (isSet(ent.custom_name) && ent.custom_name !== '') data.CustomName = tText(ent.custom_name);
  for (const [tag, f] of COMMON_FLAGS) {
    // On a Java mob `glowing_ticks` is a status effect, which ends.
    if (ent[f] && !(f === 'glowing' && ent.glowing_ticks && et === 'mob' && !bedrock)) data[tag] = tByte(1);
  }
  if (bedrock) id = toBedrockEntityTags(ent, et, mob, id, data);
  writeGameTags(data, ent, et, mob, off);
  if (mob === 'turtle' && !bedrock) {
    // Without these the game sends the turtle to lay its eggs at 0 0 0.
    const home = ent.home_pos || ent.pos.map((v) => Math.floor(Number(v)));
    ['X', 'Y', 'Z'].forEach((axis, i) => { data[`HomePos${axis}`] = tInt(home[i] - off[i]); });
  }
  const mcId = `minecraft:${id}`;
  writeEngineTags(data, ent, et, mob, off, { [bedrock ? 'identifier' : 'id']: mcId });
  if (isSet(ent.engine_ref_id)) data.RSEngineId = tInt(ent.engine_ref_id);

  const riders = (Array.isArray(ent.passengers) ? ent.passengers : [])
    .map((p) => entityToNbtData(p?.pos ? p : { ...p, pos: ent.pos }, minX, minY, minZ, bedrock)).filter(Boolean);
  if (riders.length) {
    data.Passengers = tList(TAG_COMPOUND, riders.map((r) => ({
      ...(bedrock ? { identifier: tStr(r.mcId) } : { id: tStr(r.mcId) }),
      Pos: tList(bedrock ? TAG_FLOAT : TAG_DOUBLE, r.pos),
      ...r.data,
    })));
    // The Python importer keeps other riders nested.
    if (ent.linked_riders) data.RSEngineLinkedRiders = tByte(1);
  }
  return { mcId, pos: off.map((o, i) => Number(ent.pos[i] || 0) - o), data };
}

const KNOWN_NON_MOB_ENTITY_IDS = new Set([
  'item', 'tnt', 'primed_tnt', 'falling_block', 'minecart', 'hopper_minecart', 'chest_minecart', 'tnt_minecart', 'furnace_minecart',
  'boat', 'chest_boat', 'item_frame', 'glow_item_frame', 'armor_stand', 'experience_orb', 'xp_orb', 'end_crystal', 'ender_crystal',
  'arrow', 'spectral_arrow', 'trident', 'egg', 'snowball', 'ender_pearl', 'wind_charge',
  'potion', 'splash_potion', 'lingering_potion', 'experience_bottle', 'firework_rocket', 'fishing_bobber', 'wither_skull',
  'large_fireball', 'fireball', 'small_fireball', 'dragon_fireball', 'shulker_bullet', 'llama_spit', 'area_effect_cloud', 'evoker_fangs',
]);
const PROJECTILE_KINDS = new Set([
  'arrow', 'trident', 'egg', 'snowball', 'ender_pearl', 'wind_charge', 'splash_potion', 'lingering_potion', 'experience_bottle',
  'firework_rocket', 'fishing_bobber', 'wither_skull', 'large_fireball', 'small_fireball', 'dragon_fireball', 'shulker_bullet',
  'llama_spit',
]);

function extractEntityFromNbt(rawEnt, offsetX = 0, offsetY = 0, offsetZ = 0, fallbackPos = null, inBedrock = false) {
  if (!rawEnt || typeof rawEnt !== 'object') return null;
  let nbt = rawEnt.nbt && typeof rawEnt.nbt === 'object' ? rawEnt.nbt : (rawEnt.Data && typeof rawEnt.Data === 'object' ? rawEnt.Data : rawEnt);
  const rawPos = Array.isArray(rawEnt.Pos) ? rawEnt.Pos : (Array.isArray(rawEnt.pos) ? rawEnt.pos : (Array.isArray(nbt.Pos) ? nbt.Pos : null));
  let pos;
  if (rawPos && rawPos.length >= 3) {
    pos = [Number(rawPos[0]) + offsetX, Number(rawPos[1]) + offsetY, Number(rawPos[2]) + offsetZ];
  } else if (Array.isArray(fallbackPos) && fallbackPos.length >= 3) {
    pos = [Number(fallbackPos[0]), Number(fallbackPos[1]), Number(fallbackPos[2])];
  } else {
    return null;
  }
  const bedrock = inBedrock || nbt.identifier !== undefined || rawEnt.identifier !== undefined;
  const rawId = stripNs(String(nbt.identifier || nbt.id || rawEnt.identifier || rawEnt.Id || rawEnt.id || ''));
  const id = ENTITY_ID_FROM_BEDROCK[rawId] || rawId;
  if (!id) return null;
  if (bedrock) nbt = fromBedrockEntityTags(nbt, id);

  const off = [offsetX, offsetY, offsetZ].map(Math.round);
  const boat = boatFromId(id);
  const [et, mob] = {
    tnt: ['primed_tnt', ''], experience_orb: ['xp_orb', ''], fireball: ['large_fireball', ''], spectral_arrow: ['arrow', ''],
    wither_skull_dangerous: ['wither_skull', ''],
    potion: [stripNs(String(nbt.Item?.id || '')) === 'lingering_potion' ? 'lingering_potion' : 'splash_potion', ''],
  }[id] || (boat ? [boat[0], ''] : KNOWN_NON_MOB_ENTITY_IDS.has(id) ? [id, ''] : ['mob', id]);

  const vel = Array.isArray(nbt.Motion) && nbt.Motion.length >= 3 ? nbt.Motion.slice(0, 3).map(Number) : [0, 0, 0];
  const ent = { pos, vel, type: et, ...(mob ? { mob } : {}), ...(PROJECTILE_KINDS.has(et) ? { projectile: et } : {}) };
  const rotation = Array.isArray(nbt.Rotation) ? nbt.Rotation.map((v) => Number(v || 0)) : null;
  if (rotation?.[0] || (rotation && et === 'armor_stand')) ent.yaw = rotation[0];
  if (rotation?.[1]) ent.pitch = rotation[1];

  if (et === 'mob') {
    readMobNbt(nbt, mob, ent, bedrock);
  } else if (et === 'item') {
    Object.assign(ent, itemStack(nbt.Item) || { item: 'stone', count: 1 });
    const contents = extractNestedContainerItems(nbt.Item);
    if (contents.length && ent.item.endsWith('shulker_box')) ent.shulker_contents = { size: 27, is_shulker: true, slots: contents };
    else if (contents.length) ent.contents = contents;
  } else if (et === 'primed_tnt') {
    ent.fuse = Number(nbt.fuse ?? nbt.Fuse ?? 80);
  } else if (et === 'area_effect_cloud') {
    for (const [tag, f] of CLOUD_TAGS) if (nbt[tag] !== undefined) ent[f] = Number(nbt[tag]);
    ent.radius ??= 3;
    ent.duration ??= 600;
    const contents = nbt.potion_contents;
    const effect = contents?.potion ?? contents?.custom_effects?.[0]?.id ?? (typeof contents === 'string' ? contents : nbt.Potion);
    if (effect) ent.effect = shortId(effect);
    if (Number(nbt.is_dragon_breath || 0) || shortId(nbt.Particle?.type ?? nbt.Particle) === 'dragon_breath') ent.is_dragon_breath = true;
    if (nbt.Color !== undefined) ent.color = Number(nbt.Color);
  } else if (et === 'shulker_bullet') {
    for (const [tag, f] of SHULKER_BULLET_TAGS) if (nbt[tag] !== undefined) ent[f] = Number(nbt[tag]);
  } else if (et === 'falling_block') {
    ent.block = stripNs(String(nbt.BlockState?.Name || 'sand'));
  } else if (MINECART_TYPES.has(et) || boat) {
    if (boat) {
      ent.wood = shortId(nbt.Type) || boat[1] || (bedrock && BEDROCK_BOAT_WOODS[nbt.Variant]) || 'oak';
      if (nbt.Items?.length) ent.type = 'chest_boat';
    } else if (rotation) {
      ent.axis = cartAxis(rotation[0]);
    }
    if (Array.isArray(nbt.Items) && nbt.Items.length) {
      const inv = extractInventory(nbt, { type: et === 'hopper_minecart' ? 'hopper' : 'chest' });
      if (inv) ent.inventory = inv;
    }
    const fuse = nbt.fuse ?? nbt.TNTFuse;
    if (et === 'tnt_minecart' && fuse !== undefined && Number(fuse) >= 0) ent.fuse = Number(fuse);
  } else if (et === 'end_crystal') {
    ent.show_bottom = nbt.ShowBottom === undefined ? true : Boolean(Number(nbt.ShowBottom));
    const beam = nbt.BeamTarget;
    if (beam && typeof beam === 'object') ent.beam_target = ['x', 'y', 'z'].map((k, i) => Number(beam[k.toUpperCase()] ?? beam[k] ?? 0) + off[i]);
  } else if (et === 'item_frame' || et === 'glow_item_frame') {
    ent.facing = ITEM_FRAME_BYTE_TO_FACING[Number(nbt.Facing ?? 2)] || 'north';
    ent.glow = et === 'glow_item_frame';
    ent.has_item = !!nbt.Item?.id;
    ent.item = ent.has_item ? stripNs(String(nbt.Item.id)) : undefined;
    ent.rotation = Number(nbt.ItemRotation || 0) & 7;
  } else if (et === 'armor_stand') {
    const [armor, hands] = rawEquipment(nbt).map((list) => list.map(itemStack));
    if (armor.some(Boolean)) ent.armor_items = armor;
    if (armor[3]) ent.helmet = armor[3].item;
    if (hands.some(Boolean)) ent.hand_items = hands;
    for (const [tag, f] of ARMOR_STAND_FLAGS) if (Number(nbt[tag] || 0)) ent[f] = true;
    const pose = {};
    for (const pk of ARMOR_STAND_POSE_KEYS) {
      if (Array.isArray(nbt.Pose?.[pk]) && nbt.Pose[pk].length >= 3) pose[pk] = nbt.Pose[pk].slice(0, 3).map((v) => Number(v || 0));
    }
    if (Object.keys(pose).length) ent.pose = pose;
  } else if (et === 'xp_orb') {
    ent.value = Number(nbt.Value ?? 5);
  } else if (et === 'splash_potion' || et === 'lingering_potion') {
    ent.potion = potionOfItem(nbt.Item) || shortId(nbt.Potion) || 'water';
  } else if (et === 'firework_rocket') {
    if (nbt.ShotAtAngle !== undefined) ent.shot_at_angle = !!Number(nbt.ShotAtAngle);
    const rocket = nbt.FireworksItem ?? nbt.Item;
    const flight = rocket?.components?.['minecraft:fireworks']?.flight_duration ?? rocket?.tag?.Fireworks?.Flight;
    if (flight !== undefined) ent.flight_duration = Number(flight);
  } else if (et === 'wither_skull') {
    if (id === 'wither_skull_dangerous') ent.wither_skull_charged = true;
  } else if (et === 'large_fireball') {
    if (nbt.ExplosionPower !== undefined) ent.explosion_power = Number(nbt.ExplosionPower);
  } else if (et === 'trident') {
    for (const name of ['impaling', 'loyalty', 'channeling']) {
      const level = itemEnchantLevel(nbt.item || nbt.Trident, name);
      if (level > 0) ent[`trident_${name}`] = name === 'channeling' ? true : level;
    }
  } else if (et === 'arrow') {
    if (id === 'spectral_arrow') ent.arrow_is_spectral = true;
    const effect = potionOfItem(nbt.item) || shortId(nbt.Potion);
    if (effect) ent.arrow_effect = effect;
  }
  if (et !== 'mob' && Number(nbt.Fire || 0) > 0) {
    if (et === 'arrow') ent.arrow_on_fire = true;
    else ent.on_fire = Number(nbt.Fire);
  }

  if (nbt.CustomName !== undefined && nbt.CustomName !== '') {
    ent.custom_name = parseNbtTextValue(nbt.CustomName);
    if (mob === 'vindicator' && ent.custom_name === 'Johnny') ent.vindicator_johnny = true;
  }
  for (const [tag, f] of COMMON_FLAGS) if (Number(nbt[tag] || 0)) ent[f] = true;
  readGameTags(nbt, ent, et, mob, off);
  if (mob === 'turtle' && nbt.HomePosX !== undefined) {
    const home = ['X', 'Y', 'Z'].map((axis, i) => Number(nbt[`HomePos${axis}`] || 0) + off[i]);
    if (home.some((v, i) => v !== Math.floor(pos[i]))) ent.home_pos = home;
  }
  readEngineTags(nbt, ent, et, mob, off);
  if (ent.wither_skull_charged) ent.dangerous = true;
  if (ent.glowing_ticks) ent.glowing = true;
  if (isSet(nbt.RSEngineId)) ent.engine_ref_id = Number(nbt.RSEngineId);

  if (Array.isArray(nbt.Passengers) && nbt.Passengers.length) {
    const passengers = nbt.Passengers.map((p) => extractEntityFromNbt(p, offsetX, offsetY, offsetZ, pos, bedrock)).filter(Boolean);
    if (passengers.length) ent.passengers = passengers;
  }
  return ent;
}

function autoDetectPorts(blocks) {
  const inputs = [];
  const outputs = [];
  const sorted = [...blocks].sort((a, b) => (a.pos[0] - b.pos[0]) || (a.pos[1] - b.pos[1]) || (a.pos[2] - b.pos[2]));
  for (const b of sorted) {
    if (b.type === 'lever' || b.type === 'button') {
      const idx = inputs.length;
      inputs.push({ name: idx < 26 ? String.fromCharCode(65 + idx) : `IN${idx}`, pos: [...b.pos], kind: 'digital' });
    } else if (b.type === 'lectern' || (b.type === 'container' && b.kind === 'lectern')) {
      const idx = inputs.length;
      inputs.push({ name: idx < 26 ? String.fromCharCode(65 + idx) : `IN${idx}`, pos: [...b.pos], kind: 'analog' });
    } else if (b.type === 'lamp' || b.type === 'copper_bulb') {
      const idx = outputs.length;
      outputs.push({ name: idx === 0 ? 'Y' : `Y${idx}`, pos: [...b.pos], kind: 'digital' });
    }
  }
  // If a build has no lamps/bulbs, expose comparators / barrels / hoppers / pistons as helpful probes
  if (outputs.length === 0) {
    for (const b of sorted) {
      if (b.type === 'comparator') {
        const idx = outputs.length;
        outputs.push({ name: `CMP${idx}_SS`, pos: [...b.pos], kind: 'analog' });
      } else if (['barrel', 'chest', 'shulker_box'].includes(b.type) || (b.type === 'container' && (b.kind === 'barrel' || b.kind === 'chest' || b.kind === 'shulker_box'))) {
        const idx = outputs.length;
        const cKind = b.type === 'container' ? b.kind : b.type;
        outputs.push({ name: `${cKind.toUpperCase()}${idx}_SS`, pos: [...b.pos], kind: 'analog' });
      } else if (b.type === 'note_block') {
        const idx = outputs.length;
        outputs.push({ name: `NOTE${idx}`, pos: [...b.pos], kind: 'digital' });
      }
      if (outputs.length >= 6) break;
    }
  }
  return { inputs, outputs };
}

// --- Litematica (.litematic) Unpack/Pack ---
function unpackLitematicStates(longs, totalBlocks, bits) {
  const mask = (1n << BigInt(bits)) - 1n;
  const u64Mask = (1n << 64n) - 1n;
  const out = new Int32Array(totalBlocks);
  const nLongs = longs.length;
  for (let idx = 0; idx < totalBlocks; idx++) {
    const startBit = idx * bits;
    const startLong = startBit >> 6;
    const bitOff = BigInt(startBit & 63);
    if (startLong >= nLongs) continue;
    const lo = BigInt(longs[startLong]) & u64Mask;
    let val = (lo >> bitOff) & mask;
    if ((startBit & 63) + bits > 64 && startLong + 1 < nLongs) {
      const hi = BigInt(longs[startLong + 1]) & u64Mask;
      val = (val | (hi << (64n - bitOff))) & mask;
    }
    out[idx] = Number(val);
  }
  return out;
}

function packLitematicStates(indices, bits) {
  const totalBits = indices.length * bits;
  const nLongs = Math.max(1, Math.ceil(totalBits / 64));
  const u64 = new Array(nLongs).fill(0n);
  const mask = (1n << BigInt(bits)) - 1n;
  const u64Mask = (1n << 64n) - 1n;
  const signBit = 1n << 63n;
  const two64 = 1n << 64n;
  for (let idx = 0; idx < indices.length; idx++) {
    const v = BigInt(indices[idx]) & mask;
    const startBit = idx * bits;
    const startLong = startBit >> 6;
    const bitOff = BigInt(startBit & 63);
    u64[startLong] = (u64[startLong] | ((v << bitOff) & u64Mask)) & u64Mask;
    if ((startBit & 63) + bits > 64) {
      u64[startLong + 1] |= v >> (64n - bitOff);
    }
  }
  return u64.map((v) => (v >= signBit ? v - two64 : v));
}

export async function parseLitematic(rawBytes, fallbackName = 'imported') {
  const { root } = await readNbt(rawBytes);
  const name = String(root.Metadata?.Name || fallbackName);
  const regions = root.Regions || {};
  const blockMap = new Map();
  const invMap = new Map();
  const entities = [];
  const pendingBlockTicks = [];
  const pendingFluidTicks = [];
  const rawSubregions = [];
  let firstRegionPos = null;

  for (const [rName, reg] of Object.entries(regions)) {
    if (!reg || typeof reg !== 'object') continue;
    const px = Number(reg.Position?.x || 0);
    const py = Number(reg.Position?.y || 0);
    const pz = Number(reg.Position?.z || 0);
    const sx = Number(reg.Size?.x || 0);
    const sy = Number(reg.Size?.y || 0);
    const sz = Number(reg.Size?.z || 0);
    const ax = Math.abs(sx), ay = Math.abs(sy), az = Math.abs(sz);
    if (!ax || !ay || !az) continue;
    const ox = px + (sx < 0 ? sx + 1 : 0);
    const oy = py + (sy < 0 ? sy + 1 : 0);
    const oz = pz + (sz < 0 ? sz + 1 : 0);
    if (!firstRegionPos) firstRegionPos = [ox, oy, oz];

    const palette = reg.BlockStatePalette || [];
    if (!palette.length) continue;
    const bits = Math.max(2, Math.ceil(Math.log2(Math.max(2, palette.length))));
    const indices = unpackLitematicStates(reg.BlockStates || [], ax * ay * az, bits);
    const convPal = palette.map((e) => fromMinecraftBlockstate(e.Name || 'minecraft:air', e.Properties || {}));

    let idx = 0;
    let regBlocksCount = 0;
    for (let y = 0; y < ay; y++) {
      for (let z = 0; z < az; z++) {
        for (let x = 0; x < ax; x++) {
          const pid = indices[idx++];
          const tpl = convPal[pid];
          if (tpl) {
            const wx = ox + x, wy = oy + y, wz = oz + z;
            const bKey = `${wx},${wy},${wz}`;
            blockMap.set(bKey, { ...tpl, pos: [wx, wy, wz] });
            invMap.delete(bKey);
            regBlocksCount++;
          }
        }
      }
    }
    rawSubregions.push({
      name: String(rName || 'Region'),
      origin: [ox, oy, oz],
      size: [ax, ay, az],
      block_count: regBlocksCount,
    });

    for (const te of reg.TileEntities || []) {
      const tx = ox + Number(te.x || 0);
      const ty = oy + Number(te.y || 0);
      const tz = oz + Number(te.z || 0);
      const bKey = `${tx},${ty},${tz}`;
      const blk = blockMap.get(bKey);
      if (blk) {
        const inv = extractInventory(te, blk);
        if (inv) invMap.set(bKey, { pos: [tx, ty, tz], ...inv });
      }
    }

    for (const re of reg.Entities || []) {
      const ent = extractEntityFromNbt(re, ox, oy, oz);
      if (ent) entities.push(ent);
    }

    for (const pt of reg.PendingBlockTicks || []) {
      if (!pt || typeof pt !== 'object') continue;
      pendingBlockTicks.push({
        pos: [ox + Number(pt.x || 0), oy + Number(pt.y || 0), oz + Number(pt.z || 0)],
        block: stripNs(String(pt.Block || pt.i || 'stone')),
        time: Number(pt.Time ?? pt.t ?? 0),
        priority: Number(pt.Priority ?? pt.p ?? 0),
        sub_tick: Number(pt.SubTick ?? 0),
      });
    }
    for (const ft of reg.PendingFluidTicks || []) {
      if (!ft || typeof ft !== 'object') continue;
      pendingFluidTicks.push({
        pos: [ox + Number(ft.x || 0), oy + Number(ft.y || 0), oz + Number(ft.z || 0)],
        fluid: stripNs(String(ft.Fluid || ft.Block || ft.i || 'water')),
        time: Number(ft.Time ?? ft.t ?? 0),
        priority: Number(ft.Priority ?? ft.p ?? 0),
        sub_tick: Number(ft.SubTick ?? 0),
      });
    }
  }

  let minX = Infinity, minY = Infinity, minZ = Infinity;
  for (const b of blockMap.values()) {
    minX = Math.min(minX, b.pos[0]);
    minY = Math.min(minY, b.pos[1]);
    minZ = Math.min(minZ, b.pos[2]);
  }
  if (!isFinite(minX)) minX = minY = minZ = 0;

  const blocks = [];
  for (const b of blockMap.values()) {
    blocks.push({ ...b, pos: [b.pos[0] - minX, b.pos[1] - minY, b.pos[2] - minZ] });
  }
  const normInvs = Array.from(invMap.values()).map((inv) => ({
    ...inv,
    pos: [inv.pos[0] - minX, inv.pos[1] - minY, inv.pos[2] - minZ],
  }));
  const normEnts = entities.map((e) => shiftEntityPos(e, -minX, -minY, -minZ));
  const normBlockTicks = pendingBlockTicks.map((pt) => ({
    ...pt,
    pos: [pt.pos[0] - minX, pt.pos[1] - minY, pt.pos[2] - minZ],
  }));
  const normFluidTicks = pendingFluidTicks.map((ft) => ({
    ...ft,
    pos: [ft.pos[0] - minX, ft.pos[1] - minY, ft.pos[2] - minZ],
  }));
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name, blocks, inputs, outputs };
  if (normInvs.length) out.inventories = normInvs;
  if (normEnts.length) out.entities = normEnts;
  if (normBlockTicks.length) out.pending_block_ticks = normBlockTicks;
  if (normFluidTicks.length) out.pending_fluid_ticks = normFluidTicks;
  if (firstRegionPos && (firstRegionPos[0] !== 0 || firstRegionPos[1] !== 0 || firstRegionPos[2] !== 0)) {
    out.we_offset = firstRegionPos;
  }
  if (rawSubregions.length) {
    out.subregions = rawSubregions.map((sr) => ({
      name: sr.name,
      min: [sr.origin[0] - minX, sr.origin[1] - minY, sr.origin[2] - minZ],
      max: [sr.origin[0] - minX + sr.size[0] - 1, sr.origin[1] - minY + sr.size[1] - 1, sr.origin[2] - minZ + sr.size[2] - 1],
      size: sr.size,
      block_count: sr.block_count,
    }));
  }
  return out;
}

export async function exportLitematicBytes(circuit, { weOffset = null, regions = null } = {}) {
  const cname = String(circuit.name || 'rsenginemc_circuit');
  const buildRegionPayload = (regSpec, fallbackPos, globalOrigin = null) => {
    const wlSet = buildWaterloggedSet(regSpec);
    const blocks = (regSpec.blocks || []).map((b) => applyWaterloggedToBlock(b, wlSet));
    let minX = 0, maxX = 0, minY = 0, maxY = 0, minZ = 0, maxZ = 0;
    if (blocks.length) {
      minX = Math.min(...blocks.map((b) => b.pos[0]));
      maxX = Math.max(...blocks.map((b) => b.pos[0]));
      minY = Math.min(...blocks.map((b) => b.pos[1]));
      maxY = Math.max(...blocks.map((b) => b.pos[1]));
      minZ = Math.min(...blocks.map((b) => b.pos[2]));
      maxZ = Math.max(...blocks.map((b) => b.pos[2]));
    }
    const sx = maxX - minX + 1, sy = maxY - minY + 1, sz = maxZ - minZ + 1;
    const at = blockLookup(blocks);
    const posMap = new Map();
    for (const b of blocks) posMap.set(`${b.pos[0] - minX},${b.pos[1] - minY},${b.pos[2] - minZ}`, b);

    const palIdx = new Map([['minecraft:air', 0]]);
    const palEntries = [{ Name: tStr('minecraft:air') }];
    const indices = [];
    let totalBlocks = 0;

    for (let y = 0; y < sy; y++) {
      for (let z = 0; z < sz; z++) {
        for (let x = 0; x < sx; x++) {
          const blk = posMap.get(`${x},${y},${z}`);
          const st = blk ? toMinecraftBlockstate(blk, null, at) : 'minecraft:air';
          if (st !== 'minecraft:air') totalBlocks++;
          let pid = palIdx.get(st);
          if (pid === undefined) {
            pid = palEntries.length;
            palIdx.set(st, pid);
            const { name, props } = parseBlockstateString(st);
            const entry = { Name: tStr(name) };
            if (Object.keys(props).length) {
              const pObj = {};
              for (const [k, v] of Object.entries(props)) pObj[k] = tStr(v);
              entry.Properties = pObj;
            }
            palEntries.push(entry);
          }
          indices.push(pid);
        }
      }
    }

    const bits = Math.max(2, Math.ceil(Math.log2(Math.max(2, palEntries.length))));
    const packed = packLitematicStates(indices, bits);

    const tileEntities = collectBlockEntities(regSpec, posMap, minX, minY, minZ).map(({ rx, ry, rz, teId, fields }) => ({
      id: tStr(teId),
      x: tInt(rx),
      y: tInt(ry),
      z: tInt(rz),
      ...fields,
    }));
    const litematicEntities = [];
    for (const ent of exportableEntities(regSpec)) {
      const built = entityToNbtData(ent, minX, minY, minZ);
      if (built) {
        litematicEntities.push({
          id: tStr(built.mcId),
          Pos: tList(TAG_DOUBLE, built.pos),
          ...built.data,
        });
      }
    }

    const pendingBlockNbt = (regSpec.pending_block_ticks || []).filter((t) => Array.isArray(t?.pos)).map((t) => {
      const blk = String(t.block || 'stone');
      return {
        Block: tStr(blk.includes(':') ? blk : `minecraft:${blk}`),
        Time: tInt(Number(t.time || 0)),
        Priority: tInt(Number(t.priority || 0)),
        SubTick: tLong(BigInt(Math.round(Number(t.sub_tick || 0)))),
        x: tInt(Math.round(Number(t.pos[0]) - minX)),
        y: tInt(Math.round(Number(t.pos[1]) - minY)),
        z: tInt(Math.round(Number(t.pos[2]) - minZ)),
      };
    });
    const pendingFluidNbt = (regSpec.pending_fluid_ticks || []).filter((t) => Array.isArray(t?.pos)).map((t) => {
      const fl = String(t.fluid || t.block || 'water');
      return {
        Fluid: tStr(fl.includes(':') ? fl : `minecraft:${fl}`),
        Time: tInt(Number(t.time || 0)),
        Priority: tInt(Number(t.priority || 0)),
        SubTick: tLong(BigInt(Math.round(Number(t.sub_tick || 0)))),
        x: tInt(Math.round(Number(t.pos[0]) - minX)),
        y: tInt(Math.round(Number(t.pos[1]) - minY)),
        z: tInt(Math.round(Number(t.pos[2]) - minZ)),
      };
    });

    const explicitPos = Array.isArray(regSpec.position) && regSpec.position.length >= 3
      ? regSpec.position.map((v) => Math.trunc(Number(v) || 0))
      : (Array.isArray(regSpec.pos) && regSpec.pos.length >= 3
        ? regSpec.pos.map((v) => Math.trunc(Number(v) || 0))
        : (globalOrigin
          ? [minX - globalOrigin[0], minY - globalOrigin[1], minZ - globalOrigin[2]]
          : resolveSchemOffset(regSpec, regSpec.weOffset ?? null, fallbackPos)));

    return {
      pos: explicitPos,
      size: [sx, sy, sz],
      totalBlocks,
      volume: sx * sy * sz,
      nbt: {
        Position: { x: tInt(explicitPos[0]), y: tInt(explicitPos[1]), z: tInt(explicitPos[2]) },
        Size: { x: tInt(sx), y: tInt(sy), z: tInt(sz) },
        BlockStatePalette: tList(TAG_COMPOUND, palEntries),
        BlockStates: tLongArr(packed),
        TileEntities: tList(TAG_COMPOUND, tileEntities),
        Entities: tList(TAG_COMPOUND, litematicEntities),
        PendingBlockTicks: tList(TAG_COMPOUND, pendingBlockNbt),
        PendingFluidTicks: tList(TAG_COMPOUND, pendingFluidNbt),
      },
    };
  };

  // Multi-region `{ regions }` support (array or named object map, or `circuit.regions`)
  const rawRegions = regions ?? circuit.regions ?? null;
  const regionList = [];
  if (Array.isArray(rawRegions) && rawRegions.length) {
    for (let i = 0; i < rawRegions.length; i++) {
      const r = rawRegions[i];
      if (!r || typeof r !== 'object') continue;
      regionList.push([String(r.name || `Region_${i + 1}`), { waterlogged: circuit.waterlogged, ...r }]);
    }
  } else if (rawRegions && typeof rawRegions === 'object' && !Array.isArray(rawRegions)) {
    for (const [rName, r] of Object.entries(rawRegions)) {
      if (!r || typeof r !== 'object') continue;
      regionList.push([String(rName), { waterlogged: circuit.waterlogged, ...r }]);
    }
  }

  const regionsNbt = {};
  let totalBlocks = 0;
  let totalVolume = 0;
  let encMinX = Infinity, encMinY = Infinity, encMinZ = Infinity;
  let encMaxX = -Infinity, encMaxY = -Infinity, encMaxZ = -Infinity;

  if (regionList.length > 0) {
    let gMinX = Infinity, gMinY = Infinity, gMinZ = Infinity;
    for (let i = 0; i < regionList.length; i++) {
      const blks = regionList[i][1]?.blocks || [];
      for (let j = 0; j < blks.length; j++) {
        const p = blks[j]?.pos;
        if (!p) continue;
        if (p[0] < gMinX) gMinX = p[0];
        if (p[1] < gMinY) gMinY = p[1];
        if (p[2] < gMinZ) gMinZ = p[2];
      }
    }
    const globalOrigin = Number.isFinite(gMinX) ? [gMinX, gMinY, gMinZ] : [0, 0, 0];
    for (let i = 0; i < regionList.length; i++) {
      const [rName, rSpec] = regionList[i];
      const built = buildRegionPayload(rSpec, [0, 0, 0], globalOrigin);
      regionsNbt[rName] = built.nbt;
      totalBlocks += built.totalBlocks;
      totalVolume += built.volume;
      encMinX = Math.min(encMinX, built.pos[0]);
      encMinY = Math.min(encMinY, built.pos[1]);
      encMinZ = Math.min(encMinZ, built.pos[2]);
      encMaxX = Math.max(encMaxX, built.pos[0] + built.size[0]);
      encMaxY = Math.max(encMaxY, built.pos[1] + built.size[1]);
      encMaxZ = Math.max(encMaxZ, built.pos[2] + built.size[2]);
    }
  } else {
    const litematicPos = resolveSchemOffset(circuit, weOffset, [0, 0, 0]);
    const built = buildRegionPayload(circuit, litematicPos);
    regionsNbt[cname] = built.nbt;
    totalBlocks = built.totalBlocks;
    totalVolume = built.volume;
    encMinX = built.pos[0]; encMinY = built.pos[1]; encMinZ = built.pos[2];
    encMaxX = built.pos[0] + built.size[0];
    encMaxY = built.pos[1] + built.size[1];
    encMaxZ = built.pos[2] + built.size[2];
  }

  const encX = Number.isFinite(encMinX) ? Math.max(1, encMaxX - encMinX) : 1;
  const encY = Number.isFinite(encMinY) ? Math.max(1, encMaxY - encMinY) : 1;
  const encZ = Number.isFinite(encMinZ) ? Math.max(1, encMaxZ - encMinZ) : 1;
  const regionCount = Object.keys(regionsNbt).length;

  const now = BigInt(Date.now());
  const root = {
    MinecraftDataVersion: tInt(4189),
    Version: tInt(7),
    SubVersion: tInt(1),
    Metadata: {
      Author: tStr('RSEngineMC Studio'),
      Description: tStr('Exported by RSEngineMC Studio'),
      EnclosingSize: { x: tInt(encX), y: tInt(encY), z: tInt(encZ) },
      Name: tStr(cname),
      RegionCount: tInt(regionCount),
      TimeCreated: tLong(now),
      TimeModified: tLong(now),
      TotalBlocks: tInt(totalBlocks),
      TotalVolume: tInt(totalVolume),
    },
    Regions: regionsNbt,
  };

  const w = new NbtWriter();
  w.header(TAG_COMPOUND, '');
  w.payload(TAG_COMPOUND, root);
  return await gzipBytes(w.finish());
}

// --- Sponge Schematic (.schem) v2/v3 Read & v2 Write ---
function decodeVarints(u8, expected) {
  const out = [];
  let i = 0;
  while (i < u8.length && out.length < expected) {
    let val = 0, shift = 0;
    while (i < u8.length) {
      const b = u8[i++];
      val |= (b & 0x7f) << shift;
      if (!(b & 0x80)) break;
      shift += 7;
    }
    out.push(val);
  }
  return out;
}

function encodeVarint(val, out) {
  while (true) {
    const b = val & 0x7f;
    val >>>= 7;
    if (val) out.push(b | 0x80);
    else { out.push(b); break; }
  }
}

export async function parseSchem(rawBytes, fallbackName = 'imported') {
  let { root } = await readNbt(rawBytes);
  if (root.Schematic && typeof root.Schematic === 'object') root = root.Schematic;
  const width = Number(root.Width || 0);
  const height = Number(root.Height || 0);
  const length = Number(root.Length || 0);
  const bsec = root.Blocks && typeof root.Blocks === 'object' ? root.Blocks : root;
  const palDict = bsec.Palette || {};
  const data = bsec.Data || bsec.BlockData || new Uint8Array();
  const blockEntities = bsec.BlockEntities || bsec.TileEntities || [];

  const invPal = new Map();
  for (const [st, pid] of Object.entries(palDict)) {
    const { name, props } = parseBlockstateString(st);
    invPal.set(Number(pid), fromMinecraftBlockstate(name, props));
  }
  const ids = decodeVarints(data, width * height * length);
  const blockMap = new Map();
  let idx = 0;
  for (let y = 0; y < height; y++) {
    for (let z = 0; z < length; z++) {
      for (let x = 0; x < width; x++) {
        const tpl = invPal.get(ids[idx++]);
        if (tpl) blockMap.set(`${x},${y},${z}`, { ...tpl, pos: [x, y, z] });
      }
    }
  }

  const inventories = [];
  for (const be of blockEntities) {
    const pos = Array.isArray(be.Pos) ? be.Pos : [be.x || 0, be.y || 0, be.z || 0];
    const blk = blockMap.get(`${pos[0]},${pos[1]},${pos[2]}`);
    if (blk) {
      const inv = extractInventory(be.Data || be, blk);
      if (inv) inventories.push({ pos: pos.map(Number), ...inv });
    }
  }
  const entities = [];
  const rawEntities = root.Entities || bsec.Entities || [];
  for (const re of rawEntities) {
    const ent = extractEntityFromNbt(re, 0, 0, 0);
    if (ent) entities.push(ent);
  }
  const pendingBlockTicks = [];
  for (const pt of bsec.BlockTicks || []) {
    if (!pt || typeof pt !== 'object') continue;
    const p = Array.isArray(pt.Pos) ? pt.Pos : [pt.x || 0, pt.y || 0, pt.z || 0];
    const entry = {
      pos: [Number(p[0] || 0), Number(p[1] || 0), Number(p[2] || 0)],
      block: stripNs(String(pt.Id || pt.Block || pt.i || 'stone')),
      time: Number(pt.Ticks ?? pt.Time ?? pt.t ?? 0),
      priority: Number(pt.Priority ?? pt.p ?? 0),
    };
    if (pt.SubTick !== undefined) entry.sub_tick = Number(pt.SubTick);
    pendingBlockTicks.push(entry);
  }
  const pendingFluidTicks = [];
  for (const ft of bsec.FluidTicks || []) {
    if (!ft || typeof ft !== 'object') continue;
    const p = Array.isArray(ft.Pos) ? ft.Pos : [ft.x || 0, ft.y || 0, ft.z || 0];
    const entry = {
      pos: [Number(p[0] || 0), Number(p[1] || 0), Number(p[2] || 0)],
      fluid: stripNs(String(ft.Id || ft.Fluid || ft.Block || ft.i || 'water')),
      time: Number(ft.Ticks ?? ft.Time ?? ft.t ?? 0),
      priority: Number(ft.Priority ?? ft.p ?? 0),
    };
    if (ft.SubTick !== undefined) entry.sub_tick = Number(ft.SubTick);
    pendingFluidTicks.push(entry);
  }
  const blocks = Array.from(blockMap.values());
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: String(root.Metadata?.Name || fallbackName), blocks, inputs, outputs };
  if (inventories.length) out.inventories = inventories;
  if (entities.length) out.entities = entities;
  if (pendingBlockTicks.length) out.pending_block_ticks = pendingBlockTicks;
  if (pendingFluidTicks.length) out.pending_fluid_ticks = pendingFluidTicks;
  // W19-UX1: Preserve Sponge v3 Biomes (Palette + varint Data) for lossless round-trip!
  if (root.Biomes && typeof root.Biomes === 'object' && root.Biomes.Palette) {
    const bPal = {};
    for (const [bName, bId] of Object.entries(root.Biomes.Palette)) {
      bPal[bName] = Number(bId);
    }
    const bRaw = root.Biomes.Data || new Uint8Array();
    const bIds = Array.from(decodeVarints(bRaw, width * height * length));
    out.biomes = { palette: bPal, data: bIds, width, height, length };
  }
  if (Array.isArray(root.Offset) && root.Offset.length >= 3) {
    const off = [Math.trunc(Number(root.Offset[0]) || 0), Math.trunc(Number(root.Offset[1]) || 0), Math.trunc(Number(root.Offset[2]) || 0)];
    if (off[0] !== 0 || off[1] !== 0 || off[2] !== 0) out.we_offset = off;
  }
  return out;
}

function resolveSchemOffset(circuit, weOffset, fallback) {
  if (Array.isArray(weOffset) && weOffset.length >= 3) {
    return [Math.trunc(Number(weOffset[0]) || 0), Math.trunc(Number(weOffset[1]) || 0), Math.trunc(Number(weOffset[2]) || 0)];
  }
  if (Array.isArray(circuit?.we_offset) && circuit.we_offset.length >= 3) {
    return [Math.trunc(Number(circuit.we_offset[0]) || 0), Math.trunc(Number(circuit.we_offset[1]) || 0), Math.trunc(Number(circuit.we_offset[2]) || 0)];
  }
  return fallback;
}

export async function exportSchemBytes(circuit, { version = 2, weOffset = null } = {}) {
  if (version === 3) return await exportSchemV3Bytes(circuit, { weOffset });
  const wlSet = buildWaterloggedSet(circuit);
  const blocks = (circuit.blocks || []).map((b) => applyWaterloggedToBlock(b, wlSet));
  let minX = 0, maxX = 0, minY = 0, maxY = 0, minZ = 0, maxZ = 0;
  if (blocks.length) {
    minX = Math.min(...blocks.map((b) => b.pos[0]));
    maxX = Math.max(...blocks.map((b) => b.pos[0]));
    minY = Math.min(...blocks.map((b) => b.pos[1]));
    maxY = Math.max(...blocks.map((b) => b.pos[1]));
    minZ = Math.min(...blocks.map((b) => b.pos[2]));
    maxZ = Math.max(...blocks.map((b) => b.pos[2]));
  }
  const width = maxX - minX + 1, height = maxY - minY + 1, length = maxZ - minZ + 1;
  const at = blockLookup(blocks);
  const posMap = new Map();
  for (const b of blocks) posMap.set(`${b.pos[0] - minX},${b.pos[1] - minY},${b.pos[2] - minZ}`, b);

  const pal = { 'minecraft:air': tInt(0) };
  let palCount = 1;
  const blockData = [];
  for (let y = 0; y < height; y++) {
    for (let z = 0; z < length; z++) {
      for (let x = 0; x < width; x++) {
        const blk = posMap.get(`${x},${y},${z}`);
        const st = blk ? toMinecraftBlockstate(blk, null, at) : 'minecraft:air';
        if (!(st in pal)) pal[st] = tInt(palCount++);
        encodeVarint(pal[st].value, blockData);
      }
    }
  }

  const blockEntities = collectBlockEntities(circuit, posMap, minX, minY, minZ).map(({ rx, ry, rz, teId, fields }) => ({
    Id: tStr(teId),
    Pos: tIntArr([rx, ry, rz]),
    ...fields,
  }));
  const schemEntities = [];
  for (const ent of exportableEntities(circuit)) {
    const built = entityToNbtData(ent, minX, minY, minZ);
    if (built) {
      schemEntities.push({
        Id: tStr(built.mcId),
        Pos: tList(TAG_DOUBLE, built.pos),
        ...built.data,
      });
    }
  }

  const schemOffset = resolveSchemOffset(circuit, weOffset, [minX, minY, minZ]);
  const root = {
    Version: tInt(2),
    DataVersion: tInt(4189),
    Width: tShort(width),
    Height: tShort(height),
    Length: tShort(length),
    Offset: tIntArr(schemOffset),
    PaletteMax: tInt(palCount),
    Palette: pal,
    BlockData: tByteArr(new Uint8Array(blockData)),
    ...(blockEntities.length ? { BlockEntities: tList(TAG_COMPOUND, blockEntities) } : {}),
    ...(schemEntities.length ? { Entities: tList(TAG_COMPOUND, schemEntities) } : {}),
    Metadata: {
      Name: tStr(circuit.name || 'rsenginemc'),
      Author: tStr('RSEngineMC Studio'),
    },
  };
  const w = new NbtWriter();
  w.header(TAG_COMPOUND, 'Schematic');
  w.payload(TAG_COMPOUND, root);
  return await gzipBytes(w.finish());
}

/** Export official Sponge Schematic v3 (.schem) with nested Blocks compound + BlockEntities.Data + Entities.Data + BlockTicks/FluidTicks. */
export async function exportSchemV3Bytes(circuit, { weOffset = null } = {}) {
  const wlSet = buildWaterloggedSet(circuit);
  const blocks = (circuit.blocks || []).map((b) => applyWaterloggedToBlock(b, wlSet));
  let minX = 0, maxX = 0, minY = 0, maxY = 0, minZ = 0, maxZ = 0;
  if (blocks.length) {
    minX = Math.min(...blocks.map((b) => b.pos[0]));
    maxX = Math.max(...blocks.map((b) => b.pos[0]));
    minY = Math.min(...blocks.map((b) => b.pos[1]));
    maxY = Math.max(...blocks.map((b) => b.pos[1]));
    minZ = Math.min(...blocks.map((b) => b.pos[2]));
    maxZ = Math.max(...blocks.map((b) => b.pos[2]));
  }
  const width = maxX - minX + 1, height = maxY - minY + 1, length = maxZ - minZ + 1;
  const at = blockLookup(blocks);
  const posMap = new Map();
  for (const b of blocks) posMap.set(`${b.pos[0] - minX},${b.pos[1] - minY},${b.pos[2] - minZ}`, b);

  const pal = { 'minecraft:air': tInt(0) };
  let palCount = 1;
  const blockData = [];
  for (let y = 0; y < height; y++) {
    for (let z = 0; z < length; z++) {
      for (let x = 0; x < width; x++) {
        const blk = posMap.get(`${x},${y},${z}`);
        const st = blk ? toMinecraftBlockstate(blk, null, at) : 'minecraft:air';
        if (!(st in pal)) pal[st] = tInt(palCount++);
        encodeVarint(pal[st].value, blockData);
      }
    }
  }

  const blockEntities = collectBlockEntities(circuit, posMap, minX, minY, minZ).map(({ rx, ry, rz, teId, fields }) => ({
    Id: tStr(teId),
    Pos: tIntArr([rx, ry, rz]),
    Data: fields,
  }));
  const schemEntities = [];
  for (const ent of exportableEntities(circuit)) {
    const built = entityToNbtData(ent, minX, minY, minZ);
    if (built) {
      schemEntities.push({
        Id: tStr(built.mcId),
        Pos: tList(TAG_DOUBLE, built.pos),
        Data: built.data,
      });
    }
  }

  const blockTicks = [];
  const seenBt = new Set();
  for (const pt of circuit.pending_block_ticks || []) {
    if (!pt || !Array.isArray(pt.pos) || pt.pos.length < 3) continue;
    const rx = Math.trunc(Number(pt.pos[0]) || 0) - minX;
    const ry = Math.trunc(Number(pt.pos[1]) || 0) - minY;
    const rz = Math.trunc(Number(pt.pos[2]) || 0) - minZ;
    let blkId = String(pt.block || pt.id || 'stone').trim();
    if (!blkId.includes(':')) blkId = `minecraft:${blkId}`;
    const tVal = Math.trunc(Number(pt.time ?? pt.delay ?? 1) || 0);
    const pVal = Math.trunc(Number(pt.priority ?? 0) || 0);
    const dkey = `${rx},${ry},${rz}|${tVal}|${pVal}|${blkId}`;
    if (seenBt.has(dkey)) continue;
    seenBt.add(dkey);
    const entry = { Pos: tIntArr([rx, ry, rz]), Id: tStr(blkId), Ticks: tInt(tVal), Priority: tInt(pVal) };
    if (pt.sub_tick !== undefined) entry.SubTick = tInt(Math.trunc(Number(pt.sub_tick) || 0));
    blockTicks.push(entry);
  }
  const fluidTicks = [];
  const seenFt = new Set();
  for (const ft of circuit.pending_fluid_ticks || []) {
    if (!ft || !Array.isArray(ft.pos) || ft.pos.length < 3) continue;
    const rx = Math.trunc(Number(ft.pos[0]) || 0) - minX;
    const ry = Math.trunc(Number(ft.pos[1]) || 0) - minY;
    const rz = Math.trunc(Number(ft.pos[2]) || 0) - minZ;
    let flId = String(ft.fluid || ft.id || 'water').trim();
    if (!flId.includes(':')) flId = `minecraft:${flId}`;
    const tVal = Math.trunc(Number(ft.time ?? ft.delay ?? 1) || 0);
    const pVal = Math.trunc(Number(ft.priority ?? 0) || 0);
    const dkey = `${rx},${ry},${rz}|${tVal}|${pVal}|${flId}`;
    if (seenFt.has(dkey)) continue;
    seenFt.add(dkey);
    const entry = { Pos: tIntArr([rx, ry, rz]), Id: tStr(flId), Ticks: tInt(tVal), Priority: tInt(pVal) };
    if (ft.sub_tick !== undefined) entry.SubTick = tInt(Math.trunc(Number(ft.sub_tick) || 0));
    fluidTicks.push(entry);
  }

  let biomesNbt = null;
  if (circuit.biomes && typeof circuit.biomes === 'object' && !Array.isArray(circuit.biomes) && circuit.biomes.palette && Array.isArray(circuit.biomes.data)) {
    const bPalNbt = {};
    for (const [bName, bId] of Object.entries(circuit.biomes.palette)) {
      bPalNbt[String(bName).includes(':') ? String(bName) : `minecraft:${bName}`] = tInt(Number(bId));
    }
    const totalVol = width * height * length;
    const bEncoded = [];
    for (let i = 0; i < totalVol; i++) {
      encodeVarint(Number(circuit.biomes.data[i] ?? 0), bEncoded);
    }
    biomesNbt = {
      Palette: bPalNbt,
      Data: tByteArr(new Uint8Array(bEncoded)),
    };
  } else if (Array.isArray(circuit.biomes) && circuit.biomes.length) {
    const bPalNbt = {};
    let nextBid = 0;
    const totalVol = width * height * length;
    const bEncoded = [];
    for (let i = 0; i < totalVol; i++) {
      const raw = String(circuit.biomes[i] ?? circuit.biomes[0] ?? 'minecraft:plains');
      const full = raw.includes(':') ? raw : `minecraft:${raw}`;
      if (bPalNbt[full] === undefined) bPalNbt[full] = tInt(nextBid++);
      encodeVarint(bPalNbt[full].value, bEncoded);
    }
    biomesNbt = {
      Palette: bPalNbt,
      Data: tByteArr(new Uint8Array(bEncoded)),
    };
  }

  const schemOffset = resolveSchemOffset(circuit, weOffset, [minX, minY, minZ]);
  const root = {
    Schematic: {
      Version: tInt(3),
      DataVersion: tInt(4189),
      Width: tShort(width),
      Height: tShort(height),
      Length: tShort(length),
      Offset: tIntArr(schemOffset),
      Blocks: {
        Palette: pal,
        Data: tByteArr(new Uint8Array(blockData)),
        ...(blockEntities.length ? { BlockEntities: tList(TAG_COMPOUND, blockEntities) } : {}),
        ...(blockTicks.length ? { BlockTicks: tList(TAG_COMPOUND, blockTicks) } : {}),
        ...(fluidTicks.length ? { FluidTicks: tList(TAG_COMPOUND, fluidTicks) } : {}),
      },
      ...(biomesNbt ? { Biomes: biomesNbt } : {}),
      ...(schemEntities.length ? { Entities: tList(TAG_COMPOUND, schemEntities) } : {}),
      Metadata: {
        Name: tStr(circuit.name || 'rsenginemc'),
        Author: tStr('RSEngineMC Studio'),
        Date: tLong(BigInt(Date.now())),
      },
    },
  };
  const w = new NbtWriter();
  w.header(TAG_COMPOUND, '');
  w.payload(TAG_COMPOUND, root);
  return await gzipBytes(w.finish());
}

export async function parseStructureNbt(rawBytes, fallbackName = 'imported') {
  const { root } = await readNbt(rawBytes);
  const convPal = (root.palette || []).map((e) => fromMinecraftBlockstate(e.Name || 'minecraft:air', e.Properties || {}));
  const blocks = [];
  const inventories = [];
  const entities = [];
  for (const b of root.blocks || []) {
    const tpl = convPal[Number(b.state || 0)];
    if (!tpl) continue;
    const pos = (b.pos || [0, 0, 0]).map(Number);
    const blk = { ...tpl, pos };
    blocks.push(blk);
    if (b.nbt) {
      const inv = extractInventory(b.nbt, blk);
      if (inv) inventories.push({ pos, ...inv });
    }
  }
  for (const re of root.entities || []) {
    const ent = extractEntityFromNbt(re, 0, 0, 0);
    if (ent) entities.push(ent);
  }
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: fallbackName, blocks, inputs, outputs };
  if (inventories.length) out.inventories = inventories;
  if (entities.length) out.entities = entities;
  return out;
}

function formatSnbtKey(k) {
  return /^[A-Za-z0-9_.+-]+$/.test(k) ? k : JSON.stringify(k);
}

function nbtToSnbt(val) {
  if (val === null || val === undefined) return '""';
  if (typeof val === 'object' && '__nbtType' in val) {
    const t = val.__nbtType;
    const v = val.value;
    switch (t) {
      case TAG_BYTE: return `${Math.trunc(Number(v) || 0)}b`;
      case TAG_SHORT: return `${Math.trunc(Number(v) || 0)}s`;
      case TAG_INT: return `${Math.trunc(Number(v) || 0)}`;
      case TAG_LONG: return `${BigInt(v).toString()}L`;
      case TAG_FLOAT: {
        const n = Number(v) || 0;
        return `${Number.isInteger(n) ? `${n}.0` : n}f`;
      }
      case TAG_DOUBLE: {
        const n = Number(v) || 0;
        return `${Number.isInteger(n) ? `${n}.0` : n}d`;
      }
      case TAG_STRING: return JSON.stringify(String(v ?? ''));
      case TAG_BYTE_ARRAY: return `[B;${Array.from(v || [], (x) => `${Math.trunc(Number(x) || 0)}b`).join(',')}]`;
      case TAG_INT_ARRAY: return `[I;${Array.from(v || [], (x) => `${Math.trunc(Number(x) || 0)}`).join(',')}]`;
      case TAG_LONG_ARRAY: return `[L;${Array.from(v || [], (x) => `${BigInt(x).toString()}L`).join(',')}]`;
      case TAG_LIST: {
        const items = (v?.items || []).map((it) => nbtToSnbt({ __nbtType: v.elemType, value: it }));
        return `[${items.join(',')}]`;
      }
      case TAG_COMPOUND: return nbtToSnbt(v);
      default: return JSON.stringify(String(v ?? ''));
    }
  }
  if (typeof val === 'string') return JSON.stringify(val);
  if (typeof val === 'boolean') return val ? '1b' : '0b';
  if (typeof val === 'number') return Number.isFinite(val) ? String(val) : '0';
  if (typeof val === 'bigint') return `${val.toString()}L`;
  if (Array.isArray(val)) return `[${val.map((it) => nbtToSnbt(it)).join(',')}]`;
  if (typeof val === 'object') {
    const entries = Object.entries(val).filter(([, v]) => v !== undefined && v !== null);
    return `{${entries.map(([k, v]) => `${formatSnbtKey(k)}:${nbtToSnbt(v)}`).join(',')}}`;
  }
  return '""';
}

function splitFillBox(x0, y0, z0, x1, y1, z1, maxVol = 32768) {
  const ax0 = Math.min(x0, x1), ax1 = Math.max(x0, x1);
  const ay0 = Math.min(y0, y1), ay1 = Math.max(y0, y1);
  const az0 = Math.min(z0, z1), az1 = Math.max(z0, z1);
  const limit = Math.max(1, Math.trunc(maxVol));
  const out = [];
  const stack = [[ax0, ay0, az0, ax1, ay1, az1]];
  while (stack.length) {
    const [bx0, by0, bz0, bx1, by1, bz1] = stack.pop();
    const dx = bx1 - bx0 + 1;
    const dy = by1 - by0 + 1;
    const dz = bz1 - bz0 + 1;
    if (dx * dy * dz <= limit) {
      out.push([[bx0, by0, bz0], [bx1, by1, bz1]]);
      continue;
    }
    if (dx >= dy && dx >= dz && dx > 1) {
      const mid = bx0 + Math.floor(dx / 2) - 1;
      stack.push([mid + 1, by0, bz0, bx1, by1, bz1]);
      stack.push([bx0, by0, bz0, mid, by1, bz1]);
    } else if (dz >= dy && dz > 1) {
      const mid = bz0 + Math.floor(dz / 2) - 1;
      stack.push([bx0, by0, mid + 1, bx1, by1, bz1]);
      stack.push([bx0, by0, bz0, bx1, by1, mid]);
    } else if (dy > 1) {
      const mid = by0 + Math.floor(dy / 2) - 1;
      stack.push([bx0, mid + 1, bz0, bx1, by1, bz1]);
      stack.push([bx0, by0, bz0, bx1, mid, bz1]);
    } else {
      out.push([[bx0, by0, bz0], [bx1, by1, bz1]]);
    }
  }
  return out;
}

function greedyFillBoxes(stateGrid) {
  const consumed = new Set();
  const boxes = [];
  const coords = Array.from(stateGrid.keys())
    .map((k) => {
      const [x, y, z] = k.split(',').map(Number);
      return { k, x, y, z };
    })
    .sort((a, b) => (a.y - b.y) || (a.z - b.z) || (a.x - b.x));

  for (const { k, x: x0, y: y0, z: z0 } of coords) {
    if (consumed.has(k)) continue;
    const st = stateGrid.get(k);
    let x1 = x0;
    while (true) {
      const nk = `${x1 + 1},${y0},${z0}`;
      if (consumed.has(nk) || stateGrid.get(nk) !== st) break;
      x1++;
    }
    let z1 = z0;
    while (true) {
      let ok = true;
      for (let x = x0; x <= x1; x++) {
        const nk = `${x},${y0},${z1 + 1}`;
        if (consumed.has(nk) || stateGrid.get(nk) !== st) { ok = false; break; }
      }
      if (!ok) break;
      z1++;
    }
    let y1 = y0;
    while (true) {
      let ok = true;
      for (let z = z0; z <= z1 && ok; z++) {
        for (let x = x0; x <= x1; x++) {
          const nk = `${x},${y1 + 1},${z}`;
          if (consumed.has(nk) || stateGrid.get(nk) !== st) { ok = false; break; }
        }
      }
      if (!ok) break;
      y1++;
    }
    for (let y = y0; y <= y1; y++) {
      for (let z = z0; z <= z1; z++) {
        for (let x = x0; x <= x1; x++) {
          consumed.add(`${x},${y},${z}`);
        }
      }
    }
    boxes.push([[x0, y0, z0], [x1, y1, z1], st]);
  }
  return boxes;
}

export function exportMcfunctionText(circuit, opts = {}) {
  const wlSet = buildWaterloggedSet(circuit);
  const blocks = (circuit.blocks || []).map((b) => applyWaterloggedToBlock(b, wlSet));
  if (!blocks.length) return `# RSEngineMC empty circuit\n`;
  const compressFill = Boolean(opts.compressFill ?? opts.compress_fill ?? false);
  const includeNbt = opts.includeNbt !== undefined ? Boolean(opts.includeNbt)
    : (opts.include_nbt !== undefined ? Boolean(opts.include_nbt) : true);
  const dataMerge = Boolean(opts.dataMerge ?? opts.data_merge ?? false);
  const absolute = Boolean(opts.absolute ?? false);
  const clearArea = opts.clearArea !== undefined ? Boolean(opts.clearArea)
    : (opts.clear_area !== undefined ? Boolean(opts.clear_area) : true);
  const rawPosOrigin = opts.positionedOrigin ?? opts.positioned_origin ?? null;
  const positionedOrigin = Array.isArray(rawPosOrigin) && rawPosOrigin.length >= 3
    ? rawPosOrigin.map((v) => Math.trunc(Number(v) || 0))
    : null;
  const origin = Array.isArray(opts.origin) && opts.origin.length >= 3
    ? opts.origin.map((v) => Math.trunc(Number(v) || 0))
    : [0, 0, 0];
  const [ox, oy, oz] = origin;
  const coordPrefix = absolute ? '' : '~';
  const cmdPrefix = (!absolute && positionedOrigin)
    ? `execute positioned ${positionedOrigin[0]} ${positionedOrigin[1]} ${positionedOrigin[2]} run `
    : '';
  const fmtPos = (x, y, z) => `${coordPrefix}${x} ${coordPrefix}${y} ${coordPrefix}${z}`;

  const minX = Math.min(...blocks.map((b) => b.pos[0]));
  const maxX = Math.max(...blocks.map((b) => b.pos[0]));
  const minY = Math.min(...blocks.map((b) => b.pos[1]));
  const maxY = Math.max(...blocks.map((b) => b.pos[1]));
  const minZ = Math.min(...blocks.map((b) => b.pos[2]));
  const maxZ = Math.max(...blocks.map((b) => b.pos[2]));

  const dx = maxX - minX;
  const dy = maxY - minY;
  const dz = maxZ - minZ;
  const lines = [
    `# RSEngineMC Studio export: ${circuit.name || 'circuit'}`,
    `# Size: ${dx + 1}x${dy + 1}x${dz + 1} (${blocks.length} blocks)`,
  ];

  // Chunk /fill commands so every fill region strictly satisfies Minecraft's <= 32,768 block limit!
  if (clearArea) {
    for (const [[cx0, cy0, cz0], [cx1, cy1, cz1]] of splitFillBox(ox, oy, oz, ox + dx, oy + dy, oz + dz, 32768)) {
      lines.push(`${cmdPrefix}fill ${fmtPos(cx0, cy0, cz0)} ${fmtPos(cx1, cy1, cz1)} minecraft:air`);
    }
  }

  const at = blockLookup(blocks);
  const posMap = new Map();
  for (const b of blocks) posMap.set(`${b.pos[0] - minX},${b.pos[1] - minY},${b.pos[2] - minZ}`, b);

  const beByRel = new Map();
  if (includeNbt) {
    for (const be of collectBlockEntities(circuit, posMap, minX, minY, minZ)) {
      const body = {};
      for (const [k, v] of Object.entries(be.fields || {})) {
        if (k !== 'id' && k !== 'Id' && k !== 'x' && k !== 'y' && k !== 'z' && k !== 'Pos') {
          body[k] = v;
        }
      }
      if (Object.keys(body).length) beByRel.set(be.key, { rx: be.rx, ry: be.ry, rz: be.rz, body });
    }
  }

  const emitInlineNbt = includeNbt && !dataMerge;
  const sortYzx = (a, b) => (a.pos[1] - b.pos[1]) || (a.pos[2] - b.pos[2]) || (a.pos[0] - b.pos[0]);
  const pass1 = blocks.filter((b) => !DEPENDENT_TYPES.has(b.type)).sort(sortYzx);
  const pass2 = blocks.filter((b) => DEPENDENT_TYPES.has(b.type)).sort(sortYzx);

  const emitSetblock = (b) => {
    const rxRel = b.pos[0] - minX, ryRel = b.pos[1] - minY, rzRel = b.pos[2] - minZ;
    const relKey = `${rxRel},${ryRel},${rzRel}`;
    const state = toMinecraftBlockstate(b, null, at);
    const beEntry = emitInlineNbt ? beByRel.get(relKey) : null;
    const snbtSuffix = beEntry ? nbtToSnbt(beEntry.body) : '';
    lines.push(`${cmdPrefix}setblock ${fmtPos(ox + rxRel, oy + ryRel, oz + rzRel)} ${state}${snbtSuffix}`);
  };

  if (compressFill) {
    const mergeable = new Map();
    const nbtPass1 = [];
    for (const b of pass1) {
      const rxRel = b.pos[0] - minX, ryRel = b.pos[1] - minY, rzRel = b.pos[2] - minZ;
      const relKey = `${rxRel},${ryRel},${rzRel}`;
      if (emitInlineNbt && beByRel.has(relKey)) {
        nbtPass1.push(b);
      } else {
        mergeable.set(relKey, toMinecraftBlockstate(b, null, at));
      }
    }
    for (const [[x0, y0, z0], [x1, y1, z1], st] of greedyFillBoxes(mergeable)) {
      for (const [[sx0, sy0, sz0], [sx1, sy1, sz1]] of splitFillBox(x0, y0, z0, x1, y1, z1, 32768)) {
        if (sx0 === sx1 && sy0 === sy1 && sz0 === sz1) {
          lines.push(`${cmdPrefix}setblock ${fmtPos(ox + sx0, oy + sy0, oz + sz0)} ${st}`);
        } else {
          lines.push(`${cmdPrefix}fill ${fmtPos(ox + sx0, oy + sy0, oz + sz0)} ${fmtPos(ox + sx1, oy + sy1, oz + sz1)} ${st}`);
        }
      }
    }
    for (const b of nbtPass1) emitSetblock(b);
    for (const b of pass2) emitSetblock(b);
  } else {
    for (const b of pass1) emitSetblock(b);
    for (const b of pass2) emitSetblock(b);
  }

  if (includeNbt && dataMerge && beByRel.size) {
    const sortedBes = Array.from(beByRel.values()).sort((a, b) => (a.ry - b.ry) || (a.rz - b.rz) || (a.rx - b.rx));
    for (const be of sortedBes) {
      lines.push(`${cmdPrefix}data merge block ${fmtPos(ox + be.rx, oy + be.ry, oz + be.rz)} ${nbtToSnbt(be.body)}`);
    }
  }

  if (includeNbt && Array.isArray(circuit.entities) && circuit.entities.length) {
    const fmtNum = (n) => Number(Number(n).toFixed(4));
    for (const ent of exportableEntities(circuit)) {
      const built = entityToNbtData(ent, minX, minY, minZ);
      if (!built) continue;
      const ex = fmtNum(ox + built.pos[0]);
      const ey = fmtNum(oy + built.pos[1]);
      const ez = fmtNum(oz + built.pos[2]);
      const entBody = {};
      for (const [k, v] of Object.entries(built.data || {})) {
        if (k !== 'id' && k !== 'Id' && k !== 'Pos') entBody[k] = v;
      }
      const snbtEnt = Object.keys(entBody).length ? ` ${nbtToSnbt(entBody)}` : '';
      lines.push(`${cmdPrefix}summon ${built.mcId} ${fmtPos(ex, ey, ez)}${snbtEnt}`);
    }
  }

  return lines.join('\n') + '\n';
}

export function splitMcfunction(text, maxLines = 10000, baseName = 'build', namespace = 'rsenginemc') {
  const limit = Math.max(1, Math.trunc(Number(maxLines) || 10000));
  const cleanBase = String(baseName || 'build').toLowerCase().replace(/[^a-z0-9_.-]/g, '_') || 'build';
  const cleanNs = String(namespace || 'rsenginemc').toLowerCase().replace(/[^a-z0-9_.-]/g, '_') || 'rsenginemc';
  const rawLines = String(text || '').split(/\r?\n/);
  const headers = [];
  const cmds = [];
  for (let i = 0; i < rawLines.length; i++) {
    const ln = rawLines[i];
    const trimmed = ln.trim();
    if (!trimmed) continue;
    if (trimmed.startsWith('#')) {
      if (cmds.length === 0) headers.push(ln);
    } else {
      cmds.push(ln);
    }
  }
  if (cmds.length <= limit) {
    const content = [...headers, ...cmds].join('\n') + '\n';
    return [{ name: cleanBase, filename: `${cleanBase}.mcfunction`, content, lineCount: cmds.length }];
  }
  const parts = [];
  const masterCmds = [...headers, `# Master entrypoint (${cmds.length} commands split into chunks of <= ${limit})`];
  let partIdx = 1;
  for (let off = 0; off < cmds.length; off += limit) {
    const slice = cmds.slice(off, off + limit);
    const pName = `${cleanBase}_part_${partIdx}`;
    const pContent = `# Part ${partIdx} (${slice.length} commands)\n` + slice.join('\n') + '\n';
    parts.push({ name: pName, filename: `${pName}.mcfunction`, content: pContent, lineCount: slice.length });
    masterCmds.push(`function ${cleanNs}:${pName}`);
    partIdx++;
  }
  return [
    { name: cleanBase, filename: `${cleanBase}.mcfunction`, content: masterCmds.join('\n') + '\n', lineCount: parts.length },
    ...parts,
  ];
}

export async function exportStructureNbtBytes(circuit) {
  const wlSet = buildWaterloggedSet(circuit);
  const blocks = (circuit.blocks || []).map((b) => applyWaterloggedToBlock(b, wlSet));
  let minX = 0, maxX = 0, minY = 0, maxY = 0, minZ = 0, maxZ = 0;
  if (blocks.length) {
    minX = Math.min(...blocks.map((b) => b.pos[0]));
    maxX = Math.max(...blocks.map((b) => b.pos[0]));
    minY = Math.min(...blocks.map((b) => b.pos[1]));
    maxY = Math.max(...blocks.map((b) => b.pos[1]));
    minZ = Math.min(...blocks.map((b) => b.pos[2]));
    maxZ = Math.max(...blocks.map((b) => b.pos[2]));
  }
  const sx = maxX - minX + 1, sy = maxY - minY + 1, sz = maxZ - minZ + 1;
  const at = blockLookup(blocks);
  const posMap = new Map();
  for (const b of blocks) posMap.set(`${b.pos[0] - minX},${b.pos[1] - minY},${b.pos[2] - minZ}`, b);
  const beMap = new Map();
  for (const be of collectBlockEntities(circuit, posMap, minX, minY, minZ)) {
    beMap.set(be.key, { id: tStr(be.teId), ...be.fields });
  }

  const palIdx = new Map();
  const palette = [];
  const nbtBlocks = [];

  for (const b of blocks) {
    const st = toMinecraftBlockstate(b, null, at);
    if (st === 'minecraft:air') continue;
    let pid = palIdx.get(st);
    if (pid === undefined) {
      pid = palette.length;
      palIdx.set(st, pid);
      const { name, props } = parseBlockstateString(st);
      const entry = { Name: tStr(name) };
      if (Object.keys(props).length) {
        const pObj = {};
        for (const [k, v] of Object.entries(props)) pObj[k] = tStr(v);
        entry.Properties = pObj;
      }
      palette.push(entry);
    }
    const rx = b.pos[0] - minX, ry = b.pos[1] - minY, rz = b.pos[2] - minZ;
    const beNbt = beMap.get(`${rx},${ry},${rz}`);
    const nb = {
      pos: tList(TAG_INT, [rx, ry, rz]),
      state: tInt(pid),
    };
    if (beNbt) nb.nbt = beNbt;
    nbtBlocks.push(nb);
  }

  const nbtEntities = [];
  for (const ent of exportableEntities(circuit)) {
    const built = entityToNbtData(ent, minX, minY, minZ);
    if (built) {
      nbtEntities.push({
        pos: tList(TAG_DOUBLE, built.pos),
        blockPos: tList(TAG_INT, built.pos.map((v) => Math.floor(v))),
        nbt: {
          id: tStr(built.mcId),
          Pos: tList(TAG_DOUBLE, built.pos),
          ...built.data,
        },
      });
    }
  }

  const root = {
    DataVersion: tInt(4189),
    size: tList(TAG_INT, [sx, sy, sz]),
    palette: tList(TAG_COMPOUND, palette),
    blocks: tList(TAG_COMPOUND, nbtBlocks),
    entities: tList(TAG_COMPOUND, nbtEntities),
  };
  const w = new NbtWriter();
  w.header(TAG_COMPOUND, '');
  w.payload(TAG_COMPOUND, root);
  return await gzipBytes(w.finish());
}

// --- Legacy MCEdit .schematic (1.12 numeric IDs + data -> 1.21.4 blockstate) ---
const LEGACY_COLORS = [
  'white', 'orange', 'magenta', 'light_blue', 'yellow', 'lime', 'pink', 'gray',
  'light_gray', 'cyan', 'purple', 'blue', 'brown', 'green', 'red', 'black',
];
const LEGACY_PLANKS = ['oak', 'spruce', 'birch', 'jungle', 'acacia', 'dark_oak'];
const LEGACY_DIODE_FACING = ['south', 'west', 'north', 'east']; // MC 1.12 repeater/comparator facing bits 0..3
const LEGACY_PISTON_FACING = ['down', 'up', 'north', 'south', 'west', 'east'];
const LEGACY_TORCH_FACING = { 1: 'east', 2: 'west', 3: 'south', 4: 'north' };
const LEGACY_STAIR_FACING = ['east', 'west', 'south', 'north'];
const LEGACY_CHEST_FACING = { 2: 'north', 3: 'south', 4: 'west', 5: 'east' };
const LEGACY_TRAPDOOR_FACING = ['north', 'south', 'west', 'east'];
const LEGACY_DOOR_FACING = ['east', 'south', 'west', 'north'];
const LEGACY_DOOR_TYPES = {
  64: 'oak_door', 71: 'iron_door', 193: 'spruce_door', 194: 'birch_door',
  195: 'jungle_door', 196: 'acacia_door', 197: 'dark_oak_door',
};
const LEGACY_GATE_TYPES = {
  107: 'oak_fence_gate', 183: 'spruce_fence_gate', 184: 'birch_fence_gate',
  185: 'jungle_fence_gate', 186: 'dark_oak_fence_gate', 187: 'acacia_fence_gate',
};

function legacyIdToBlock(id, data) {
  const d = data & 0x0f;
  if (id in LEGACY_DOOR_TYPES) {
    const dn = LEGACY_DOOR_TYPES[id];
    if (d & 8) {
      return fromMinecraftBlockstate(dn, { half: 'upper', hinge: (d & 1) ? 'right' : 'left', powered: String((d & 2) !== 0) });
    }
    return fromMinecraftBlockstate(dn, { half: 'lower', facing: LEGACY_DOOR_FACING[d & 3], open: String((d & 4) !== 0) });
  }
  if (id in LEGACY_GATE_TYPES) {
    return fromMinecraftBlockstate(LEGACY_GATE_TYPES[id], { facing: LEGACY_DIODE_FACING[d & 3], open: String((d & 4) !== 0) });
  }
  switch (id) {
    case 0: return null;
    case 1: return fromMinecraftBlockstate(['stone', 'granite', 'polished_granite', 'diorite', 'polished_diorite', 'andesite', 'polished_andesite'][d % 7]);
    case 2: return fromMinecraftBlockstate('grass_block');
    case 3: return fromMinecraftBlockstate(d === 2 ? 'podzol' : (d === 1 ? 'coarse_dirt' : 'dirt'));
    case 4: return fromMinecraftBlockstate('cobblestone');
    case 5: return fromMinecraftBlockstate(`${LEGACY_PLANKS[d % 6]}_planks`);
    case 7: return fromMinecraftBlockstate('bedrock');
    case 8: case 9: return fromMinecraftBlockstate('water', { level: String(d & 7) });
    case 10: case 11: return fromMinecraftBlockstate('lava', { level: String(d & 7) });
    case 12: return fromMinecraftBlockstate(d === 1 ? 'red_sand' : 'sand');
    case 13: return fromMinecraftBlockstate('gravel');
    case 17: return fromMinecraftBlockstate(`${LEGACY_PLANKS[d & 3]}_log`, { axis: ['y', 'x', 'z', 'y'][(d >> 2) & 3] });
    case 18: return fromMinecraftBlockstate(`${LEGACY_PLANKS[d & 3]}_leaves`);
    case 19: return fromMinecraftBlockstate((d & 1) ? 'wet_sponge' : 'sponge');
    case 20: return fromMinecraftBlockstate('glass');
    case 22: return fromMinecraftBlockstate('lapis_block');
    case 23: return fromMinecraftBlockstate('dispenser', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', triggered: String((d & 8) !== 0) });
    case 24: return fromMinecraftBlockstate('sandstone');
    case 25: return fromMinecraftBlockstate('note_block');
    case 26: return fromMinecraftBlockstate('red_bed', { facing: LEGACY_DIODE_FACING[d & 3], part: (d & 8) ? 'head' : 'foot' });
    case 27: return fromMinecraftBlockstate('powered_rail', { shape: LEGACY_RAIL_SHAPES[d & 7] || 'north_south', powered: String((d & 8) !== 0) });
    case 28: return fromMinecraftBlockstate('detector_rail', { shape: LEGACY_RAIL_SHAPES[d & 7] || 'north_south', powered: String((d & 8) !== 0) });
    case 29: return fromMinecraftBlockstate('sticky_piston', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', extended: String((d & 8) !== 0) });
    case 30: return fromMinecraftBlockstate('cobweb');
    case 33: return fromMinecraftBlockstate('piston', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', extended: String((d & 8) !== 0) });
    case 34: return fromMinecraftBlockstate('piston_head', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', type: (d & 8) ? 'sticky' : 'normal' });
    case 35: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_wool`);
    case 41: return fromMinecraftBlockstate('gold_block');
    case 42: return fromMinecraftBlockstate('iron_block');
    case 43: return fromMinecraftBlockstate('smooth_stone_slab', { type: 'double' });
    case 44: return fromMinecraftBlockstate(['smooth_stone_slab', 'sandstone_slab', 'oak_slab', 'cobblestone_slab', 'brick_slab', 'stone_brick_slab', 'nether_brick_slab', 'quartz_slab'][d & 7], { type: (d & 8) ? 'top' : 'bottom' });
    case 45: return fromMinecraftBlockstate('bricks');
    case 46: return fromMinecraftBlockstate('tnt');
    case 47: return fromMinecraftBlockstate('bookshelf');
    case 48: return fromMinecraftBlockstate('mossy_cobblestone');
    case 49: return fromMinecraftBlockstate('obsidian');
    case 50: return d === 5 || d === 0 ? fromMinecraftBlockstate('torch') : fromMinecraftBlockstate('wall_torch', { facing: LEGACY_TORCH_FACING[d] || 'east' });
    case 51: return fromMinecraftBlockstate('fire', { age: String(d) });
    case 52: return fromMinecraftBlockstate('spawner');
    case 53: return fromMinecraftBlockstate('oak_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 54: return fromMinecraftBlockstate('chest', { facing: LEGACY_CHEST_FACING[d] || 'north' });
    case 55: return fromMinecraftBlockstate('redstone_wire', { power: String(d) });
    case 57: return fromMinecraftBlockstate('diamond_block');
    case 58: return fromMinecraftBlockstate('crafting_table');
    case 59: return fromMinecraftBlockstate('wheat', { age: String(d & 7) });
    case 60: return fromMinecraftBlockstate('farmland', { moisture: String(d & 7) });
    case 61: case 62: return fromMinecraftBlockstate('furnace', { facing: LEGACY_CHEST_FACING[d] || 'north', lit: String(id === 62) });
    case 63: return fromMinecraftBlockstate('oak_sign', { rotation: String(d) });
    case 65: return fromMinecraftBlockstate('ladder', { facing: LEGACY_CHEST_FACING[d] || 'north' });
    case 66: return fromMinecraftBlockstate('rail', { shape: LEGACY_RAIL_SHAPES[d] || 'north_south' });
    case 67: return fromMinecraftBlockstate('cobblestone_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 68: return fromMinecraftBlockstate('oak_wall_sign', { facing: LEGACY_CHEST_FACING[d] || 'north' });
    case 69: {
      const m = d & 7;
      const pw = String((d & 8) !== 0);
      if (m === 5 || m === 6) return fromMinecraftBlockstate('lever', { face: 'floor', powered: pw });
      if (m === 0 || m === 7) return fromMinecraftBlockstate('lever', { face: 'ceiling', powered: pw });
      return fromMinecraftBlockstate('lever', { face: 'wall', facing: LEGACY_TORCH_FACING[m] || 'east', powered: pw });
    }
    case 70: return fromMinecraftBlockstate('stone_pressure_plate', { powered: String(d > 0) });
    case 72: return fromMinecraftBlockstate('oak_pressure_plate', { powered: String(d > 0) });
    case 73: case 74: {
      const ore = fromMinecraftBlockstate('redstone_ore', { lit: String(id === 74) });
      if (ore && id === 74) ore.lit = true;
      return ore;
    }
    case 75: case 76: {
      const lit = String(id === 76);
      if (d === 5 || d === 0) return fromMinecraftBlockstate('redstone_torch', { lit });
      return fromMinecraftBlockstate('redstone_wall_torch', { facing: LEGACY_TORCH_FACING[d] || 'east', lit });
    }
    case 77: case 143: {
      const m = d & 7;
      const pw = String((d & 8) !== 0);
      const nm = id === 77 ? 'stone_button' : 'oak_button';
      if (m === 5) return fromMinecraftBlockstate(nm, { face: 'floor', powered: pw });
      if (m === 0) return fromMinecraftBlockstate(nm, { face: 'ceiling', powered: pw });
      return fromMinecraftBlockstate(nm, { face: 'wall', facing: LEGACY_TORCH_FACING[m] || 'east', powered: pw });
    }
    case 79: return fromMinecraftBlockstate('ice');
    case 80: return fromMinecraftBlockstate('snow_block');
    case 81: return fromMinecraftBlockstate('cactus', { age: String(d) });
    case 83: return fromMinecraftBlockstate('sugar_cane', { age: String(d) });
    case 84: return fromMinecraftBlockstate('jukebox', { has_record: String(d > 0) });
    case 85: return fromMinecraftBlockstate('oak_fence');
    case 87: return fromMinecraftBlockstate('netherrack');
    case 88: return fromMinecraftBlockstate('soul_sand');
    case 89: return fromMinecraftBlockstate('glowstone');
    case 90: return fromMinecraftBlockstate('nether_portal', { axis: d === 2 ? 'z' : 'x' });
    case 93: case 94: return fromMinecraftBlockstate('repeater', { facing: LEGACY_DIODE_FACING[d & 3], delay: String(((d >> 2) & 3) + 1), powered: String(id === 94) });
    case 95: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_stained_glass`);
    case 96: case 167: return fromMinecraftBlockstate(id === 167 ? 'iron_trapdoor' : 'oak_trapdoor', {
      facing: LEGACY_TRAPDOOR_FACING[d & 3],
      open: String((d & 4) !== 0),
      half: (d & 8) ? 'top' : 'bottom',
    });
    case 98: return fromMinecraftBlockstate(['stone_bricks', 'mossy_stone_bricks', 'cracked_stone_bricks', 'chiseled_stone_bricks'][d & 3]);
    case 101: return fromMinecraftBlockstate('iron_bars');
    case 102: return fromMinecraftBlockstate('glass_pane');
    case 108: return fromMinecraftBlockstate('brick_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 109: return fromMinecraftBlockstate('stone_brick_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 112: return fromMinecraftBlockstate('nether_bricks');
    case 115: return fromMinecraftBlockstate('nether_wart', { age: String(d & 3) });
    case 116: return fromMinecraftBlockstate('enchanting_table');
    case 117: return fromMinecraftBlockstate('brewing_stand', {
      has_bottle_0: String((d & 1) !== 0),
      has_bottle_1: String((d & 2) !== 0),
      has_bottle_2: String((d & 4) !== 0),
    });
    case 118: {
      const lvl = d & 3;
      return fromMinecraftBlockstate(lvl > 0 ? 'water_cauldron' : 'cauldron', lvl > 0 ? { level: String(lvl) } : {});
    }
    case 119: return fromMinecraftBlockstate('end_portal');
    case 120: return fromMinecraftBlockstate('end_portal_frame', {
      facing: LEGACY_DIODE_FACING[d & 3],
      eye: String((d & 4) !== 0),
    });
    case 121: return fromMinecraftBlockstate('end_stone');
    case 122: return fromMinecraftBlockstate('dragon_egg');
    case 123: case 124: return fromMinecraftBlockstate('redstone_lamp', { lit: String(id === 124) });
    case 125: return fromMinecraftBlockstate(`${LEGACY_PLANKS[d % 6]}_slab`, { type: 'double' });
    case 126: return fromMinecraftBlockstate(`${LEGACY_PLANKS[d & 7] || 'oak'}_slab`, { type: (d & 8) ? 'top' : 'bottom' });
    case 130: return fromMinecraftBlockstate('ender_chest', { facing: LEGACY_CHEST_FACING[d] || 'north' });
    case 131: return fromMinecraftBlockstate('tripwire_hook', {
      facing: LEGACY_DIODE_FACING[d & 3],
      attached: String((d & 4) !== 0),
      powered: String((d & 8) !== 0),
    });
    case 132: return fromMinecraftBlockstate('tripwire', { powered: String((d & 1) !== 0), attached: String((d & 4) !== 0), disarmed: String((d & 8) !== 0) });
    case 133: return fromMinecraftBlockstate('emerald_block');
    case 137: case 210: case 211: {
      const cbNm = id === 210 ? 'repeating_command_block' : (id === 211 ? 'chain_command_block' : 'command_block');
      return fromMinecraftBlockstate(cbNm, { facing: LEGACY_PISTON_FACING[d & 7] || 'north', conditional: String((d & 8) !== 0) });
    }
    case 138: return fromMinecraftBlockstate('beacon');
    case 141: return fromMinecraftBlockstate('carrots', { age: String(d & 7) });
    case 142: return fromMinecraftBlockstate('potatoes', { age: String(d & 7) });
    case 145: return fromMinecraftBlockstate('anvil', { facing: LEGACY_DIODE_FACING[d & 3] });
    case 146: return fromMinecraftBlockstate('trapped_chest', { facing: LEGACY_CHEST_FACING[d] || 'north' });
    case 147: return fromMinecraftBlockstate('light_weighted_pressure_plate', { power: String(d) });
    case 148: return fromMinecraftBlockstate('heavy_weighted_pressure_plate', { power: String(d) });
    case 149: case 150: return fromMinecraftBlockstate('comparator', { facing: LEGACY_DIODE_FACING[d & 3], mode: (d & 4) ? 'subtract' : 'compare', powered: String(id === 150 || (d & 8) !== 0) });
    case 151: return fromMinecraftBlockstate('daylight_detector', { inverted: 'false', power: String(d) });
    case 152: return fromMinecraftBlockstate('redstone_block');
    case 154: return fromMinecraftBlockstate('hopper', { facing: LEGACY_PISTON_FACING[d & 7] || 'down', enabled: String((d & 8) === 0) });
    case 155: return fromMinecraftBlockstate('quartz_block');
    case 157: return fromMinecraftBlockstate('activator_rail', { shape: LEGACY_RAIL_SHAPES[d & 7] || 'north_south', powered: String((d & 8) !== 0) });
    case 158: return fromMinecraftBlockstate('dropper', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', triggered: String((d & 8) !== 0) });
    case 159: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_terracotta`);
    case 160: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_stained_glass_pane`);
    case 162: return fromMinecraftBlockstate(`${(d & 1) ? 'dark_oak' : 'acacia'}_log`, { axis: ['y', 'x', 'z', 'y'][(d >> 2) & 3] });
    case 165: return fromMinecraftBlockstate('slime_block');
    case 168: return fromMinecraftBlockstate('prismarine');
    case 169: return fromMinecraftBlockstate('sea_lantern');
    case 170: return fromMinecraftBlockstate('hay_block');
    case 171: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_carpet`);
    case 172: return fromMinecraftBlockstate('terracotta');
    case 173: return fromMinecraftBlockstate('coal_block');
    case 174: return fromMinecraftBlockstate('packed_ice');
    case 178: return fromMinecraftBlockstate('daylight_detector', { inverted: 'true', power: String(d) });
    case 198: return fromMinecraftBlockstate('end_rod', { facing: LEGACY_PISTON_FACING[d & 7] || 'up' });
    case 199: return fromMinecraftBlockstate('chorus_plant');
    case 200: return fromMinecraftBlockstate('chorus_flower', { age: String(Math.min(5, d)) });
    case 206: return fromMinecraftBlockstate('end_stone_bricks');
    case 207: return fromMinecraftBlockstate('beetroots', { age: String(d & 3) });
    case 212: return fromMinecraftBlockstate('frosted_ice', { age: String(d & 3) });
    case 213: return fromMinecraftBlockstate('magma_block');
    case 216: return fromMinecraftBlockstate('bone_block', { axis: ['y', 'x', 'z', 'y'][(d >> 2) & 3] });
    case 218: return fromMinecraftBlockstate('observer', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', powered: String((d & 8) !== 0) });
    case 251: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_concrete`);
    case 252: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_concrete_powder`);
    default:
      if (id >= 219 && id <= 234) return fromMinecraftBlockstate(`${LEGACY_COLORS[id - 219]}_shulker_box`, { facing: LEGACY_PISTON_FACING[d & 7] || 'up' });
      if (id >= 235 && id <= 250) return fromMinecraftBlockstate(`${LEGACY_COLORS[id - 235]}_glazed_terracotta`, { facing: LEGACY_DIODE_FACING[d & 3] });
      if (id > 255) return { type: 'stone', props: { legacy_id: String(id), legacy_data: String(d) } };
      return fromMinecraftBlockstate('stone');
  }
}

export async function parseLegacySchematic(rawBytes, fallbackName = 'imported') {
  const { root } = await readNbt(rawBytes);
  const width = Number(root.Width || 0);
  const height = Number(root.Height || 0);
  const length = Number(root.Length || 0);
  const blockIds = root.Blocks instanceof Uint8Array ? root.Blocks : new Uint8Array(root.Blocks || []);
  const blockData = root.Data instanceof Uint8Array ? root.Data : new Uint8Array(root.Data || []);
  const addBlocks = root.AddBlocks instanceof Uint8Array ? root.AddBlocks : null;
  const blockMap = new Map();

  let idx = 0;
  for (let y = 0; y < height; y++) {
    for (let z = 0; z < length; z++) {
      for (let x = 0; x < width; x++) {
        let bid = blockIds[idx] || 0;
        if (addBlocks && (idx >> 1) < addBlocks.length) {
          const b = addBlocks[idx >> 1] || 0;
          bid |= ((idx & 1) === 0 ? (b & 0x0f) : ((b >> 4) & 0x0f)) << 8;
        }
        const dat = blockData[idx] || 0;
        idx++;
        const tpl = legacyIdToBlock(bid, dat);
        if (tpl) blockMap.set(`${x},${y},${z}`, { ...tpl, pos: [x, y, z] });
      }
    }
  }
  const inventories = [];
  for (const te of root.TileEntities || []) {
    const pos = [Number(te.x || 0), Number(te.y || 0), Number(te.z || 0)];
    const blk = blockMap.get(pos.join(','));
    if (blk) {
      const inv = extractInventory(te, blk);
      if (inv) inventories.push({ pos, ...inv });
    }
  }
  const hasWeOrigin = ('WEOriginX' in root) || ('WEOriginY' in root) || ('WEOriginZ' in root);
  const weOrigin = [Number(root.WEOriginX || 0), Number(root.WEOriginY || 0), Number(root.WEOriginZ || 0)];
  const inBounds = (px, py, pz) => px >= -1 && px <= width + 1 && py >= -1 && py <= height + 1 && pz >= -1 && pz <= length + 1;
  const entities = [];
  for (const rawEnt of root.Entities || []) {
    if (!rawEnt || typeof rawEnt !== 'object') continue;
    let ox = 0, oy = 0, oz = 0;
    const ep = rawEnt.Pos;
    if (hasWeOrigin && Array.isArray(ep) && ep.length >= 3) {
      const epx = Number(ep[0]), epy = Number(ep[1]), epz = Number(ep[2]);
      if (!inBounds(epx, epy, epz) && inBounds(epx - weOrigin[0], epy - weOrigin[1], epz - weOrigin[2])) {
        ox = -weOrigin[0]; oy = -weOrigin[1]; oz = -weOrigin[2];
      }
    }
    const ent = extractEntityFromNbt(rawEnt, ox, oy, oz);
    if (ent) entities.push(ent);
  }
  const blocks = Array.from(blockMap.values());
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: fallbackName, blocks, inputs, outputs };
  if (inventories.length) out.inventories = inventories;
  if (entities.length) out.entities = entities;
  if (('WEOffsetX' in root) || ('WEOffsetY' in root) || ('WEOffsetZ' in root)) {
    out.we_offset = [
      Math.trunc(Number(root.WEOffsetX || 0)),
      Math.trunc(Number(root.WEOffsetY || 0)),
      Math.trunc(Number(root.WEOffsetZ || 0)),
    ];
  }
  return out;
}

/** Zero-dependency Minecraft SNBT parser (`{Items:[{id:"minecraft:diamond",Count:1b}],Glowing:1b}`). */
function parseSnbt(input) {
  const s = String(input || '').trim();
  if (!s) return null;
  let i = 0;
  const n = s.length;
  const skipWs = () => { while (i < n && /\s/.test(s[i])) i++; };

  const readString = (quote) => {
    i++; // opening quote
    let out = '';
    while (i < n) {
      const ch = s[i++];
      if (ch === '\\' && i < n) {
        const esc = s[i++];
        if (esc === 'n') out += '\n';
        else if (esc === 't') out += '\t';
        else out += esc;
      } else if (ch === quote) {
        return out;
      } else {
        out += ch;
      }
    }
    return out;
  };

  const readKeyUnquoted = () => {
    const start = i;
    while (i < n && /[A-Za-z0-9_.+-]/.test(s[i])) i++;
    return s.slice(start, i);
  };

  const readValUnquoted = () => {
    const start = i;
    while (i < n && /[A-Za-z0-9_.:+-]/.test(s[i])) i++;
    return s.slice(start, i);
  };

  const parseValue = () => {
    skipWs();
    if (i >= n) return null;
    const ch = s[i];
    if (ch === '{') return parseCompound();
    if (ch === '[') return parseList();
    if (ch === '"' || ch === "'") return readString(ch);
    const tok = readValUnquoted();
    if (!tok) return null;
    if (tok === 'true') return 1;
    if (tok === 'false') return 0;
    const numM = /^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)[bBsSlLfFdD]?$/.exec(tok);
    if (numM) return Number(numM[1]);
    return tok;
  };

  const parseCompound = () => {
    const obj = {};
    i++; // '{'
    skipWs();
    while (i < n && s[i] !== '}') {
      skipWs();
      let key;
      if (s[i] === '"' || s[i] === "'") key = readString(s[i]);
      else key = readKeyUnquoted();
      skipWs();
      if (s[i] === ':') i++;
      const val = parseValue();
      if (key) obj[key] = val;
      skipWs();
      if (s[i] === ',') i++;
      skipWs();
    }
    if (s[i] === '}') i++;
    return obj;
  };

  const parseList = () => {
    const arr = [];
    i++; // '['
    skipWs();
    // Handle typed arrays [I; ...], [B; ...], [L; ...]
    if (i + 1 < n && (s[i] === 'B' || s[i] === 'I' || s[i] === 'L') && s[i + 1] === ';') {
      i += 2;
      skipWs();
    }
    while (i < n && s[i] !== ']') {
      arr.push(parseValue());
      skipWs();
      if (s[i] === ',') i++;
      skipWs();
    }
    if (s[i] === ']') i++;
    return arr;
  };

  try {
    return parseValue();
  } catch {
    return null;
  }
}

function splitBlockstateAndSnbt(rawSpec) {
  const s = String(rawSpec || '').trim();
  let inBracket = false;
  let braceIdx = -1;
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if (ch === '[') inBracket = true;
    else if (ch === ']') inBracket = false;
    else if (ch === '{' && !inBracket) {
      braceIdx = i;
      break;
    }
  }
  if (braceIdx < 0) return { blockstate: s, snbt: null };
  return {
    blockstate: s.slice(0, braceIdx),
    snbt: parseSnbt(s.slice(braceIdx)),
  };
}

function mcfuncSkipWs(line, idx) {
  while (idx < line.length && /\s/.test(line[idx])) idx++;
  return idx;
}

function mcfuncReadToken(line, idx) {
  idx = mcfuncSkipWs(line, idx);
  const start = idx;
  while (idx < line.length && !/\s/.test(line[idx])) idx++;
  return [line.slice(start, idx), idx];
}

function mcfuncParseCoord(tok) {
  const s = String(tok || '0').trim();
  if (!s) return [0, false];
  const isRel = s[0] === '~' || s[0] === '^';
  const rest = isRel ? s.slice(1) : s;
  if (!rest) return [0, isRel];
  const v = parseFloat(rest);
  return [Number.isFinite(v) ? v : 0, isRel];
}

function mcfuncReadBlockSpec(line, idx) {
  idx = mcfuncSkipWs(line, idx);
  const start = idx;
  let bracketDepth = 0;
  let braceDepth = 0;
  let inQuote = '';
  while (idx < line.length) {
    const ch = line[idx];
    if (inQuote) {
      if (ch === '\\' && idx + 1 < line.length) { idx += 2; continue; }
      if (ch === inQuote) inQuote = '';
      idx++;
      continue;
    }
    if (ch === '"' || ch === "'") { inQuote = ch; idx++; continue; }
    if (ch === '[') bracketDepth++;
    else if (ch === ']' && bracketDepth > 0) bracketDepth--;
    else if (ch === '{') braceDepth++;
    else if (ch === '}' && braceDepth > 0) braceDepth--;
    else if (/\s/.test(ch) && bracketDepth === 0 && braceDepth === 0) break;
    idx++;
  }
  const rawSpec = line.slice(start, idx);
  const { blockstate, snbt } = splitBlockstateAndSnbt(rawSpec);
  const { name, props } = parseBlockstateString(blockstate);
  return { name, props, snbt, nextIdx: idx };
}

function mcfuncBlockMatchesFilter(existingBlk, filterId, filterProps) {
  const want = stripNs(String(filterId || ''));
  if (!want) return false;
  if (want === 'air' || want === 'cave_air' || want === 'void_air') return !existingBlk;
  if (!existingBlk) return false;
  const { name: curName, props: curProps } = parseBlockstateString(toMinecraftBlockstate(existingBlk));
  if (stripNs(curName) !== want) return false;
  for (const [k, v] of Object.entries(filterProps || {})) {
    if (String(curProps[k] ?? '') !== String(v)) return false;
  }
  return true;
}

export function parseMcfunctionText(text, fallbackName = 'imported_fn') {
  const blockMap = new Map();
  const invMap = new Map();
  const entities = [];

  const applyBlockSnbt = (x, y, z, snbtObj) => {
    if (!snbtObj || typeof snbtObj !== 'object') return;
    const bKey = `${x},${y},${z}`;
    const blk = blockMap.get(bKey);
    if (!blk) return;
    const inv = extractInventory(snbtObj, blk);
    if (inv) {
      invMap.set(bKey, { pos: [x, y, z], ...inv });
    } else if (Array.isArray(snbtObj.Items) && snbtObj.Items.length === 0) {
      invMap.delete(bKey);
    } else if (blk.block_entity) {
      blk.block_entity = { ...blk.block_entity };
    }
  };

  const placeBlock = (x, y, z, tpl, snbt) => {
    const bKey = `${x},${y},${z}`;
    if (tpl) {
      const blk = { ...tpl, pos: [x, y, z] };
      if (tpl.props && typeof tpl.props === 'object') blk.props = { ...tpl.props };
      blockMap.set(bKey, blk);
      invMap.delete(bKey);
      if (snbt) applyBlockSnbt(x, y, z, snbt);
    } else {
      blockMap.delete(bKey);
      invMap.delete(bKey);
    }
  };

  for (const rawLine of String(text || '').split(/\r?\n/)) {
    const line = rawLine.trim().replace(/^\/+/, '').trim();
    if (!line || line.startsWith('#')) continue;

    let [verb, idx] = mcfuncReadToken(line, 0);
    let verbLow = verb.toLowerCase();
    let execOx = 0, execOy = 0, execOz = 0;

    if (verbLow === 'execute') {
      let foundRun = false;
      while (idx < line.length) {
        let sub;
        [sub, idx] = mcfuncReadToken(line, idx);
        const subLow = sub.toLowerCase();
        if (!subLow) break;
        if (subLow === 'run') {
          [verb, idx] = mcfuncReadToken(line, idx);
          verbLow = verb.toLowerCase();
          foundRun = true;
          break;
        }
        if (subLow === 'positioned') {
          let tx, ty, tz;
          [tx, idx] = mcfuncReadToken(line, idx);
          [ty, idx] = mcfuncReadToken(line, idx);
          [tz, idx] = mcfuncReadToken(line, idx);
          if (!tx || !ty || !tz) break;
          const [pxv, pxRel] = mcfuncParseCoord(tx);
          const [pyv, pyRel] = mcfuncParseCoord(ty);
          const [pzv, pzRel] = mcfuncParseCoord(tz);
          execOx = pxRel ? execOx + pxv : pxv;
          execOy = pyRel ? execOy + pyv : pyv;
          execOz = pzRel ? execOz + pzv : pzv;
        } else if (subLow === 'align') {
          let axes;
          [axes, idx] = mcfuncReadToken(line, idx);
          if (axes.includes('x')) execOx = Math.floor(execOx);
          if (axes.includes('y')) execOy = Math.floor(execOy);
          if (axes.includes('z')) execOz = Math.floor(execOz);
        } else {
          break;
        }
      }
      if (!foundRun) continue;
    }

    if (verbLow === 'setblock') {
      let tx, ty, tz;
      [tx, idx] = mcfuncReadToken(line, idx);
      [ty, idx] = mcfuncReadToken(line, idx);
      [tz, idx] = mcfuncReadToken(line, idx);
      if (!tx || !ty || !tz) continue;
      const [xv, xRel] = mcfuncParseCoord(tx);
      const [yv, yRel] = mcfuncParseCoord(ty);
      const [zv, zRel] = mcfuncParseCoord(tz);
      const x = Math.floor(xRel ? execOx + xv : xv);
      const y = Math.floor(yRel ? execOy + yv : yv);
      const z = Math.floor(zRel ? execOz + zv : zv);
      const spec = mcfuncReadBlockSpec(line, idx);
      idx = spec.nextIdx;
      const [modeTok] = mcfuncReadToken(line, idx);
      const mode = (modeTok || 'replace').toLowerCase();
      if (mode === 'keep' && blockMap.has(`${x},${y},${z}`)) continue;
      const tpl = fromMinecraftBlockstate(spec.name, spec.props);
      placeBlock(x, y, z, tpl, spec.snbt);
      continue;
    }

    if (verbLow === 'data') {
      let sub1, sub2;
      [sub1, idx] = mcfuncReadToken(line, idx);
      [sub2, idx] = mcfuncReadToken(line, idx);
      if (sub1.toLowerCase() === 'merge' && sub2.toLowerCase() === 'block') {
        let tx, ty, tz;
        [tx, idx] = mcfuncReadToken(line, idx);
        [ty, idx] = mcfuncReadToken(line, idx);
        [tz, idx] = mcfuncReadToken(line, idx);
        if (!tx || !ty || !tz) continue;
        const [xv, xRel] = mcfuncParseCoord(tx);
        const [yv, yRel] = mcfuncParseCoord(ty);
        const [zv, zRel] = mcfuncParseCoord(tz);
        const x = Math.floor(xRel ? execOx + xv : xv);
        const y = Math.floor(yRel ? execOy + yv : yv);
        const z = Math.floor(zRel ? execOz + zv : zv);
        idx = mcfuncSkipWs(line, idx);
        if (idx < line.length && line[idx] === '{') {
          const snbt = parseSnbt(line.slice(idx));
          if (snbt) applyBlockSnbt(x, y, z, snbt);
        }
      }
      continue;
    }

    if (verbLow === 'summon') {
      let entId;
      [entId, idx] = mcfuncReadToken(line, idx);
      if (!entId) continue;
      idx = mcfuncSkipWs(line, idx);
      let ex = execOx, ey = execOy, ez = execOz;
      let snbt = {};
      if (idx < line.length) {
        if (line[idx] === '{') {
          snbt = parseSnbt(line.slice(idx)) || {};
        } else {
          let tx, ty, tz;
          [tx, idx] = mcfuncReadToken(line, idx);
          [ty, idx] = mcfuncReadToken(line, idx);
          [tz, idx] = mcfuncReadToken(line, idx);
          const [xv, xRel] = mcfuncParseCoord(tx);
          const [yv, yRel] = mcfuncParseCoord(ty);
          const [zv, zRel] = mcfuncParseCoord(tz);
          ex = xRel ? execOx + xv : xv;
          ey = yRel ? execOy + yv : yv;
          ez = zRel ? execOz + zv : zv;
          idx = mcfuncSkipWs(line, idx);
          if (idx < line.length && line[idx] === '{') {
            snbt = parseSnbt(line.slice(idx)) || {};
          }
        }
      }
      const parsed = extractEntityFromNbt({ id: entId, Pos: [ex, ey, ez], ...snbt }, 0, 0, 0);
      if (parsed) entities.push(parsed);
      continue;
    }

    if (verbLow === 'kill') {
      let selTok;
      [selTok, idx] = mcfuncReadToken(line, idx);
      const sel = String(selTok || '@e').trim();
      if (sel.startsWith('@e')) {
        const argM = /^@e\[([^\]]*)\]$/.exec(sel);
        if (!argM) {
          entities.length = 0;
        } else {
          const filters = [];
          for (const part of argM[1].split(',')) {
            const eq = part.indexOf('=');
            if (eq < 0) continue;
            const fk = part.slice(0, eq).trim().toLowerCase();
            const fv = part.slice(eq + 1).trim();
            filters.push([fk, fv]);
          }
          const box = { x: execOx, y: execOy, z: execOz, dx: null, dy: null, dz: null };
          for (const [fk, fv] of filters) {
            if (fk === 'x' || fk === 'y' || fk === 'z' || fk === 'dx' || fk === 'dy' || fk === 'dz') {
              const nv = parseFloat(fv);
              if (Number.isFinite(nv)) box[fk] = nv;
            }
          }
          const matchesSelector = (ent) => {
            const entId = ent.type === 'mob' ? String(ent.mob || '') : String(ent.type || '');
            const [px, py, pz] = ent.pos || [0, 0, 0];
            for (const [fk, fv] of filters) {
              if (fk === 'type') {
                const neg = fv.startsWith('!');
                const want = stripNs(neg ? fv.slice(1) : fv).toLowerCase();
                const hit = entId.toLowerCase() === want;
                if (neg ? hit : !hit) return false;
              } else if (fk === 'name') {
                const neg = fv.startsWith('!');
                const want = (neg ? fv.slice(1) : fv).replace(/^["']|["']$/g, '');
                const hit = String(ent.custom_name || '') === want;
                if (neg ? hit : !hit) return false;
              } else if (fk === 'distance') {
                const dist = Math.hypot(px - box.x, py - box.y, pz - box.z);
                if (fv.includes('..')) {
                  const [loS, hiS] = fv.split('..');
                  if (loS && dist < parseFloat(loS)) return false;
                  if (hiS && dist > parseFloat(hiS)) return false;
                } else {
                  const target = parseFloat(fv);
                  if (Number.isFinite(target) && Math.abs(dist - target) > 0.5) return false;
                }
              }
            }
            if (box.dx !== null || box.dy !== null || box.dz !== null) {
              const x0 = Math.min(box.x, box.x + (box.dx ?? 0)), x1 = Math.max(box.x, box.x + (box.dx ?? 0)) + 1;
              const y0 = Math.min(box.y, box.y + (box.dy ?? 0)), y1 = Math.max(box.y, box.y + (box.dy ?? 0)) + 1;
              const z0 = Math.min(box.z, box.z + (box.dz ?? 0)), z1 = Math.max(box.z, box.z + (box.dz ?? 0)) + 1;
              if (px < x0 || px > x1 || py < y0 || py > y1 || pz < z0 || pz > z1) return false;
            }
            return true;
          };
          for (let ei = entities.length - 1; ei >= 0; ei--) {
            if (matchesSelector(entities[ei])) entities.splice(ei, 1);
          }
        }
      }
      continue;
    }

    if (verbLow === 'clone') {
      let tx1, ty1, tz1, tx2, ty2, tz2, tdx, tdy, tdz;
      [tx1, idx] = mcfuncReadToken(line, idx);
      [ty1, idx] = mcfuncReadToken(line, idx);
      [tz1, idx] = mcfuncReadToken(line, idx);
      [tx2, idx] = mcfuncReadToken(line, idx);
      [ty2, idx] = mcfuncReadToken(line, idx);
      [tz2, idx] = mcfuncReadToken(line, idx);
      [tdx, idx] = mcfuncReadToken(line, idx);
      [tdy, idx] = mcfuncReadToken(line, idx);
      [tdz, idx] = mcfuncReadToken(line, idx);
      if (!tx1 || !ty1 || !tz1 || !tx2 || !ty2 || !tz2 || !tdx || !tdy || !tdz) continue;
      const [axv, axRel] = mcfuncParseCoord(tx1);
      const [ayv, ayRel] = mcfuncParseCoord(ty1);
      const [azv, azRel] = mcfuncParseCoord(tz1);
      const [bxv, bxRel] = mcfuncParseCoord(tx2);
      const [byv, byRel] = mcfuncParseCoord(ty2);
      const [bzv, bzRel] = mcfuncParseCoord(tz2);
      const [dxv, dxRel] = mcfuncParseCoord(tdx);
      const [dyv, dyRel] = mcfuncParseCoord(tdy);
      const [dzv, dzRel] = mcfuncParseCoord(tdz);
      const ax = Math.floor(axRel ? execOx + axv : axv);
      const ay = Math.floor(ayRel ? execOy + ayv : ayv);
      const az = Math.floor(azRel ? execOz + azv : azv);
      const bx = Math.floor(bxRel ? execOx + bxv : bxv);
      const by = Math.floor(byRel ? execOy + byv : byv);
      const bz = Math.floor(bzRel ? execOz + bzv : bzv);
      const destX = Math.floor(dxRel ? execOx + dxv : dxv);
      const destY = Math.floor(dyRel ? execOy + dyv : dyv);
      const destZ = Math.floor(dzRel ? execOz + dzv : dzv);
      const minX = Math.min(ax, bx), maxX = Math.max(ax, bx);
      const minY = Math.min(ay, by), maxY = Math.max(ay, by);
      const minZ = Math.min(az, bz), maxZ = Math.max(az, bz);
      const vol = (maxX - minX + 1) * (maxY - minY + 1) * (maxZ - minZ + 1);
      if (vol > 200000) continue;

      let maskModeTok, cloneModeTok;
      [maskModeTok, idx] = mcfuncReadToken(line, idx);
      const maskMode = (maskModeTok || 'replace').toLowerCase();
      let filterId = null;
      let filterProps = {};
      if (maskMode === 'filtered') {
        const fSpec = mcfuncReadBlockSpec(line, idx);
        idx = fSpec.nextIdx;
        filterId = fSpec.name;
        filterProps = fSpec.props;
      }
      [cloneModeTok, idx] = mcfuncReadToken(line, idx);
      const cloneMode = (cloneModeTok || 'normal').toLowerCase();

      const snapshot = [];
      for (let fy = minY; fy <= maxY; fy++) {
        for (let fz = minZ; fz <= maxZ; fz++) {
          for (let fx = minX; fx <= maxX; fx++) {
            const sKey = `${fx},${fy},${fz}`;
            const sBlk = blockMap.get(sKey) || null;
            const sInv = invMap.get(sKey) || null;
            if (maskMode === 'masked' && !sBlk) continue;
            if (maskMode === 'filtered' && !mcfuncBlockMatchesFilter(sBlk, filterId, filterProps)) continue;
            snapshot.push({
              ox: fx - minX, oy: fy - minY, oz: fz - minZ,
              sKey,
              blk: sBlk ? structuredClone(sBlk) : null,
              inv: sInv ? structuredClone(sInv) : null,
            });
          }
        }
      }
      if (cloneMode === 'move') {
        for (const item of snapshot) {
          blockMap.delete(item.sKey);
          invMap.delete(item.sKey);
        }
      }
      for (const item of snapshot) {
        const nx = destX + item.ox, ny = destY + item.oy, nz = destZ + item.oz;
        const dKey = `${nx},${ny},${nz}`;
        if (item.blk) {
          item.blk.pos = [nx, ny, nz];
          blockMap.set(dKey, item.blk);
          if (item.inv) {
            item.inv.pos = [nx, ny, nz];
            invMap.set(dKey, item.inv);
          } else {
            invMap.delete(dKey);
          }
        } else {
          blockMap.delete(dKey);
          invMap.delete(dKey);
        }
      }
      continue;
    }

    if (verbLow === 'fill') {
      let tx1, ty1, tz1, tx2, ty2, tz2;
      [tx1, idx] = mcfuncReadToken(line, idx);
      [ty1, idx] = mcfuncReadToken(line, idx);
      [tz1, idx] = mcfuncReadToken(line, idx);
      [tx2, idx] = mcfuncReadToken(line, idx);
      [ty2, idx] = mcfuncReadToken(line, idx);
      [tz2, idx] = mcfuncReadToken(line, idx);
      if (!tx1 || !ty1 || !tz1 || !tx2 || !ty2 || !tz2) continue;
      const [axv, axRel] = mcfuncParseCoord(tx1);
      const [ayv, ayRel] = mcfuncParseCoord(ty1);
      const [azv, azRel] = mcfuncParseCoord(tz1);
      const [bxv, bxRel] = mcfuncParseCoord(tx2);
      const [byv, byRel] = mcfuncParseCoord(ty2);
      const [bzv, bzRel] = mcfuncParseCoord(tz2);
      const ax = Math.floor(axRel ? execOx + axv : axv);
      const ay = Math.floor(ayRel ? execOy + ayv : ayv);
      const az = Math.floor(azRel ? execOz + azv : azv);
      const bx = Math.floor(bxRel ? execOx + bxv : bxv);
      const by = Math.floor(byRel ? execOy + byv : byv);
      const bz = Math.floor(bzRel ? execOz + bzv : bzv);
      const minX = Math.min(ax, bx), maxX = Math.max(ax, bx);
      const minY = Math.min(ay, by), maxY = Math.max(ay, by);
      const minZ = Math.min(az, bz), maxZ = Math.max(az, bz);
      const vol = (maxX - minX + 1) * (maxY - minY + 1) * (maxZ - minZ + 1);
      if (vol > 200000) continue;

      const spec = mcfuncReadBlockSpec(line, idx);
      idx = spec.nextIdx;
      let modeTok;
      [modeTok, idx] = mcfuncReadToken(line, idx);
      const mode = (modeTok || 'replace').toLowerCase();
      let filterId = null;
      let filterProps = {};
      if (mode === 'replace') {
        const afterWs = mcfuncSkipWs(line, idx);
        if (afterWs < line.length) {
          const fSpec = mcfuncReadBlockSpec(line, afterWs);
          if (fSpec.name) {
            filterId = fSpec.name;
            filterProps = fSpec.props;
          }
        }
      }

      const tpl = fromMinecraftBlockstate(spec.name, spec.props);
      // Fast path for full-box air clear
      if (!tpl && (mode === 'replace' || mode === 'destroy') && !filterId) {
        if (blockMap.size) {
          for (const [bKey, blk] of Array.from(blockMap.entries())) {
            const [bxp, byp, bzp] = blk.pos;
            if (bxp >= minX && bxp <= maxX && byp >= minY && byp <= maxY && bzp >= minZ && bzp <= maxZ) {
              blockMap.delete(bKey);
              invMap.delete(bKey);
            }
          }
        }
        continue;
      }

      for (let fy = minY; fy <= maxY; fy++) {
        for (let fz = minZ; fz <= maxZ; fz++) {
          for (let fx = minX; fx <= maxX; fx++) {
            const bKey = `${fx},${fy},${fz}`;
            if (mode === 'keep') {
              if (blockMap.has(bKey)) continue;
              placeBlock(fx, fy, fz, tpl, spec.snbt);
            } else if (mode === 'outline') {
              const isShell = fx === minX || fx === maxX || fy === minY || fy === maxY || fz === minZ || fz === maxZ;
              if (isShell) placeBlock(fx, fy, fz, tpl, spec.snbt);
            } else if (mode === 'hollow') {
              const isShell = fx === minX || fx === maxX || fy === minY || fy === maxY || fz === minZ || fz === maxZ;
              if (isShell) placeBlock(fx, fy, fz, tpl, spec.snbt);
              else placeBlock(fx, fy, fz, null, null);
            } else if (mode === 'replace' && filterId) {
              if (mcfuncBlockMatchesFilter(blockMap.get(bKey), filterId, filterProps)) {
                placeBlock(fx, fy, fz, tpl, spec.snbt);
              }
            } else {
              placeBlock(fx, fy, fz, tpl, spec.snbt);
            }
          }
        }
      }
    }
  }
  let minX = Infinity, minY = Infinity, minZ = Infinity;
  for (const b of blockMap.values()) {
    minX = Math.min(minX, b.pos[0]);
    minY = Math.min(minY, b.pos[1]);
    minZ = Math.min(minZ, b.pos[2]);
  }
  if (!isFinite(minX)) minX = minY = minZ = 0;
  const blocks = Array.from(blockMap.values()).map((b) => ({
    ...b,
    pos: [b.pos[0] - minX, b.pos[1] - minY, b.pos[2] - minZ],
  }));
  const normInvs = Array.from(invMap.values()).map((inv) => ({
    ...inv,
    pos: [inv.pos[0] - minX, inv.pos[1] - minY, inv.pos[2] - minZ],
  }));
  const normEnts = entities.map((e) => shiftEntityPos(e, -minX, -minY, -minZ));
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: fallbackName, blocks, inputs, outputs };
  if (normInvs.length) out.inventories = normInvs;
  if (normEnts.length) out.entities = normEnts;
  return out;
}

/** Merge/paste an incoming build right next to the current circuit without overwriting existing blocks. */
export function mergeCircuits(baseCircuit, incomingCircuit, gap = 2) {
  const baseBlocks = baseCircuit?.blocks || [];
  const incBlocks = incomingCircuit?.blocks || [];
  let offsetX = 0;
  let baseMinY = 0;
  let baseMinZ = 0;
  if (baseBlocks.length) {
    offsetX = Math.max(...baseBlocks.map((b) => b.pos[0])) + gap;
    baseMinY = Math.min(...baseBlocks.map((b) => b.pos[1]));
    baseMinZ = Math.min(...baseBlocks.map((b) => b.pos[2]));
  }
  let incMinX = 0, incMinY = 0, incMinZ = 0;
  if (incBlocks.length) {
    incMinX = Math.min(...incBlocks.map((b) => b.pos[0]));
    incMinY = Math.min(...incBlocks.map((b) => b.pos[1]));
    incMinZ = Math.min(...incBlocks.map((b) => b.pos[2]));
  }
  const dx = offsetX - incMinX;
  const dy = baseMinY - incMinY;
  const dz = baseMinZ - incMinZ;

  const mergedMap = new Map();
  for (const b of baseBlocks) mergedMap.set(b.pos.join(','), structuredClone(b));
  for (const b of incBlocks) {
    const nb = structuredClone(b);
    nb.pos = [b.pos[0] + dx, b.pos[1] + dy, b.pos[2] + dz];
    mergedMap.set(nb.pos.join(','), nb);
  }

  const usedIn = new Set((baseCircuit?.inputs || []).map((p) => p.name));
  const usedOut = new Set((baseCircuit?.outputs || []).map((p) => p.name));
  const uniqueName = (raw, used) => {
    let nm = raw;
    let i = 2;
    while (used.has(nm)) nm = `${raw}_${i++}`;
    used.add(nm);
    return nm;
  };
  const inputs = [
    ...(baseCircuit?.inputs || []).map((p) => structuredClone(p)),
    ...(incomingCircuit?.inputs || []).map((p) => ({
      ...structuredClone(p),
      name: uniqueName(p.name, usedIn),
      pos: [p.pos[0] + dx, p.pos[1] + dy, p.pos[2] + dz],
    })),
  ];
  const outputs = [
    ...(baseCircuit?.outputs || []).map((p) => structuredClone(p)),
    ...(incomingCircuit?.outputs || []).map((p) => ({
      ...structuredClone(p),
      name: uniqueName(p.name, usedOut),
      pos: [p.pos[0] + dx, p.pos[1] + dy, p.pos[2] + dz],
    })),
  ];
  const inventories = [
    ...(baseCircuit?.inventories || []).map((iv) => structuredClone(iv)),
    ...(incomingCircuit?.inventories || []).map((iv) => ({
      ...structuredClone(iv),
      pos: [iv.pos[0] + dx, iv.pos[1] + dy, iv.pos[2] + dz],
    })),
  ];
  const entities = joinEntities(
    (baseCircuit?.entities || []).map((e) => structuredClone(e)),
    (incomingCircuit?.entities || []).map((e) => shiftEntityPos(structuredClone(e), dx, dy, dz)),
  );
  const pendingBlockTicks = [
    ...(baseCircuit?.pending_block_ticks || []).map((t) => structuredClone(t)),
    ...(incomingCircuit?.pending_block_ticks || []).map((t) => ({
      ...structuredClone(t),
      pos: Array.isArray(t.pos) ? [t.pos[0] + dx, t.pos[1] + dy, t.pos[2] + dz] : t.pos,
    })),
  ];
  const pendingFluidTicks = [
    ...(baseCircuit?.pending_fluid_ticks || []).map((t) => structuredClone(t)),
    ...(incomingCircuit?.pending_fluid_ticks || []).map((t) => ({
      ...structuredClone(t),
      pos: Array.isArray(t.pos) ? [t.pos[0] + dx, t.pos[1] + dy, t.pos[2] + dz] : t.pos,
    })),
  ];
  const waterlogged = [
    ...(Array.isArray(baseCircuit?.waterlogged) ? baseCircuit.waterlogged.map((p) => (Array.isArray(p) ? [...p] : structuredClone(p))) : []),
    ...(Array.isArray(incomingCircuit?.waterlogged) ? incomingCircuit.waterlogged.map((p) => (Array.isArray(p) ? [p[0] + dx, p[1] + dy, p[2] + dz] : structuredClone(p))) : []),
  ];
  const merged = {
    name: `${baseCircuit?.name || 'build'}_plus_${incomingCircuit?.name || 'import'}`,
    blocks: Array.from(mergedMap.values()),
    inputs,
    outputs,
  };
  if (inventories.length) merged.inventories = inventories;
  if (entities.length) merged.entities = entities;
  if (pendingBlockTicks.length) merged.pending_block_ticks = pendingBlockTicks;
  if (pendingFluidTicks.length) merged.pending_fluid_ticks = pendingFluidTicks;
  if (waterlogged.length) merged.waterlogged = waterlogged;
  return merged;
}

// --- Bedrock Edition .mcstructure (Uncompressed Little-Endian NBT + 2-Layer Waterlogging) ---
const BEDROCK_FACING_6 = ['down', 'up', 'north', 'south', 'west', 'east'];
const BEDROCK_PISTON_FACING_6 = ['down', 'up', 'south', 'north', 'east', 'west'];
const BEDROCK_CARDINAL_4 = ['south', 'west', 'north', 'east'];
const BEDROCK_STAIR_FACING_4 = ['east', 'west', 'south', 'north'];
const BEDROCK_RAIL_SHAPES = [
  'north_south', 'east_west', 'ascending_east', 'ascending_west',
  'ascending_north', 'ascending_south', 'south_east', 'south_west', 'north_west', 'north_east',
];

const BEDROCK_TRIAL_STATES = [
  'inactive', 'waiting_for_players', 'active', 'waiting_for_reward_ejection', 'ejecting_reward', 'cooldown',
];
const BEDROCK_TURTLE_COUNT_TO_JAVA = { one_egg: '1', two_egg: '2', three_egg: '3', four_egg: '4' };
const JAVA_TURTLE_COUNT_TO_BEDROCK = { '1': 'one_egg', '2': 'two_egg', '3': 'three_egg', '4': 'four_egg' };
const BEDROCK_CRACKED_TO_JAVA = { no_cracks: '0', cracked: '1', max_cracked: '2' };
const JAVA_CRACKED_TO_BEDROCK = { '0': 'no_cracks', '1': 'cracked', '2': 'max_cracked' };
const BEDROCK_BELL_ATTACH_TO_JAVA = { standing: 'floor', hanging: 'ceiling', side: 'single_wall', multiple: 'double_wall' };
const JAVA_BELL_ATTACH_TO_BEDROCK = { floor: 'standing', ceiling: 'hanging', single_wall: 'side', double_wall: 'multiple' };

function bedrockBlockToJava(rawName, rawStates = {}) {
  let name = stripNs(rawName || 'air');
  const st = rawStates && typeof rawStates === 'object' ? rawStates : {};
  const props = {};

  // Map Bedrock-specific block IDs to Java 1.21.4 IDs
  const aliases = {
    unpowered_repeater: ['repeater', { powered: 'false' }],
    powered_repeater: ['repeater', { powered: 'true' }],
    unpowered_comparator: ['comparator', { powered: 'false' }],
    powered_comparator: ['comparator', { powered: 'true' }],
    lit_redstone_lamp: ['redstone_lamp', { lit: 'true' }],
    unlit_redstone_torch: ['redstone_torch', { lit: 'false' }],
    lit_furnace: ['furnace', { lit: 'true' }],
    lit_blast_furnace: ['blast_furnace', { lit: 'true' }],
    lit_smoker: ['smoker', { lit: 'true' }],
    golden_rail: ['powered_rail', null],
    slime: ['slime_block', null],
    wooden_button: ['oak_button', null],
    wooden_door: ['oak_door', null],
    wooden_pressure_plate: ['oak_pressure_plate', null],
    trapdoor: ['oak_trapdoor', null],
    fence_gate: ['oak_fence_gate', null],
    flowing_water: ['water', null],
    flowing_lava: ['lava', null],
    piston_arm_collision: ['piston_head', { type: 'normal' }],
    sticky_piston_arm_collision: ['piston_head', { type: 'sticky' }],
    daylight_detector_inverted: ['daylight_detector', { inverted: 'true' }],
    noteblock: ['note_block', null],
    standing_sign: ['oak_sign', null],
    wall_sign: ['oak_wall_sign', null],
    waxed_copper_bulb: ['waxed_copper_bulb', null],
  };
  if (aliases[name]) {
    const [mapped, extra] = aliases[name];
    name = mapped;
    if (extra) Object.assign(props, extra);
  }
  // Bedrock `minecraft:anvil[damage=...]` -> Java `anvil` / `chipped_anvil` / `damaged_anvil`
  if (name === 'anvil' && st.damage) {
    const dmg = String(st.damage).toLowerCase();
    if (dmg === 'slightly_damaged') name = 'chipped_anvil';
    else if (dmg === 'very_damaged' || dmg === 'broken') name = 'damaged_anvil';
  }

  // Copy existing string/number/boolean states cleanly (Wave 15-18 Bedrock parity!)
  for (const [k, v] of Object.entries(st)) {
    if (v === undefined || v === null) continue;
    if (k === 'damage' && (name === 'anvil' || name === 'chipped_anvil' || name === 'damaged_anvil')) {
      continue;
    } else if (k === 'minecraft:cardinal_direction' || k === 'minecraft:facing_direction') {
      props.facing = String(v);
    } else if (k === 'facing_direction') {
      const idx = Number(v) | 0;
      const isPiston = name === 'piston' || name === 'sticky_piston' || name === 'piston_head';
      props.facing = (isPiston ? BEDROCK_PISTON_FACING_6 : BEDROCK_FACING_6)[idx] || 'north';
    } else if (k === 'direction') {
      props.facing = BEDROCK_CARDINAL_4[(Number(v) | 0) & 3] || 'south';
    } else if (k === 'weirdo_direction') {
      props.facing = BEDROCK_STAIR_FACING_4[(Number(v) | 0) & 3] || 'east';
    } else if (k === 'redstone_signal') {
      props.power = String(Number(v) | 0);
    } else if (k === 'repeater_delay') {
      props.delay = String(((Number(v) | 0) % 4) + 1);
    } else if (k === 'output_subtract_bit') {
      props.mode = Number(v) ? 'subtract' : 'compare';
    } else if (k === 'output_lit_bit' || k === 'powered_bit' || k === 'button_pressed_bit') {
      props.powered = Number(v) ? 'true' : 'false';
    } else if (k === 'open_bit') {
      props.open = Number(v) ? 'true' : 'false';
    } else if (k === 'upper_block_bit') {
      props.half = Number(v) ? 'upper' : 'lower';
    } else if (k === 'upside_down_bit') {
      props.half = Number(v) ? 'top' : 'bottom';
    } else if (k === 'minecraft:vertical_half') {
      if (name.endsWith('_slab')) props.type = String(v);
      else props.half = String(v);
    } else if (k === 'pillar_axis') {
      props.axis = String(v);
    } else if (k === 'rail_direction') {
      props.shape = BEDROCK_RAIL_SHAPES[Number(v) | 0] || 'north_south';
    } else if (k === 'rail_data_bit') {
      props.powered = Number(v) ? 'true' : 'false';
    } else if (k === 'torch_facing_direction') {
      const td = String(v);
      if (td && td !== 'top' && td !== 'unknown') {
        if (name === 'redstone_torch') name = 'redstone_wall_torch';
        else if (name === 'torch') name = 'wall_torch';
        else if (name === 'soul_torch') name = 'soul_wall_torch';
        props.facing = OPPOSITE_DIR[td] || td;
      }
    } else if (k === 'lever_direction') {
      const ld = String(v);
      if (ld.startsWith('up_')) {
        props.face = 'floor';
        props.facing = ld.includes('east') ? 'east' : 'north';
      } else if (ld.startsWith('down_')) {
        props.face = 'ceiling';
        props.facing = ld.includes('east') ? 'east' : 'north';
      } else if (OPPOSITE_DIR[ld]) {
        props.face = 'wall';
        props.facing = ld;
      }
    } else if (k === 'liquid_depth') {
      props.level = String(Number(v) | 0);
    } else if (k === 'composter_fill_level') {
      props.level = String(Number(v) | 0);
    } else if (k === 'toggle_bit') {
      if (name === 'bell') props.powered = Number(v) ? 'true' : 'false';
      else props.enabled = Number(v) ? 'false' : 'true';
    } else if (k === 'lit_bit') {
      props.lit = Number(v) ? 'true' : 'false';
    } else if (k === 'triggered_bit') {
      props.triggered = Number(v) ? 'true' : 'false';
    } else if (k === 'in_wall_bit') {
      props.in_wall = Number(v) ? 'true' : 'false';
    } else if (k === 'crafting') {
      props.crafting = (v === true || v === 'true' || Number(v) === 1) ? 'true' : 'false';
    } else if (k === 'trial_spawner_state') {
      props.trial_spawner_state = typeof v === 'number' ? (BEDROCK_TRIAL_STATES[v] || 'inactive') : String(v);
    } else if (k === 'ominous') {
      props.ominous = (v === true || v === 'true' || Number(v) === 1) ? 'true' : 'false';
    } else if (k === 'vault_state') {
      props.vault_state = String(v);
    } else if (k === 'creaking_heart_state') {
      props.creaking_heart_state = String(v);
    } else if (k === 'natural') {
      props.natural = (v === true || v === 'true' || Number(v) === 1) ? 'true' : 'false';
    } else if (k === 'tip') {
      props.tip = (v === true || v === 'true' || Number(v) === 1) ? 'true' : 'false';
    } else if (k === 'multi_face_direction_bits') {
      const mask = Number(v) | 0;
      if (mask & 1) props.down = 'true';
      if (mask & 2) props.up = 'true';
      if (mask & 4) props.north = 'true';
      if (mask & 8) props.south = 'true';
      if (mask & 16) props.west = 'true';
      if (mask & 32) props.east = 'true';
    } else if (k === 'brewing_stand_slot_a_bit') {
      props.has_bottle_0 = Number(v) ? 'true' : 'false';
    } else if (k === 'brewing_stand_slot_b_bit') {
      props.has_bottle_1 = Number(v) ? 'true' : 'false';
    } else if (k === 'brewing_stand_slot_c_bit') {
      props.has_bottle_2 = Number(v) ? 'true' : 'false';
    } else if (k === 'turtle_egg_count') {
      props.eggs = BEDROCK_TURTLE_COUNT_TO_JAVA[String(v)] || String(v);
    } else if (k === 'cracked_state') {
      props.hatch = BEDROCK_CRACKED_TO_JAVA[String(v)] || '0';
    } else if (k === 'attachment' && name === 'bell') {
      props.attachment = BEDROCK_BELL_ATTACH_TO_JAVA[String(v)] || String(v);
    } else if (k === 'extinguished' && (name === 'campfire' || name === 'soul_campfire')) {
      props.lit = Number(v) ? 'false' : 'true';
    } else if (k === 'respawn_anchor_charge') {
      props.charges = String(Math.max(0, Math.min(4, Number(v) | 0)));
    } else if (k === 'cluster_count' && name === 'sea_pickle') {
      props.pickles = String(Math.max(1, Math.min(4, (Number(v) | 0) + 1)));
    } else if (k === 'dead_bit' && name === 'sea_pickle') {
      props.waterlogged = Number(v) ? 'false' : 'true';
    } else if (k === 'books_stored' && name === 'chiseled_bookshelf') {
      const bits = Number(v) | 0;
      for (let bi = 0; bi < 6; bi++) {
        props[`slot_${bi}_occupied`] = ((bits >> bi) & 1) ? 'true' : 'false';
      }
    } else {
      props[k] = typeof v === 'boolean' ? (v ? 'true' : 'false') : String(v);
    }
  }

  return { name: `minecraft:${name}`, props };
}

function javaBlockToBedrockPaletteEntry(blk) {
  const bsStr = toMinecraftBlockstate(blk);
  const parsed = parseBlockstateString(bsStr);
  const short = stripNs(parsed.name);
  const props = parsed.props || {};
  let bName = `minecraft:${short}`;
  const states = {};

  const f6 = (dir) => Math.max(0, BEDROCK_FACING_6.indexOf(dir || 'north'));
  const pf6 = (dir) => Math.max(0, BEDROCK_PISTON_FACING_6.indexOf(dir || 'north'));
  const c4 = (dir) => Math.max(0, BEDROCK_CARDINAL_4.indexOf(dir || 'south'));

  if (short === 'redstone_wire') {
    states.redstone_signal = tInt(Number(props.power || 0) | 0);
  } else if (short === 'repeater') {
    bName = props.powered === 'true' ? 'minecraft:powered_repeater' : 'minecraft:unpowered_repeater';
    states.direction = tInt(c4(props.facing || 'south'));
    states.repeater_delay = tInt(Math.max(0, Math.min(3, (Number(props.delay || 1) | 0) - 1)));
    if (props.locked === 'true') states.locked = tStr('true');
  } else if (short === 'comparator') {
    bName = props.powered === 'true' ? 'minecraft:powered_comparator' : 'minecraft:unpowered_comparator';
    states.direction = tInt(c4(props.facing || 'south'));
    states.output_subtract_bit = tByte(props.mode === 'subtract' ? 1 : 0);
    states.output_lit_bit = tByte(props.powered === 'true' ? 1 : 0);
  } else if (short === 'redstone_lamp') {
    bName = props.lit === 'true' ? 'minecraft:lit_redstone_lamp' : 'minecraft:redstone_lamp';
  } else if (short === 'redstone_torch' || short === 'redstone_wall_torch') {
    bName = props.lit === 'false' ? 'minecraft:unlit_redstone_torch' : 'minecraft:redstone_torch';
    states.torch_facing_direction = tStr(short === 'redstone_wall_torch' ? (OPPOSITE_DIR[props.facing] || 'west') : 'top');
  } else if (short === 'piston' || short === 'sticky_piston') {
    states.facing_direction = tInt(pf6(props.facing || 'up'));
    if (props.extended === 'true') states.extended = tStr('true');
  } else if (short === 'piston_head') {
    bName = props.type === 'sticky' ? 'minecraft:sticky_piston_arm_collision' : 'minecraft:piston_arm_collision';
    states.facing_direction = tInt(pf6(props.facing || 'up'));
    if (props.short === 'true') states.short = tStr('true');
  } else if (short === 'lever') {
    const face = props.face || 'floor';
    const f = props.facing || 'north';
    const ld = face === 'floor'
      ? (f === 'east' || f === 'west' ? 'up_east_west' : 'up_north_south')
      : (face === 'ceiling'
        ? (f === 'east' || f === 'west' ? 'down_east_west' : 'down_north_south')
        : f);
    states.lever_direction = tStr(ld);
    states.open_bit = tByte(props.powered === 'true' ? 1 : 0);
  } else if (short.endsWith('_button')) {
    const face = props.face || 'floor';
    const f = props.facing || 'north';
    const fd = face === 'floor' ? 1 : (face === 'ceiling' ? 0 : f6(f));
    states.facing_direction = tInt(fd);
    states.button_pressed_bit = tByte(props.powered === 'true' ? 1 : 0);
    states.face = tStr(face);
    states.facing = tStr(f);
  } else if (short === 'observer' || short === 'dropper' || short === 'dispenser' || short === 'hopper' || short === 'barrel') {
    states.facing_direction = tInt(f6(props.facing || (short === 'hopper' ? 'down' : 'north')));
    if (props.powered === 'true') states.powered_bit = tByte(1);
    if (props.triggered === 'true') states.triggered_bit = tByte(1);
    if (props.enabled === 'false') states.toggle_bit = tByte(1);
    if (props.open === 'true') states.open_bit = tByte(1);
  } else if (short === 'powered_rail' || short === 'detector_rail' || short === 'activator_rail' || short === 'rail') {
    if (short === 'powered_rail') bName = 'minecraft:golden_rail';
    const rIdx = Math.max(0, BEDROCK_RAIL_SHAPES.indexOf(props.shape || 'north_south'));
    states.rail_direction = tInt(rIdx);
    if (short !== 'rail') states.rail_data_bit = tByte(props.powered === 'true' ? 1 : 0);
  } else if (short === 'crafter') {
    states.orientation = tStr(props.orientation || `${props.facing || 'north'}_up`);
    states.triggered_bit = tByte(props.triggered === 'true' ? 1 : 0);
    states.crafting = tByte(props.crafting === 'true' ? 1 : 0);
  } else if (short === 'trial_spawner') {
    const stIdx = Math.max(0, BEDROCK_TRIAL_STATES.indexOf(props.trial_spawner_state || 'inactive'));
    states.trial_spawner_state = tInt(stIdx);
    states.ominous = tByte(props.ominous === 'true' ? 1 : 0);
  } else if (short === 'vault') {
    states['minecraft:cardinal_direction'] = tStr(props.facing || 'north');
    states.vault_state = tStr(props.vault_state || 'inactive');
    states.ominous = tByte(props.ominous === 'true' ? 1 : 0);
  } else if (short === 'creaking_heart') {
    states.pillar_axis = tStr(props.axis || 'y');
    states.creaking_heart_state = tStr(props.creaking_heart_state || 'uprooted');
    states.natural = tByte(props.natural === 'true' ? 1 : 0);
  } else if (short === 'pale_hanging_moss') {
    states.tip = tByte(props.tip === 'true' ? 1 : 0);
  } else if (short === 'resin_clump' || short === 'glow_lichen' || short === 'sculk_vein') {
    let mask = 0;
    if (props.down === 'true') mask |= 1;
    if (props.up === 'true') mask |= 2;
    if (props.north === 'true') mask |= 4;
    if (props.south === 'true') mask |= 8;
    if (props.west === 'true') mask |= 16;
    if (props.east === 'true') mask |= 32;
    states.multi_face_direction_bits = tInt(mask);
  } else if (short === 'copper_chest' || short.endsWith('_copper_chest') || short === 'shelf' || short.endsWith('_shelf')) {
    states['minecraft:cardinal_direction'] = tStr(props.facing || 'north');
    if (props.powered === 'true') states.powered_bit = tByte(1);
    if (props.type) states.type = tStr(props.type);
  } else if (short === 'brewing_stand') {
    states.brewing_stand_slot_a_bit = tByte(props.has_bottle_0 === 'true' ? 1 : 0);
    states.brewing_stand_slot_b_bit = tByte(props.has_bottle_1 === 'true' ? 1 : 0);
    states.brewing_stand_slot_c_bit = tByte(props.has_bottle_2 === 'true' ? 1 : 0);
  } else if (short === 'anvil' || short === 'chipped_anvil' || short === 'damaged_anvil') {
    bName = 'minecraft:anvil';
    states['minecraft:cardinal_direction'] = tStr(props.facing || 'north');
    states.damage = tStr(short === 'chipped_anvil' ? 'slightly_damaged' : (short === 'damaged_anvil' ? 'very_damaged' : 'undamaged'));
  } else if (short === 'turtle_egg') {
    states.turtle_egg_count = tStr(JAVA_TURTLE_COUNT_TO_BEDROCK[String(props.eggs || '1')] || 'one_egg');
    states.cracked_state = tStr(JAVA_CRACKED_TO_BEDROCK[String(props.hatch || '0')] || 'no_cracks');
  } else if (short === 'bell') {
    states.direction = tInt(c4(props.facing || 'north'));
    states.attachment = tStr(JAVA_BELL_ATTACH_TO_BEDROCK[props.attachment || 'floor'] || 'standing');
    states.toggle_bit = tByte(props.powered === 'true' ? 1 : 0);
  } else if (short === 'campfire' || short === 'soul_campfire') {
    states['minecraft:cardinal_direction'] = tStr(props.facing || 'north');
    states.extinguished = tByte(props.lit === 'false' ? 1 : 0);
  } else if (short === 'respawn_anchor') {
    states.respawn_anchor_charge = tInt(Math.max(0, Math.min(4, Number(props.charges || 0) | 0)));
  } else if (short === 'sea_pickle') {
    const pCnt = Math.max(1, Math.min(4, Number(props.pickles || 1) | 0));
    states.cluster_count = tInt(pCnt - 1);
    states.dead_bit = tByte(isWaterloggedBlock(blk) ? 0 : 1);
  } else if (short === 'chiseled_bookshelf') {
    states.direction = tInt(c4(props.facing || 'north'));
    let bits = 0;
    for (let bi = 0; bi < 6; bi++) {
      if (props[`slot_${bi}_occupied`] === 'true') bits |= (1 << bi);
    }
    states.books_stored = tInt(bits);
  } else {
    for (const [k, v] of Object.entries(props)) {
      if (k === 'waterlogged') continue; // encoded in Bedrock Layer 1!
      if (k === 'facing') states['minecraft:cardinal_direction'] = tStr(v);
      else if (k === 'axis') states.pillar_axis = tStr(v);
      else if (k === 'open') states.open_bit = tByte(v === 'true' ? 1 : 0);
      else if (k === 'powered') states.powered_bit = tByte(v === 'true' ? 1 : 0);
      else if (k === 'lit') states.lit_bit = tByte(v === 'true' ? 1 : 0);
      else if (k === 'half' && (v === 'top' || v === 'bottom')) states['minecraft:vertical_half'] = tStr(v);
      else if (k === 'type' && short.endsWith('_slab') && (v === 'top' || v === 'bottom')) states['minecraft:vertical_half'] = tStr(v);
      else states[k] = tStr(v);
    }
  }

  return {
    key: `${bName}|${JSON.stringify(states)}`,
    entry: {
      name: tStr(bName),
      states,
      version: tInt(BEDROCK_BLOCK_VERSION),
    },
  };
}

export async function parseMcstructure(rawBytes, fallbackName = 'imported') {
  const { root } = await readNbtLe(rawBytes);
  const size = root.size || [0, 0, 0];
  const sx = Number(size[0]) | 0;
  const sy = Number(size[1]) | 0;
  const sz = Number(size[2]) | 0;
  const structure = root.structure || {};
  const blockIndices = structure.block_indices || [];
  const layer0 = Array.isArray(blockIndices[0]) ? blockIndices[0] : [];
  const layer1 = Array.isArray(blockIndices[1]) ? blockIndices[1] : null;
  const defPal = structure.palette?.default || {};
  const blockPalette = Array.isArray(defPal.block_palette) ? defPal.block_palette : [];
  const posData = defPal.block_position_data || {};

  const blocks = [];
  const inventories = [];
  const pendingBlockTicks = [];
  const isWaterPal = (idx) => {
    if (idx === undefined || idx === null || idx < 0 || idx >= blockPalette.length) return false;
    const nm = stripNs(blockPalette[idx]?.name || '');
    return nm === 'water' || nm === 'flowing_water';
  };

  for (let x = 0; x < sx; x++) {
    for (let y = 0; y < sy; y++) {
      for (let z = 0; z < sz; z++) {
        const flatIdx = (x * sy + y) * sz + z;
        const pIdx = layer0[flatIdx];
        const wIdx = layer1 ? layer1[flatIdx] : -1;
        const hasWaterLayer = isWaterPal(wIdx);

        if (pIdx === undefined || pIdx === null || pIdx < 0 || pIdx >= blockPalette.length) {
          if (hasWaterLayer) {
            blocks.push({ pos: [x, y, z], type: 'water', level: 0 });
          }
          continue;
        }
        const palEntry = blockPalette[pIdx];
        const { name, props } = bedrockBlockToJava(palEntry?.name, palEntry?.states);
        if (hasWaterLayer) props.waterlogged = 'true';
        const blk = fromMinecraftBlockstate(name, props);
        if (!blk) {
          if (hasWaterLayer) blocks.push({ pos: [x, y, z], type: 'water', level: 0 });
          continue;
        }
        blk.pos = [x, y, z];
        blocks.push(blk);

        const pd = posData[String(flatIdx)];
        const be = pd?.block_entity_data;
        if (be && typeof be === 'object') {
          const inv = extractInventory(be, blk);
          if (inv) inventories.push({ pos: [x, y, z], ...inv });
        }
        if (Array.isArray(pd?.tick_queue_data)) {
          for (const tq of pd.tick_queue_data) {
            if (!tq || typeof tq !== 'object') continue;
            pendingBlockTicks.push({
              pos: [x, y, z],
              block: stripNs(tq.block || blk.type || 'stone'),
              time: Math.trunc(Number(tq.tick_delay ?? tq.time ?? 1) || 0),
              priority: Math.trunc(Number(tq.priority ?? 0) || 0),
            });
          }
        }
      }
    }
  }

  const origin = root.structure_world_origin || [0, 0, 0];
  const ox = Number(origin[0]) || 0;
  const oy = Number(origin[1]) || 0;
  const oz = Number(origin[2]) || 0;
  const entities = [];
  for (const rawEnt of structure.entities || []) {
    const ent = extractEntityFromNbt(rawEnt, -ox, -oy, -oz);
    if (ent) entities.push(ent);
  }

  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: fallbackName, blocks, inputs, outputs };
  if (inventories.length) out.inventories = inventories;
  if (entities.length) out.entities = entities;
  if (pendingBlockTicks.length) out.pending_block_ticks = pendingBlockTicks;
  return out;
}

const BEDROCK_BLOCK_ENTITY_ID_MAP = {
  chest: 'Chest',
  trapped_chest: 'Chest',
  ender_chest: 'EnderChest',
  copper_chest: 'CopperChest',
  exposed_copper_chest: 'CopperChest',
  weathered_copper_chest: 'CopperChest',
  oxidized_copper_chest: 'CopperChest',
  shelf: 'Shelf',
  oak_shelf: 'Shelf',
  hopper: 'Hopper',
  furnace: 'Furnace',
  blast_furnace: 'BlastFurnace',
  smoker: 'Smoker',
  barrel: 'Barrel',
  dropper: 'Dropper',
  dispenser: 'Dispenser',
  crafter: 'Crafter',
  shulker_box: 'ShulkerBox',
  brewing_stand: 'BrewingStand',
  sign: 'Sign',
  hanging_sign: 'HangingSign',
  banner: 'Banner',
  lectern: 'Lectern',
  decorated_pot: 'DecoratedPot',
  beehive: 'Beehive',
  bee_nest: 'Beehive',
  chiseled_bookshelf: 'ChiseledBookshelf',
  jukebox: 'Jukebox',
  beacon: 'Beacon',
  bell: 'Bell',
  command_block: 'CommandBlock',
  campfire: 'Campfire',
  soul_campfire: 'Campfire',
  spawner: 'MobSpawner',
  mob_spawner: 'MobSpawner',
  trial_spawner: 'TrialSpawner',
  vault: 'Vault',
  creaking_heart: 'CreakingHeart',
  sculk_sensor: 'SculkSensor',
  calibrated_sculk_sensor: 'CalibratedSculkSensor',
  sculk_shrieker: 'SculkShrieker',
  sculk_catalyst: 'SculkCatalyst',
  enchanting_table: 'EnchantTable',
  conduit: 'Conduit',
};

function javaTeIdToBedrockId(teId) {
  const short = stripNs(String(teId || '')).toLowerCase();
  if (BEDROCK_BLOCK_ENTITY_ID_MAP[short]) return BEDROCK_BLOCK_ENTITY_ID_MAP[short];
  if (!short) return 'Barrel';
  return short.split('_').map((w) => (w ? w[0].toUpperCase() + w.slice(1) : '')).join('');
}

export async function exportMcstructureBytes(circuit) {
  const wlSet = buildWaterloggedSet(circuit);
  const blocks = (circuit.blocks || []).filter((b) => b.type !== 'air').map((b) => applyWaterloggedToBlock(b, wlSet));
  if (!blocks.length) throw new Error('Circuit has no blocks to export.');

  let minX = Infinity, minY = Infinity, minZ = Infinity;
  let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
  for (const b of blocks) {
    minX = Math.min(minX, b.pos[0]); maxX = Math.max(maxX, b.pos[0]);
    minY = Math.min(minY, b.pos[1]); maxY = Math.max(maxY, b.pos[1]);
    minZ = Math.min(minZ, b.pos[2]); maxZ = Math.max(maxZ, b.pos[2]);
  }
  const sx = maxX - minX + 1;
  const sy = maxY - minY + 1;
  const sz = maxZ - minZ + 1;
  const vol = sx * sy * sz;

  const layer0 = new Array(vol).fill(-1);
  const layer1 = new Array(vol).fill(-1);
  const palMap = new Map();
  const blockPalette = [];
  const getPalIdx = (key, entry) => {
    let idx = palMap.get(key);
    if (idx === undefined) {
      idx = blockPalette.length;
      palMap.set(key, idx);
      blockPalette.push(entry);
    }
    return idx;
  };

  let waterPalIdx = -1;
  const getWaterPalIdx = () => {
    if (waterPalIdx < 0) {
      waterPalIdx = getPalIdx('minecraft:water|{"liquid_depth":0}', {
        name: tStr('minecraft:water'),
        states: { liquid_depth: tInt(0) },
        version: tInt(BEDROCK_BLOCK_VERSION),
      });
    }
    return waterPalIdx;
  };

  const posMap = new Map();
  for (const b of blocks) {
    const lx = b.pos[0] - minX;
    const ly = b.pos[1] - minY;
    const lz = b.pos[2] - minZ;
    const flatIdx = (lx * sy + ly) * sz + lz;
    const { key, entry } = javaBlockToBedrockPaletteEntry(b);
    layer0[flatIdx] = getPalIdx(key, entry);
    if (isWaterloggedBlock(b)) {
      layer1[flatIdx] = getWaterPalIdx();
    }
    posMap.set(`${lx},${ly},${lz}`, b);
  }

  const blockPositionData = {};
  const tileEntities = collectBlockEntities(circuit, posMap, minX, minY, minZ);
  for (const te of tileEntities) {
    const lx = te.rx | 0;
    const ly = te.ry | 0;
    const lz = te.rz | 0;
    if (lx < 0 || lx >= sx || ly < 0 || ly >= sy || lz < 0 || lz >= sz) continue;
    const flatIdx = (lx * sy + ly) * sz + lz;
    blockPositionData[String(flatIdx)] = {
      block_entity_data: {
        id: tStr(javaTeIdToBedrockId(te.teId)),
        x: tInt(lx),
        y: tInt(ly),
        z: tInt(lz),
        ...te.fields,
      },
    };
  }
  // Wave 18: Serialize pending block/fluid ticks into Bedrock `tick_queue_data`
  const ticksByIdx = new Map();
  const addBedrockTick = (pt, fallbackId) => {
    if (!pt || !Array.isArray(pt.pos) || pt.pos.length < 3) return;
    const lx = Math.trunc(Number(pt.pos[0]) || 0) - minX;
    const ly = Math.trunc(Number(pt.pos[1]) || 0) - minY;
    const lz = Math.trunc(Number(pt.pos[2]) || 0) - minZ;
    if (lx < 0 || lx >= sx || ly < 0 || ly >= sy || lz < 0 || lz >= sz) return;
    const flatIdx = String((lx * sy + ly) * sz + lz);
    const blkId = String(pt.block || pt.fluid || fallbackId);
    const rec = {
      tick_delay: tInt(Math.max(0, Math.trunc(Number(pt.time ?? pt.delay ?? 1) || 0))),
      block: tStr(blkId.includes(':') ? blkId : `minecraft:${blkId}`),
    };
    if (pt.priority !== undefined) rec.priority = tInt(Math.trunc(Number(pt.priority) || 0));
    let arr = ticksByIdx.get(flatIdx);
    if (!arr) { arr = []; ticksByIdx.set(flatIdx, arr); }
    arr.push(rec);
  };
  for (const pt of circuit.pending_block_ticks || []) addBedrockTick(pt, 'stone');
  for (const ft of circuit.pending_fluid_ticks || []) addBedrockTick(ft, 'water');
  for (const [flatIdx, arr] of ticksByIdx.entries()) {
    blockPositionData[flatIdx] = {
      ...(blockPositionData[flatIdx] || {}),
      tick_queue_data: tList(TAG_COMPOUND, arr),
    };
  }

  const nbtEntities = [];
  for (const e of exportableEntities(circuit)) {
    const built = entityToNbtData(e, minX, minY, minZ, true);
    if (built) {
      nbtEntities.push({
        identifier: tStr(built.mcId),
        id: tStr(built.mcId),
        Pos: tList(TAG_FLOAT, built.pos),
        ...built.data,
      });
    }
  }

  const root = {
    format_version: tInt(1),
    size: tList(TAG_INT, [sx, sy, sz]),
    structure_world_origin: tList(TAG_INT, [0, 0, 0]),
    structure: {
      block_indices: tList(TAG_LIST, [
        { elemType: TAG_INT, items: layer0 },
        { elemType: TAG_INT, items: layer1 },
      ]),
      entities: tList(TAG_COMPOUND, nbtEntities),
      palette: {
        default: {
          block_palette: tList(TAG_COMPOUND, blockPalette),
          block_position_data: blockPositionData,
        },
      },
    },
  };

  const w = new NbtWriter(true);
  w.header(TAG_COMPOUND, '');
  w.payload(TAG_COMPOUND, root);
  return w.finish();
}

// --- W18-UX1: Pure-JS Zero-Dep PKZIP STORE + CRC-32 Datapack Export & Import ---
const _CRC32_TABLE = (() => {
  const tbl = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
    tbl[i] = c >>> 0;
  }
  return tbl;
})();

function crc32Bytes(u8) {
  let c = 0xffffffff;
  for (let i = 0; i < u8.length; i++) {
    c = _CRC32_TABLE[(c ^ u8[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function writeZipStore(entries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;
  const now = new Date();
  const dosTime = ((now.getHours() & 0x1f) << 11) | ((now.getMinutes() & 0x3f) << 5) | ((now.getSeconds() >> 1) & 0x1f);
  const dosDate = (((Math.max(1980, now.getFullYear()) - 1980) & 0x7f) << 9) | (((now.getMonth() + 1) & 0x0f) << 5) | (now.getDate() & 0x1f);

  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    const nameBytes = utf8Enc.encode(String(e.path || '').replace(/^\/+/, ''));
    const dataBytes = typeof e.data === 'string' ? utf8Enc.encode(e.data) : (e.data instanceof Uint8Array ? e.data : new Uint8Array(e.data));
    const crc = crc32Bytes(dataBytes);
    const sz = dataBytes.length;

    const lh = new Uint8Array(30 + nameBytes.length);
    const lv = new DataView(lh.buffer);
    lv.setUint32(0, 0x04034b50, true); // Local file header signature
    lv.setUint16(4, 20, true);         // Version needed (2.0)
    lv.setUint16(6, 0x0800, true);     // UTF-8 filename flag
    lv.setUint16(8, 0, true);          // Method 0 = STORE
    lv.setUint16(10, dosTime, true);
    lv.setUint16(12, dosDate, true);
    lv.setUint32(14, crc, true);
    lv.setUint32(18, sz, true);
    lv.setUint32(22, sz, true);
    lv.setUint16(26, nameBytes.length, true);
    lv.setUint16(28, 0, true);
    lh.set(nameBytes, 30);
    localParts.push(lh, dataBytes);

    const ch = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(ch.buffer);
    cv.setUint32(0, 0x02014b50, true); // Central directory header signature
    cv.setUint16(4, 20, true);         // Version made by
    cv.setUint16(6, 20, true);         // Version needed
    cv.setUint16(8, 0x0800, true);     // UTF-8 flag
    cv.setUint16(10, 0, true);         // STORE
    cv.setUint16(12, dosTime, true);
    cv.setUint16(14, dosDate, true);
    cv.setUint32(16, crc, true);
    cv.setUint32(20, sz, true);
    cv.setUint32(24, sz, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint16(30, 0, true);
    cv.setUint16(32, 0, true);
    cv.setUint16(34, 0, true);
    cv.setUint16(36, 0, true);
    cv.setUint32(38, 0, true);
    cv.setUint32(42, offset, true);
    ch.set(nameBytes, 46);
    centralParts.push(ch);

    offset += lh.length + dataBytes.length;
  }

  let cdSize = 0;
  for (let i = 0; i < centralParts.length; i++) cdSize += centralParts[i].length;
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(4, 0, true);
  ev.setUint16(6, 0, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, cdSize, true);
  ev.setUint32(16, offset, true);
  ev.setUint16(20, 0, true);

  const out = new Uint8Array(offset + cdSize + 22);
  let ptr = 0;
  for (let i = 0; i < localParts.length; i++) { out.set(localParts[i], ptr); ptr += localParts[i].length; }
  for (let i = 0; i < centralParts.length; i++) { out.set(centralParts[i], ptr); ptr += centralParts[i].length; }
  out.set(eocd, ptr);
  return out;
}

function listZipDirectory(rawBytes) {
  const u8 = rawBytes instanceof Uint8Array ? rawBytes : new Uint8Array(rawBytes);
  if (u8.length < 22) return null;
  const dv = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
  let eocdOff = -1;
  const minScan = Math.max(0, u8.length - 65558);
  for (let i = u8.length - 22; i >= minScan; i--) {
    if (dv.getUint32(i, true) === 0x06054b50) {
      eocdOff = i;
      break;
    }
  }
  if (eocdOff < 0) return null;
  const total = dv.getUint16(eocdOff + 10, true);
  const cdOff = dv.getUint32(eocdOff + 16, true);
  const entries = [];
  let pos = cdOff;
  for (let i = 0; i < total && pos + 46 <= u8.length; i++) {
    if (dv.getUint32(pos, true) !== 0x02014b50) break;
    const method = dv.getUint16(pos + 10, true);
    const compSize = dv.getUint32(pos + 20, true);
    const uncompSize = dv.getUint32(pos + 24, true);
    const nameLen = dv.getUint16(pos + 28, true);
    const extraLen = dv.getUint16(pos + 30, true);
    const commentLen = dv.getUint16(pos + 32, true);
    const localOff = dv.getUint32(pos + 42, true);
    const path = utf8Dec.decode(u8.subarray(pos + 46, pos + 46 + nameLen));
    entries.push({ path, method, compSize, uncompSize, localOff });
    pos += 46 + nameLen + extraLen + commentLen;
  }
  return entries;
}

async function readZipEntries(rawBytes) {
  const u8 = rawBytes instanceof Uint8Array ? rawBytes : new Uint8Array(rawBytes);
  const dir = listZipDirectory(u8);
  if (!dir) throw new Error('Invalid ZIP archive (missing End of Central Directory).');
  const dv = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
  const out = [];
  for (let i = 0; i < dir.length; i++) {
    const e = dir[i];
    if (e.path.endsWith('/')) continue;
    const lo = e.localOff;
    if (lo + 30 > u8.length || dv.getUint32(lo, true) !== 0x04034b50) continue;
    const lNameLen = dv.getUint16(lo + 26, true);
    const lExtraLen = dv.getUint16(lo + 28, true);
    const dataStart = lo + 30 + lNameLen + lExtraLen;
    const compSlice = u8.subarray(dataStart, dataStart + e.compSize);
    let data;
    if (e.method === 0) {
      data = new Uint8Array(compSlice);
    } else if (e.method === 8) {
      if (typeof DecompressionStream !== 'undefined') {
        const ds = new DecompressionStream('deflate-raw');
        const w = ds.writable.getWriter();
        w.write(compSlice);
        w.close();
        const chunks = [];
        const r = ds.readable.getReader();
        while (true) {
          const { done, value } = await r.read();
          if (done) break;
          chunks.push(value);
        }
        let tot = 0;
        for (const c of chunks) tot += c.length;
        data = new Uint8Array(tot);
        let p = 0;
        for (const c of chunks) { data.set(c, p); p += c.length; }
      } else {
        throw new Error(`Compressed ZIP entry "${e.path}" requires DecompressionStream('deflate-raw').`);
      }
    } else {
      continue;
    }
    out.push({ path: e.path, data });
  }
  return out;
}

export function isDatapackZipBytes(rawBytes) {
  const u8 = rawBytes instanceof Uint8Array ? rawBytes : new Uint8Array(rawBytes);
  if (u8.length < 30 || u8[0] !== 0x50 || u8[1] !== 0x4b) return false;
  const dir = listZipDirectory(u8);
  if (!dir || !dir.length) return false;
  let hasMcmeta = false;
  let hasDataBuild = false;
  for (let i = 0; i < dir.length; i++) {
    const p = dir[i].path.toLowerCase();
    if (p === 'pack.mcmeta' || p.endsWith('/pack.mcmeta')) hasMcmeta = true;
    if (
      p.includes('data/') &&
      (p.endsWith('.mcfunction') || (p.includes('/structure/') && p.endsWith('.nbt')) || (p.includes('/structures/') && p.endsWith('.nbt')))
    ) {
      hasDataBuild = true;
    }
  }
  return hasDataBuild || (hasMcmeta && dir.some((e) => e.path.toLowerCase().includes('data/')));
}

function sanitizeMcIdent(raw, fallback = 'build') {
  const s = String(raw || '').toLowerCase().replace(/[^a-z0-9_.-]+/g, '_').replace(/^_+|_+$/g, '');
  return s || fallback;
}

const DATAPACK_FORMAT_BY_VERSION = {
  '1.21': 48,
  '1.21.1': 48,
  '1.21.2': 57,
  '1.21.3': 57,
  '1.21.4': 61,
  '1.21.5': 71,
};

export async function exportDatapackZipBytes(circuit, opts = {}) {
  const ns = sanitizeMcIdent(opts.namespace || 'rsenginemc', 'rsenginemc');
  const fnName = sanitizeMcIdent(opts.functionName || circuit?.name || 'build', 'build');
  const maxLines = Math.max(100, Math.trunc(Number(opts.maxLines ?? 10000) || 10000));
  const includeStructure = opts.includeStructure !== false;
  const mcVersion = String(opts.mc_version || opts.mcVersion || '1.21.4');
  const packFormat = DATAPACK_FORMAT_BY_VERSION[mcVersion] ?? 61;
  const includeLoadTag = !!opts.includeLoadTag || !!opts.include_load;

  const packMcmeta = JSON.stringify({
    pack: {
      pack_format: packFormat,
      description: `RSEngineMC Studio Datapack (${mcVersion}): ${circuit?.name || fnName}`,
    },
  }, null, 2) + '\n';

  const mcfText = exportMcfunctionText(circuit, opts);
  const fnParts = splitMcfunction(mcfText, maxLines, fnName, ns);
  const zipEntries = [
    { path: 'pack.mcmeta', data: packMcmeta },
  ];
  for (const part of fnParts) {
    zipEntries.push({ path: `data/${ns}/function/${part.filename}`, data: part.content });
  }

  // W19-UX1: Auto-generate `clear.mcfunction` and `reset_inputs.mcfunction` (+ optional `load.json`)!
  const blks = Array.isArray(circuit?.blocks) ? circuit.blocks : [];
  let minX = 0, maxX = 0, minY = 0, maxY = 0, minZ = 0, maxZ = 0;
  if (blks.length) {
    minX = Math.min(...blks.map((b) => b.pos[0]));
    maxX = Math.max(...blks.map((b) => b.pos[0]));
    minY = Math.min(...blks.map((b) => b.pos[1]));
    maxY = Math.max(...blks.map((b) => b.pos[1]));
    minZ = Math.min(...blks.map((b) => b.pos[2]));
    maxZ = Math.max(...blks.map((b) => b.pos[2]));
  }
  const dx = maxX - minX, dy = maxY - minY, dz = maxZ - minZ;
  const clearLines = [
    `# Clear build volume (${dx + 1}x${dy + 1}x${dz + 1})`,
  ];
  for (let y0 = 0; y0 <= dy; y0 += 16) {
    const y1 = Math.min(dy, y0 + 15);
    for (let z0 = 0; z0 <= dz; z0 += 16) {
      const z1 = Math.min(dz, z0 + 15);
      for (let x0 = 0; x0 <= dx; x0 += 16) {
        const x1 = Math.min(dx, x0 + 15);
        clearLines.push(`fill ~${x0} ~${y0} ~${z0} ~${x1} ~${y1} ~${z1} minecraft:air`);
      }
    }
  }
  clearLines.push(`kill @e[type=!minecraft:player,dx=${dx + 1},dy=${dy + 1},dz=${dz + 1}]`);
  zipEntries.push({ path: `data/${ns}/function/clear.mcfunction`, data: clearLines.join('\n') + '\n' });

  const resetLines = [`# Reset circuit inputs to idle state`];
  const seenReset = new Set();
  for (const b of blks) {
    if (!b?.pos) continue;
    if (b.type === 'lever' || b.type === 'button') {
      const rx = b.pos[0] - minX, ry = b.pos[1] - minY, rz = b.pos[2] - minZ;
      const rk = `${rx},${ry},${rz}`;
      if (seenReset.has(rk)) continue;
      seenReset.add(rk);
      const idleBlk = { ...b, powered: false, power: 0 };
      resetLines.push(`setblock ~${rx} ~${ry} ~${rz} ${toMinecraftBlockstate(idleBlk)} replace`);
    }
  }
  if (resetLines.length === 1) resetLines.push('# No digital lever/button inputs detected');
  zipEntries.push({ path: `data/${ns}/function/reset_inputs.mcfunction`, data: resetLines.join('\n') + '\n' });

  if (includeLoadTag) {
    const loadJson = JSON.stringify({ values: [`${ns}:${fnName}`] }, null, 2) + '\n';
    zipEntries.push({ path: 'data/minecraft/tags/function/load.json', data: loadJson });
  }

  if (includeStructure && blks.length > 0) {
    const structBytes = await exportStructureNbtBytes(circuit);
    zipEntries.push({ path: `data/${ns}/structure/${fnName}.nbt`, data: structBytes });
  }
  return writeZipStore(zipEntries);
}

// ============================================================================
// W19-UX1: Pure-JS Java 1.21.4 Anvil Region (.mca) Inspector & Crop Parser
// ============================================================================
function unpackAnvilBlockStates(longs, paletteLen) {
  const out = new Int32Array(4096);
  if (paletteLen <= 1 || !longs || !longs.length) return out;
  const bits = Math.max(4, Math.ceil(Math.log2(paletteLen)));
  const perLong = Math.floor(64 / bits);
  const mask = (1n << BigInt(bits)) - 1n;
  const u64Mask = (1n << 64n) - 1n;
  const nLongs = longs.length;
  for (let i = 0; i < 4096; i++) {
    const li = Math.floor(i / perLong);
    if (li >= nLongs) break;
    const bitOff = BigInt((i % perLong) * bits);
    const lo = BigInt(longs[li]) & u64Mask;
    out[i] = Number((lo >> bitOff) & mask);
  }
  return out;
}

export function inspectRegionMcaBytes(rawBytes, filename = 'r.0.0.mca') {
  const u8 = rawBytes instanceof Uint8Array ? rawBytes : new Uint8Array(rawBytes);
  if (u8.length < 8192) {
    throw new Error('Invalid .mca Anvil region file (must be >= 8192 bytes).');
  }
  const view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
  const fm = /r\.(-?\d+)\.(-?\d+)\.mca$/i.exec(String(filename || ''));
  const rx = fm ? parseInt(fm[1], 10) : 0;
  const rz = fm ? parseInt(fm[2], 10) : 0;
  const chunks = [];
  let minCx = Infinity, maxCx = -Infinity, minCz = Infinity, maxCz = -Infinity;
  for (let lz = 0; lz < 32; lz++) {
    for (let lx = 0; lx < 32; lx++) {
      const idx = lx + lz * 32;
      const loc = view.getUint32(idx * 4, false);
      const offsetSectors = loc >>> 8;
      const sectorCount = loc & 0xff;
      if (offsetSectors < 2 || sectorCount === 0) continue;
      const offsetBytes = offsetSectors * 4096;
      if (offsetBytes + 5 > u8.length) continue;
      const ts = view.getUint32(4096 + idx * 4, false);
      const cx = rx * 32 + lx;
      const cz = rz * 32 + lz;
      chunks.push({ lx, lz, cx, cz, offsetBytes, sectorCount, timestamp: ts });
      if (cx < minCx) minCx = cx;
      if (cx > maxCx) maxCx = cx;
      if (cz < minCz) minCz = cz;
      if (cz > maxCz) maxCz = cz;
    }
  }
  if (!chunks.length) {
    minCx = maxCx = rx * 32;
    minCz = maxCz = rz * 32;
  }
  const first = chunks[0] || { cx: rx * 32, cz: rz * 32 };
  const defaultCrop = {
    minX: first.cx * 16,
    maxX: first.cx * 16 + 15,
    minY: -64,
    maxY: 319,
    minZ: first.cz * 16,
    maxZ: first.cz * 16 + 15,
  };
  return {
    filename: String(filename || 'r.0.0.mca'),
    rx,
    rz,
    totalChunks: chunks.length,
    chunks,
    minChunkX: minCx,
    maxChunkX: maxCx,
    minChunkZ: minCz,
    maxChunkZ: maxCz,
    defaultCrop,
  };
}

export async function parseRegionMcaBytes(rawBytes, crop = null, fallbackName = 'region') {
  const u8 = rawBytes instanceof Uint8Array ? rawBytes : new Uint8Array(rawBytes);
  const info = inspectRegionMcaBytes(u8, fallbackName.endsWith('.mca') ? fallbackName : `${fallbackName}.mca`);
  if (!info.chunks.length) {
    throw new Error('Anvil .mca region contains 0 populated chunks.');
  }
  const view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);

  // Determine active crop bounding box
  let minX, maxX, minY, maxY, minZ, maxZ;
  if (crop && typeof crop === 'object') {
    if (crop.chunkX !== undefined && crop.chunkZ !== undefined) {
      const rad = Math.max(0, Math.min(4, Math.trunc(Number(crop.radius ?? 0))));
      minX = (Math.trunc(Number(crop.chunkX)) - rad) * 16;
      maxX = (Math.trunc(Number(crop.chunkX)) + rad) * 16 + 15;
      minZ = (Math.trunc(Number(crop.chunkZ)) - rad) * 16;
      maxZ = (Math.trunc(Number(crop.chunkZ)) + rad) * 16 + 15;
      minY = crop.minY !== undefined ? Math.trunc(Number(crop.minY)) : -64;
      maxY = crop.maxY !== undefined ? Math.trunc(Number(crop.maxY)) : 319;
    } else {
      minX = Math.trunc(Number(crop.minX ?? info.defaultCrop.minX));
      maxX = Math.trunc(Number(crop.maxX ?? info.defaultCrop.maxX));
      minY = Math.trunc(Number(crop.minY ?? -64));
      maxY = Math.trunc(Number(crop.maxY ?? 319));
      minZ = Math.trunc(Number(crop.minZ ?? info.defaultCrop.minZ));
      maxZ = Math.trunc(Number(crop.maxZ ?? info.defaultCrop.maxZ));
    }
  } else {
    ({ minX, maxX, minY, maxY, minZ, maxZ } = info.defaultCrop);
  }
  if (minX > maxX) [minX, maxX] = [maxX, minX];
  if (minY > maxY) [minY, maxY] = [maxY, minY];
  if (minZ > maxZ) [minZ, maxZ] = [maxZ, minZ];

  const minChunkX = Math.floor(minX / 16);
  const maxChunkX = Math.floor(maxX / 16);
  const minChunkZ = Math.floor(minZ / 16);
  const maxChunkZ = Math.floor(maxZ / 16);
  const maxBlocks = Math.max(1000, Math.trunc(Number(crop?.maxBlocks ?? 150000)));

  const blockMap = new Map();
  const invMap = new Map();
  const entities = [];
  let chunksRead = 0;

  for (const ch of info.chunks) {
    if (ch.cx < minChunkX || ch.cx > maxChunkX || ch.cz < minChunkZ || ch.cz > maxChunkZ) continue;
    const off = ch.offsetBytes;
    if (off + 5 > u8.length) continue;
    const payloadLen = view.getUint32(off, false);
    const compType = u8[off + 4];
    if (payloadLen <= 1 || off + 4 + payloadLen > u8.length) continue;
    const compSlice = u8.subarray(off + 5, off + 4 + payloadLen);
    let nbtBytes;
    if (compType === 1) nbtBytes = await gunzipBytes(compSlice);
    else if (compType === 2) nbtBytes = await zlibInflateBytes(compSlice);
    else if (compType === 3) nbtBytes = compSlice;
    else continue;

    const r = new NbtReader(nbtBytes, false);
    if (r.u8Read() !== TAG_COMPOUND) continue;
    r.strRead();
    const root = r.payload(TAG_COMPOUND);
    chunksRead++;

    const sections = Array.isArray(root.sections) ? root.sections : (Array.isArray(root.Level?.Sections) ? root.Level.Sections : []);
    const baseWX = ch.cx * 16;
    const baseWZ = ch.cz * 16;
    for (const sec of sections) {
      if (!sec || typeof sec !== 'object') continue;
      const sy = Number(sec.Y ?? 0);
      const secMinY = sy * 16;
      const secMaxY = secMinY + 15;
      if (secMaxY < minY || secMinY > maxY) continue;
      const bs = sec.block_states || sec.BlockStates;
      if (!bs || !Array.isArray(bs.palette) || !bs.palette.length) continue;
      const convPal = bs.palette.map((e) => {
        const nm = stripNs(String(e?.Name || 'air')).toLowerCase();
        if (nm === 'air' || nm === 'cave_air' || nm === 'void_air') return null;
        return fromMinecraftBlockstate(e.Name || 'minecraft:air', e.Properties || {});
      });
      if (convPal.every((p) => !p)) continue;

      const indices = bs.palette.length === 1 ? null : unpackAnvilBlockStates(bs.data || [], bs.palette.length);
      for (let ly = 0; ly < 16; ly++) {
        const wy = secMinY + ly;
        if (wy < minY || wy > maxY) continue;
        for (let lz = 0; lz < 16; lz++) {
          const wz = baseWZ + lz;
          if (wz < minZ || wz > maxZ) continue;
          for (let lx = 0; lx < 16; lx++) {
            const wx = baseWX + lx;
            if (wx < minX || wx > maxX) continue;
            const pid = indices ? indices[(ly << 8) | (lz << 4) | lx] : 0;
            const tpl = convPal[pid];
            if (!tpl) continue;
            if (blockMap.size >= maxBlocks) break;
            blockMap.set(`${wx},${wy},${wz}`, { ...tpl, pos: [wx, wy, wz] });
          }
        }
      }
    }

    const blockEntities = Array.isArray(root.block_entities) ? root.block_entities : (Array.isArray(root.Level?.TileEntities) ? root.Level.TileEntities : []);
    for (const te of blockEntities) {
      if (!te || typeof te !== 'object') continue;
      const tx = Number(te.x ?? 0), ty = Number(te.y ?? 0), tz = Number(te.z ?? 0);
      const bKey = `${tx},${ty},${tz}`;
      const blk = blockMap.get(bKey);
      if (blk) {
        const inv = extractInventory(te, blk);
        if (inv) invMap.set(bKey, { pos: [tx, ty, tz], ...inv });
      }
    }

    const rawEnts = Array.isArray(root.entities) ? root.entities : (Array.isArray(root.Level?.Entities) ? root.Level.Entities : []);
    for (const re of rawEnts) {
      const ent = extractEntityFromNbt(re, 0, 0, 0);
      if (!ent?.pos) continue;
      if (
        ent.pos[0] >= minX && ent.pos[0] <= maxX + 1 &&
        ent.pos[1] >= minY && ent.pos[1] <= maxY + 1 &&
        ent.pos[2] >= minZ && ent.pos[2] <= maxZ + 1
      ) {
        entities.push(ent);
      }
    }
  }

  let bMinX = Infinity, bMinY = Infinity, bMinZ = Infinity;
  for (const b of blockMap.values()) {
    if (b.pos[0] < bMinX) bMinX = b.pos[0];
    if (b.pos[1] < bMinY) bMinY = b.pos[1];
    if (b.pos[2] < bMinZ) bMinZ = b.pos[2];
  }
  if (!Number.isFinite(bMinX)) { bMinX = minX; bMinY = minY; bMinZ = minZ; }

  const blocks = [];
  for (const b of blockMap.values()) {
    blocks.push({ ...b, pos: [b.pos[0] - bMinX, b.pos[1] - bMinY, b.pos[2] - bMinZ] });
  }
  const inventories = Array.from(invMap.values()).map((inv) => ({
    ...inv,
    pos: [inv.pos[0] - bMinX, inv.pos[1] - bMinY, inv.pos[2] - bMinZ],
  }));
  const normEnts = entities.map((e) => shiftEntityPos(e, -bMinX, -bMinY, -bMinZ));
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = {
    name: String(fallbackName || info.filename).replace(/\.mca$/i, ''),
    blocks,
    inputs,
    outputs,
    source_format: 'mca',
    chunks_read: chunksRead,
  };
  if (inventories.length) out.inventories = inventories;
  if (normEnts.length) out.entities = normEnts;
  if (bMinX !== 0 || bMinY !== 0 || bMinZ !== 0) out.we_offset = [bMinX, bMinY, bMinZ];
  return out;
}

export async function parseDatapackZipBytes(rawBytes, fallbackName = 'datapack') {
  const entries = await readZipEntries(rawBytes);
  // Prefer lossless Minecraft Structure NBT (`data/<ns>/structure/*.nbt`) when present!
  const nbtEntry = entries.find((e) => /(?:^|\/)data\/[^/]+\/structures?\/[^/]+\.nbt$/i.test(e.path));
  if (nbtEntry) {
    const base = nbtEntry.path.split('/').pop().replace(/\.nbt$/i, '') || fallbackName;
    return await parseStructureNbt(nbtEntry.data, base);
  }
  // Fallback: collect `.mcfunction` files (combining `_part_N` chunks in order if present!)
  const fnEntries = entries.filter((e) => /(?:^|\/)data\/[^/]+\/functions?\/.+\.mcfunction$/i.test(e.path));
  if (!fnEntries.length) {
    throw new Error('Datapack ZIP contains no structure .nbt or .mcfunction files.');
  }
  const partEntries = fnEntries.filter((e) => /_part_\d+\.mcfunction$/i.test(e.path));
  if (partEntries.length) {
    partEntries.sort((a, b) => {
      const na = parseInt(a.path.match(/_part_(\d+)\.mcfunction$/i)?.[1] || '0', 10);
      const nb = parseInt(b.path.match(/_part_(\d+)\.mcfunction$/i)?.[1] || '0', 10);
      return na - nb;
    });
    const combined = partEntries.map((e) => utf8Dec.decode(e.data)).join('\n');
    const base = partEntries[0].path.split('/').pop().replace(/_part_\d+\.mcfunction$/i, '') || fallbackName;
    return parseMcfunctionText(combined, base);
  }
  fnEntries.sort((a, b) => b.data.length - a.data.length);
  const best = fnEntries[0];
  const base = best.path.split('/').pop().replace(/\.mcfunction$/i, '') || fallbackName;
  return parseMcfunctionText(utf8Dec.decode(best.data), base);
}

export async function parseAnySchematicFile(filename, arrayBuffer, opts = null) {
  return linkPassengersById(await parseByFormat(filename, arrayBuffer, opts));
}

async function parseByFormat(filename, arrayBuffer, opts) {
  const lower = filename.toLowerCase();
  const base = filename.replace(/\.[^.]+$/, '');
  const u8 = new Uint8Array(arrayBuffer);
  if (lower.endsWith('.mca')) {
    return await parseRegionMcaBytes(u8, opts?.crop || null, base);
  }
  if (lower.endsWith('.zip') && isDatapackZipBytes(u8)) {
    return await parseDatapackZipBytes(u8, base);
  }
  if (lower.endsWith('.json')) {
    return JSON.parse(utf8Dec.decode(u8));
  }
  if (lower.endsWith('.mcfunction')) {
    return parseMcfunctionText(utf8Dec.decode(u8), base);
  }
  if (lower.endsWith('.mcstructure')) return await parseMcstructure(u8, base);
  if (lower.endsWith('.litematic')) return await parseLitematic(u8, base);
  if (lower.endsWith('.nbt')) return await parseStructureNbt(u8, base);
  if (lower.endsWith('.schem') || lower.endsWith('.schematic')) {
    const { root } = await readNbt(u8);
    if (root.Blocks instanceof Uint8Array && root.Data instanceof Uint8Array && !root.Palette) {
      return await parseLegacySchematic(u8, base);
    }
    return await parseSchem(u8, base);
  }
  // Sniff
  if (u8.length >= 30 && u8[0] === 0x50 && u8[1] === 0x4b && isDatapackZipBytes(u8)) {
    return await parseDatapackZipBytes(u8, base);
  }
  const textHead = utf8Dec.decode(u8.subarray(0, 64)).trim();
  if (textHead.startsWith('{')) return JSON.parse(utf8Dec.decode(u8));
  if (/^(#|\/?execute\b|\/?setblock\b|\/?fill\b|\/?summon\b|\/?data\s+merge\b|\/?clone\b|\/?kill\b)/i.test(textHead)) return parseMcfunctionText(utf8Dec.decode(u8), base);
  if (u8.length >= 4 && u8[0] === TAG_COMPOUND && u8[1] === 0 && u8[2] === 0) {
    try {
      const { root: leRoot } = await readNbtLe(u8);
      if (leRoot && leRoot.structure && leRoot.size) {
        return await parseMcstructure(u8, base);
      }
    } catch {}
  }
  const { root } = await readNbt(u8);
  if (root.Regions) return await parseLitematic(u8, base);
  if (root.palette && root.blocks) return await parseStructureNbt(u8, base);
  if (root.Blocks instanceof Uint8Array && root.Data instanceof Uint8Array && !root.Palette) {
    return await parseLegacySchematic(u8, base);
  }
  return await parseSchem(u8, base);
}
