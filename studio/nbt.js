/**
 * Zero-dependency Binary NBT + Minecraft Schematic I/O for Browser & Node.js.
 * Supports:
 *   - Litematica (.litematic) read & write (exact 64-bit BigInt packed LongArray + negative sizes + TileEntities)
 *   - Sponge Schematic v2 & v3 (.schem) read & write
 *   - Vanilla Minecraft Structure (.nbt) read
 *   - Minecraft .mcfunction export
 *   - RSEngineMC .json read & write
 */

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

const ITEM_FRAME_FACING_BYTE = { down: 0, up: 1, north: 2, south: 3, west: 4, east: 5 };
const ITEM_FRAME_BYTE_TO_FACING = ['down', 'up', 'north', 'south', 'west', 'east'];

const ARMOR_STAND_POSE_KEYS = ['Head', 'Body', 'LeftArm', 'RightArm', 'LeftLeg', 'RightLeg'];

function buildEquipmentItemNbt(it) {
  if (!it || typeof it !== 'object' || !it.item) return {};
  const nm = String(it.item);
  return {
    id: tStr(nm.includes(':') ? nm : `minecraft:${nm}`),
    count: tInt(Math.max(1, Number(it.count || 1))),
  };
}

function extractEquipmentList(rawList, expectedLen) {
  if (!Array.isArray(rawList)) return null;
  const out = [];
  let hasAny = false;
  for (let i = 0; i < Math.max(expectedLen, rawList.length); i++) {
    const it = rawList[i];
    if (it && typeof it === 'object' && it.id) {
      hasAny = true;
      out.push({ item: stripNs(String(it.id)), count: Number(it.count ?? it.Count ?? 1) });
    } else {
      out.push(null);
    }
  }
  return hasAny ? out.slice(0, expectedLen) : null;
}

function attachCommonEntityNbt(ent, data) {
  if (ent.custom_name !== undefined && ent.custom_name !== '') data.CustomName = tText(ent.custom_name);
  if (ent.custom_name_visible) data.CustomNameVisible = tByte(1);
  if (ent.persistence_required) data.PersistenceRequired = tByte(1);
  if (ent.no_ai) data.NoAI = tByte(1);
  if (ent.silent) data.Silent = tByte(1);
  if (ent.invulnerable) data.Invulnerable = tByte(1);
  if (ent.no_gravity) data.NoGravity = tByte(1);
  if (ent.glowing || Number(ent.glowing_ticks || 0) > 0) data.Glowing = tByte(1);
}

function readCommonEntityNbt(nbt, ent) {
  if (nbt.CustomName !== undefined && nbt.CustomName !== '') {
    ent.custom_name = parseNbtTextValue(nbt.CustomName);
  }
  if (Number(nbt.CustomNameVisible || 0) !== 0) ent.custom_name_visible = true;
  if (Number(nbt.PersistenceRequired || 0) !== 0) ent.persistence_required = true;
  if (Number(nbt.NoAI || 0) !== 0) ent.no_ai = true;
  if (Number(nbt.Silent || 0) !== 0) ent.silent = true;
  if (Number(nbt.Invulnerable || 0) !== 0) ent.invulnerable = true;
  if (Number(nbt.NoGravity || 0) !== 0) ent.no_gravity = true;
  if (Number(nbt.Glowing || 0) !== 0) ent.glowing = true;
}

function shiftEntityPos(e, dx, dy, dz) {
  const out = {
    ...e,
    pos: [e.pos[0] + dx, e.pos[1] + dy, e.pos[2] + dz],
  };
  if (Array.isArray(e.beam_target) && e.beam_target.length >= 3) {
    out.beam_target = [e.beam_target[0] + dx, e.beam_target[1] + dy, e.beam_target[2] + dz];
  }
  if (Array.isArray(e.trident_owner_pos) && e.trident_owner_pos.length >= 3) {
    out.trident_owner_pos = [e.trident_owner_pos[0] + dx, e.trident_owner_pos[1] + dy, e.trident_owner_pos[2] + dz];
  }
  if (Array.isArray(e.passengers) && e.passengers.length) {
    out.passengers = e.passengers.map((p) => shiftEntityPos(p, dx, dy, dz));
  }
  return out;
}

const ENTITY_EFFECT_TICK_MAP = [
  ['levitation_ticks', 'levitation'],
  ['dolphins_grace_ticks', 'dolphins_grace'],
  ['fire_resistance_ticks', 'fire_resistance'],
  ['water_breathing_ticks', 'water_breathing'],
  ['swiftness_ticks', 'speed'],
  ['poison_ticks', 'poison'],
  ['slowness_ticks', 'slowness'],
  ['weakness_ticks', 'weakness'],
  ['wither_ticks', 'wither'],
  ['regeneration_ticks', 'regeneration'],
  ['absorption_ticks', 'absorption'],
  ['strength_ticks', 'strength'],
  ['resistance_ticks', 'resistance'],
  ['infested_ticks', 'infested'],
  ['oozing_ticks', 'oozing'],
  ['weaving_ticks', 'weaving'],
  ['wind_charged_ticks', 'wind_charged'],
  ['invisibility_ticks', 'invisibility'],
  ['hunger_ticks', 'hunger'],
  ['mining_fatigue_ticks', 'mining_fatigue'],
];
const EFFECT_ID_TO_TICK_FIELD = Object.fromEntries(ENTITY_EFFECT_TICK_MAP.map(([f, id]) => [id, f]));
EFFECT_ID_TO_TICK_FIELD.swiftness = 'swiftness_ticks';

const AXOLOTL_VARIANT_NAMES = ['lucy', 'wild', 'gold', 'cyan', 'blue'];
const PARROT_VARIANT_NAMES = ['red_blue', 'blue', 'green', 'yellow_blue', 'gray'];
const RABBIT_VARIANT_NAMES = { 0: 'brown', 1: 'white', 2: 'black', 3: 'white_splotched', 4: 'gold', 5: 'salt', 99: 'evil' };
const FROG_VARIANT_NAMES = ['temperate', 'cold', 'warm'];
const EQUID_MOBS = new Set(['horse', 'donkey', 'camel']);
const ZOMBIE_LIKE_BABIES = new Set(['zombie', 'zombie_villager', 'husk', 'drowned', 'zombified_piglin', 'piglin', 'zoglin']);

// Engine state the game does not save itself. Written in PascalCase (play_dead_ticks as PlayDeadTicks);
// Minecraft ignores unknown tags.
const ENGINE_INT_TAGS = [
  'shield_raised_ticks', 'shield_disabled_ticks', 'fatal_poison_ticks', 'play_dead_ticks', 'axolotl_dry_ticks',
  'camel_dash_cooldown', 'drink_timer', 'door_break_ticks',
  'fishing_lure', 'fishing_luck', 'fishing_wait_ticks', 'fishing_hook_ticks', 'fishing_bite_ticks',
];
const ENGINE_BOOL_TAGS = ['allay_dancing', 'parrot_dancing', 'parrot_tamed', 'trident_returning', 'trident_returned', 'fishing_open_water'];
const ENGINE_STR_TAGS = ['parrot_mimic_kind', 'drinking_item'];

const withNs = (s) => (String(s).includes(':') ? String(s) : `minecraft:${s}`);
const pascalTag = (s) => s.split('_').map((w) => w[0].toUpperCase() + w.slice(1)).join('');
const readEngineTag = (nbt, field) => nbt[field] ?? nbt[pascalTag(field)];

/** Variant as an index, from the engine's number field or from a name in `variant`. */
function variantIndex(ent, field, names) {
  const raw = ent[field] ?? ent.variant;
  if (raw === undefined || raw === null || raw === '') return null;
  if (typeof raw === 'number') return raw;
  const s = stripNs(String(raw)).toLowerCase();
  if (/^\d+$/.test(s)) return Number(s);
  const hit = Object.entries(names).find(([, n]) => n === s || (s === 'grey' && n === 'gray'));
  return hit ? Number(hit[0]) : null;
}

function enchantedItem(id, levels) {
  const lv = {};
  for (const [k, v] of Object.entries(levels)) if (Number(v) > 0) lv[`minecraft:${k}`] = tInt(Number(v));
  const item = { id: tStr(withNs(id)), count: tInt(1) };
  if (Object.keys(lv).length) item.components = { 'minecraft:enchantments': { levels: lv } };
  return item;
}

function itemEnchantLevel(item, ench) {
  const encs = item?.components?.['minecraft:enchantments'];
  const lv = encs?.levels || encs;
  const v = lv?.[`minecraft:${ench}`] ?? lv?.[ench]
    ?? (item?.tag?.Enchantments || []).find?.((e) => stripNs(String(e?.id || '')) === ench)?.lvl;
  return Number(v || 0);
}

/** Wave 20 and 21 engine fields, under the tag names Java 1.21.4 uses. */
function attachWaveEntityNbt(ent, mob, data) {
  for (const f of ENGINE_INT_TAGS) if (Number(ent[f] || 0) > 0) data[pascalTag(f)] = tInt(Math.round(Number(ent[f])));
  for (const f of ENGINE_BOOL_TAGS) if (ent[f]) data[pascalTag(f)] = tByte(1);
  for (const f of ENGINE_STR_TAGS) if (ent[f]) data[pascalTag(f)] = tStr(stripNs(String(ent[f])));
  if (Number(ent.absorption_hp || 0) > 0) data.AbsorptionAmount = tFloat(ent.absorption_hp);
  if (!mob) return;

  if (ent.baby && ZOMBIE_LIKE_BABIES.has(mob)) data.IsBaby = tByte(1);
  if (mob === 'axolotl' || mob === 'parrot') {
    const names = mob === 'axolotl' ? AXOLOTL_VARIANT_NAMES : PARROT_VARIANT_NAMES;
    const v = variantIndex(ent, `${mob}_variant`, names);
    if (v !== null) {
      delete data.variant;
      data.Variant = tInt(Math.max(0, Math.min(names.length - 1, v)));
    }
  } else if (mob === 'rabbit') {
    const v = variantIndex(ent, 'rabbit_variant', RABBIT_VARIANT_NAMES);
    if (v !== null) {
      delete data.variant;
      data.RabbitType = tInt(v === 99 ? 99 : Math.max(0, Math.min(5, v)));
    }
    if (Number(ent.rabbit_more_carrot_ticks || 0) > 0) data.MoreCarrotTicks = tInt(Number(ent.rabbit_more_carrot_ticks));
  } else if (mob === 'frog') {
    const v = variantIndex(ent, 'frog_variant', FROG_VARIANT_NAMES);
    if (v !== null) data.variant = tStr(withNs(FROG_VARIANT_NAMES[v] || 'temperate'));
  } else if (mob === 'fox' && typeof ent.variant === 'string' && ent.variant) {
    delete data.variant;
    data.Type = tStr(stripNs(ent.variant));
  } else if ((mob === 'cat' || mob === 'wolf') && typeof ent.variant === 'string' && ent.variant) {
    data.variant = tStr(withNs(ent.variant));
  } else if (mob === 'sheep' && ent.color === undefined && ent.sheep_color !== undefined) {
    data.Color = tByte(Math.max(0, Math.min(15, Number(ent.sheep_color) | 0)));
  } else if (mob === 'allay') {
    if (Number(ent.allay_duplication_cooldown || 0) > 0) {
      data.DuplicationCooldown = tLong(Math.round(Number(ent.allay_duplication_cooldown)));
      data.CanDuplicate = tByte(0);
    }
  } else if (mob === 'vindicator') {
    if (ent.vindicator_johnny) data.Johnny = tByte(1);
  } else if (mob === 'tadpole') {
    data.Age = tInt(Math.max(0, Math.min(24000, Math.round(Number(ent.tadpole_age || 0)))));
  } else if (mob === 'wandering_trader') {
    if (ent.trader_despawn_ticks !== undefined) data.DespawnDelay = tInt(Math.round(Number(ent.trader_despawn_ticks)));
  } else if (EQUID_MOBS.has(mob)) {
    data.Tame = tByte(ent.tamed ? 1 : 0);
    if (ent.saddled) data.SaddleItem = { id: tStr('minecraft:saddle'), count: tInt(1) };
    if (mob === 'horse') {
      if (ent.horse_variant !== undefined) {
        delete data.variant;
        data.Variant = tInt(Number(ent.horse_variant) | 0);
      }
      if (ent.horse_armor) data.body_armor_item = { id: tStr(withNs(ent.horse_armor)), count: tInt(1) };
    }
    if (mob === 'donkey') {
      data.ChestedHorse = tByte(ent.has_chest ? 1 : 0);
      if (ent.has_chest) data.Items = tList(TAG_COMPOUND, buildItemsNbtList(ent.mob_inventory?.slots || []));
    }
    if (mob === 'camel') data.LastPoseTick = tLong(ent.camel_sitting ? -1 : 0);
    const attrs = [];
    const attr = (id, base) => {
      if (base !== undefined && base !== null) attrs.push({ id: tStr(`minecraft:${id}`), base: tDouble(base) });
    };
    attr('max_health', ent.max_health);
    attr('jump_strength', ent.horse_jump_strength);
    attr('movement_speed', ent.horse_speed);
    if (attrs.length) data.attributes = tList(TAG_COMPOUND, attrs);
  }
}

const BEDROCK_ATTRIBUTE_IDS = { max_health: 'health', jump_strength: 'horse.jump_strength', movement_speed: 'movement' };

function readAttributeBase(nbt, name) {
  const list = Array.isArray(nbt.attributes) ? nbt.attributes : (Array.isArray(nbt.Attributes) ? nbt.Attributes : []);
  for (const a of list) {
    const id = stripNs(String(a?.id ?? a?.Name ?? '')).replace(/^(generic|horse)\./, '');
    if (id === name) return Number(a.base ?? a.Base);
    if (id === BEDROCK_ATTRIBUTE_IDS[name]) return Number((name === 'max_health' ? a.Max : undefined) ?? a.Base);
  }
  return undefined;
}

function readWaveEntityNbt(nbt, mob, ent) {
  for (const f of ENGINE_INT_TAGS) {
    const v = Number(readEngineTag(nbt, f) || 0);
    if (v > 0) ent[f] = v;
  }
  for (const f of ENGINE_BOOL_TAGS) if (Number(readEngineTag(nbt, f) || 0) !== 0) ent[f] = true;
  for (const f of ENGINE_STR_TAGS) {
    const v = readEngineTag(nbt, f);
    if (v) ent[f] = stripNs(String(v));
  }
  if (Number(nbt.AbsorptionAmount || 0) > 0) ent.absorption_hp = Number(nbt.AbsorptionAmount);
  if (!mob) return;

  if (Number(nbt.IsBaby || 0) !== 0) ent.baby = true;
  if (mob === 'axolotl' || mob === 'parrot') {
    const names = mob === 'axolotl' ? AXOLOTL_VARIANT_NAMES : PARROT_VARIANT_NAMES;
    const v = variantIndex({ variant: nbt.Variant ?? nbt.variant }, 'none', names);
    if (v !== null) {
      ent[`${mob}_variant`] = Math.max(0, Math.min(names.length - 1, v));
      ent.variant = names[ent[`${mob}_variant`]];
    }
  } else if (mob === 'rabbit') {
    const v = variantIndex({ variant: nbt.RabbitType ?? nbt.Variant ?? nbt.variant }, 'none', RABBIT_VARIANT_NAMES);
    if (v !== null) {
      ent.rabbit_variant = v === 99 ? 99 : Math.max(0, Math.min(5, v));
      ent.variant = RABBIT_VARIANT_NAMES[ent.rabbit_variant];
    }
    if (Number(nbt.MoreCarrotTicks || 0) > 0) ent.rabbit_more_carrot_ticks = Number(nbt.MoreCarrotTicks);
  } else if (mob === 'frog') {
    const v = variantIndex({ variant: nbt.variant ?? nbt.Variant }, 'none', FROG_VARIANT_NAMES);
    if (v !== null) {
      ent.frog_variant = v;
      ent.variant = FROG_VARIANT_NAMES[v] || 'temperate';
    }
  } else if (mob === 'fox' && typeof nbt.Type === 'string') {
    ent.variant = stripNs(nbt.Type);
  } else if (mob === 'sheep' && ent.color !== undefined) {
    ent.sheep_color = DYE_NAME_TO_INT[ent.color] ?? 0;
  } else if (mob === 'allay') {
    if (Number(nbt.DuplicationCooldown || 0) > 0) ent.allay_duplication_cooldown = Number(nbt.DuplicationCooldown);
  } else if (mob === 'vindicator') {
    if (Number(nbt.Johnny || 0) !== 0 || parseNbtTextValue(nbt.CustomName) === 'Johnny') ent.vindicator_johnny = true;
  } else if (mob === 'tadpole') {
    ent.tadpole_age = Math.max(0, Math.min(24000, Number(nbt.Age || 0)));
  } else if (mob === 'wandering_trader') {
    if (nbt.DespawnDelay !== undefined) ent.trader_despawn_ticks = Number(nbt.DespawnDelay);
  } else if (EQUID_MOBS.has(mob)) {
    // Java 1.21.4 first, then 1.21.5+ `equipment`, older Java and Bedrock layouts.
    if (Number(nbt.Tame ?? nbt.IsTamed ?? 0) !== 0) ent.tamed = true;
    if (nbt.SaddleItem?.id || nbt.equipment?.saddle?.id || Number(nbt.Saddle ?? nbt.Saddled ?? 0) !== 0) ent.saddled = true;
    if (mob === 'horse') {
      if (nbt.Variant !== undefined) {
        ent.horse_variant = nbt.MarkVariant !== undefined
          ? (Number(nbt.Variant) & 0xff) | (Number(nbt.MarkVariant) << 8)
          : Number(nbt.Variant);
        delete ent.variant;
      }
      const armor = nbt.body_armor_item?.id || nbt.body_armor_item?.Name || nbt.equipment?.body?.id || nbt.ArmorItem?.id;
      if (armor) ent.horse_armor = stripNs(String(armor));
    }
    if (mob === 'donkey' && Number(nbt.ChestedHorse ?? nbt.Chested ?? 0) !== 0) {
      ent.has_chest = true;
      const bedrock = Array.isArray(nbt.ChestItems);
      const items = (bedrock ? nbt.ChestItems : (Array.isArray(nbt.Items) ? nbt.Items : [])).filter((it) => it?.id || it?.Name);
      // Before 1.20.5 the chest started at slot 2, after the saddle and armour slots.
      const shift = !bedrock && items.some((it) => Number(it.Slot) > 14 || it.Count !== undefined) ? 2 : 0;
      ent.mob_inventory = {
        slots: items.map((it) => {
          const item = stripNs(String(it.id || it.Name));
          const max = maxStackForItem(item);
          return { slot: Number(it.Slot || 0) - shift, item, count: Math.min(max, Number(it.count ?? it.Count ?? 1)), max_stack: max };
        }).filter((s) => s.slot >= 0 && s.slot < 15),
      };
    }
    if (mob === 'camel' && Number(nbt.LastPoseTick || 0) < 0) ent.camel_sitting = true;
    const maxHp = readAttributeBase(nbt, 'max_health');
    const jump = readAttributeBase(nbt, 'jump_strength');
    const speed = readAttributeBase(nbt, 'movement_speed');
    if (maxHp !== undefined) ent.max_health = maxHp;
    if (jump !== undefined) ent.horse_jump_strength = jump;
    if (speed !== undefined) ent.horse_speed = speed;
  }
}

/** Rewrites the tags Bedrock spells differently, on the entity and everything riding it. */
function toBedrockEntityTags(ent, data) {
  if (data.CustomName) data.CustomName = tStr(String(ent.custom_name));
  const mob = String(ent.mob || '').toLowerCase();
  if (EQUID_MOBS.has(mob)) {
    for (const k of ['Tame', 'SaddleItem', 'ChestedHorse', 'Items', 'attributes']) delete data[k];
    data.IsTamed = tByte(ent.tamed ? 1 : 0);
    data.Saddled = tByte(ent.saddled ? 1 : 0);
    if (mob === 'horse' && ent.horse_variant !== undefined) {
      data.Variant = tInt(Number(ent.horse_variant) & 0xff);
      data.MarkVariant = tInt((Number(ent.horse_variant) >> 8) & 0xff);
    }
    if (ent.horse_armor && mob === 'horse') data.body_armor_item = bedrockItem({ item: ent.horse_armor, count: 1 });
    if (mob === 'donkey') {
      data.Chested = tByte(ent.has_chest ? 1 : 0);
      if (ent.has_chest) {
        data.ChestItems = tList(TAG_COMPOUND, (ent.mob_inventory?.slots || []).map((s) => ({ Slot: tByte(s.slot), ...bedrockItem(s) })));
      }
    }
    const attrs = [];
    for (const [name, val] of [['max_health', ent.max_health], ['jump_strength', ent.horse_jump_strength], ['movement_speed', ent.horse_speed]]) {
      if (val === undefined || val === null) continue;
      attrs.push({ Name: tStr(`minecraft:${BEDROCK_ATTRIBUTE_IDS[name]}`), Base: tFloat(val), Current: tFloat(val), Max: tFloat(val) });
    }
    if (attrs.length) data.Attributes = tList(TAG_COMPOUND, attrs);
  }
  // entityToNbtData keeps riders in order, so the two lists line up.
  const riders = data.Passengers?.value?.items || data.Passengers?.value || data.Passengers?.items;
  if (Array.isArray(riders) && riders.length === ent.passengers?.length) {
    riders.forEach((r, i) => toBedrockEntityTags(ent.passengers[i], r));
  }
}

const bedrockItem = (s) => ({ Name: tStr(withNs(s.item)), Count: tByte(s.count || 1), Damage: tShort(0), WasPickedUp: tByte(0) });

/** Entities to write, with riders linked by id (`passenger`, `passenger2`) nested under what they ride. */
function exportableEntities(circuit) {
  const list = circuit?.entities || [];
  if (!list.some((e) => e?.passenger !== undefined || e?.passenger2 !== undefined)) return list;
  const byId = new Map(list.filter((e) => e?.id !== undefined).map((e) => [e.id, e]));
  const nested = new Set();
  const nest = (e, path) => {
    const riders = [e.passenger, e.passenger2]
      .filter((id) => id !== undefined && id !== null && byId.has(id) && !path.has(id))
      .map((id) => {
        nested.add(id);
        return nest(byId.get(id), new Set([...path, id]));
      });
    return riders.length ? { ...e, passengers: [...(e.passengers || []), ...riders] } : e;
  };
  const built = list.map((e) => [e, e ? nest(e, new Set([e.id])) : e]);
  return built.filter(([e]) => e && !nested.has(e.id)).map(([, out]) => out);
}

/** The engine links riders by id, so nested passengers become entities of their own. */
function linkPassengersById(circuit) {
  const list = circuit?.entities;
  if (!Array.isArray(list) || !list.some((e) => e?.passengers?.length)) return circuit;
  let nextId = Math.max(0, ...list.map((e) => Number(e.id) || 0)) + 1;
  const out = [];
  const add = (e) => {
    const { passengers, ...ent } = e;
    if (ent.id === undefined) ent.id = nextId++;
    out.push(ent);
    (passengers || []).slice(0, 2).forEach((p, i) => { ent[i ? 'passenger2' : 'passenger'] = add(p); });
    return ent.id;
  };
  list.forEach(add);
  return { ...circuit, entities: out };
}

function entityToNbtData(ent, minX, minY, minZ) {
  if (!ent || !ent.pos) return null;
  const et = String(ent.type || ent.kind || '').toLowerCase();
  const rx = Number(ent.pos[0] || 0) - minX;
  const ry = Number(ent.pos[1] || 0) - minY;
  const rz = Number(ent.pos[2] || 0) - minZ;
  const vel = Array.isArray(ent.vel) && ent.vel.length >= 3 ? ent.vel.map(Number) : [0, 0, 0];

  let mcId = `minecraft:${et || 'item'}`;
  const data = {
    Motion: tList(TAG_DOUBLE, vel),
    Rotation: tList(TAG_FLOAT, [Number(ent.yaw || 0), Number(ent.pitch || 0)]),
  };

  if (et === 'mob') {
    mcId = `minecraft:${String(ent.mob || 'sheep').toLowerCase()}`;
    if (ent.health !== undefined) data.Health = tFloat(ent.health);
    if (ent.sheared) data.Sheared = tByte(1);
    if (ent.baby) data.Age = tInt(-24000);
    if ((ent.on_fire | 0) > 0) data.Fire = tShort(ent.on_fire | 0);
    if (ent.charged || ent.powered) data.powered = tByte(1);
    if (ent.mooshroom_brown) data.Type = tStr('brown');
    else if (ent.variant_type !== undefined) {
      data.Type = typeof ent.variant_type === 'number' ? tInt(ent.variant_type) : tStr(String(ent.variant_type));
    }
    if (ent.color !== undefined) {
      const colIdx = typeof ent.color === 'number'
        ? Math.max(0, Math.min(15, Math.round(ent.color)))
        : (DYE_NAME_TO_INT[stripNs(String(ent.color)).toLowerCase()] ?? 0);
      data.Color = tByte(colIdx);
    }
    if (ent.profession || ent.villager_type || ent.villager_level !== undefined) {
      const prof = String(ent.profession || 'none');
      const vtype = String(ent.villager_type || 'plains');
      data.VillagerData = {
        profession: tStr(prof.includes(':') ? prof : `minecraft:${prof}`),
        type: tStr(vtype.includes(':') ? vtype : `minecraft:${vtype}`),
        level: tInt(Number(ent.villager_level ?? 1)),
      };
    }
    const oxVal = ent.oxidation !== undefined ? ent.oxidation : ent.copper_oxidation;
    if (oxVal !== undefined) {
      data.oxidation = typeof oxVal === 'number' ? tInt(oxVal) : tStr(String(oxVal));
    }
    const szVal = ent.slime_size !== undefined ? ent.slime_size : ent.size;
    if (szVal !== undefined) data.Size = tInt(Number(szVal));
    if (ent.variant !== undefined && ent.variant !== '') {
      data.variant = typeof ent.variant === 'number' ? tInt(ent.variant) : tStr(String(ent.variant));
    }
    if (ent.cured_count !== undefined && Number(ent.cured_count) > 0) {
      data.cured_count = tInt(Number(ent.cured_count));
    }
    if (ent.armadillo_rolled) {
      data.state = tStr('scared');
      data.armadillo_rolled = tByte(1);
    }
    if (ent.gold_armor_pieces !== undefined) {
      data.gold_armor_pieces = tInt(Number(ent.gold_armor_pieces));
    }
    if (ent.leather_armor_pieces !== undefined && Number(ent.leather_armor_pieces) > 0) {
      data.leather_armor_pieces = tInt(Number(ent.leather_armor_pieces));
    }
    if (ent.helmet_durability !== undefined && Number(ent.helmet_durability) > 0) {
      data.helmet_durability = tInt(Number(ent.helmet_durability));
    }
    if (Number(ent.frost_walker_level || 0) > 0) {
      data.frost_walker_level = tInt(Number(ent.frost_walker_level));
    }
    // Wave 18 & Wave 19 Mob NBT Parity Tags
    if (ent.enderman_held_block) {
      const blk = String(ent.enderman_held_block);
      data.carriedBlockState = { Name: tStr(blk.includes(':') ? blk : `minecraft:${blk}`) };
    }
    if (ent.shulker_peek !== undefined && Number(ent.shulker_peek) >= 0) {
      data.Peek = tByte(Math.max(0, Math.min(100, Math.round(Number(ent.shulker_peek)))));
    }
    if (ent.strider_shivering) data.strider_shivering = tByte(1);
    if (Number(ent.zombified_piglin_anger || 0) > 0) data.AngerTime = tInt(Number(ent.zombified_piglin_anger));
    if (ent.goat_left_horn === false) data.HasLeftHorn = tByte(0);
    else if (ent.goat_left_horn === true) data.HasLeftHorn = tByte(1);
    if (ent.goat_right_horn === false) data.HasRightHorn = tByte(0);
    else if (ent.goat_right_horn === true) data.HasRightHorn = tByte(1);
    if (ent.goat_screaming) data.IsScreamingGoat = tByte(1);
    if (ent.puffer_state !== undefined && Number(ent.puffer_state) >= 0) {
      data.PuffState = tInt(Math.max(0, Math.min(2, Math.round(Number(ent.puffer_state)))));
    }
    if (Number(ent.creeper_swell || 0) > 0) data.creeper_swell = tInt(Number(ent.creeper_swell));
    if (Number(ent.vex_life_ticks || 0) > 0) data.LifeTicks = tInt(Number(ent.vex_life_ticks));
    if (Number(ent.air_lost || 0) > 0) data.Air = tShort(Math.max(0, 300 - Number(ent.air_lost)));
    if (ent.crackiness !== undefined && ent.crackiness !== '') {
      data.crackiness = typeof ent.crackiness === 'number' ? tInt(ent.crackiness) : tStr(String(ent.crackiness));
    }
    if (Number(ent.guardian_beam_ticks || 0) > 0) data.guardian_beam_ticks = tInt(Number(ent.guardian_beam_ticks));
    if (ent.is_immune_to_zombification) data.IsImmuneToZombification = tByte(1);
    if (Array.isArray(ent.workstation_pos) && ent.workstation_pos.length >= 3) {
      const wp = [
        Math.round(Number(ent.workstation_pos[0]) - minX),
        Math.round(Number(ent.workstation_pos[1]) - minY),
        Math.round(Number(ent.workstation_pos[2]) - minZ),
      ];
      data.workstation_pos = tIntArr(wp);
      data.Brain = {
        memories: {
          'minecraft:job_site': {
            value: { pos: tIntArr(wp), dimension: tStr('minecraft:overworld') },
          },
        },
      };
    }
    if (Number(ent.restocks_today || 0) > 0) data.RestocksToday = tInt(Number(ent.restocks_today));
    if (Number(ent.trade_uses || 0) > 0) data.trade_uses = tInt(Number(ent.trade_uses));
    if (Number(ent.sniffer_dig_ticks || 0) > 0) data.sniffer_dig_ticks = tInt(Number(ent.sniffer_dig_ticks));
    if (Number(ent.blaze_charge_ticks || 0) > 0) data.blaze_charge_ticks = tInt(Number(ent.blaze_charge_ticks));
    if (Number(ent.ravager_stun_ticks || 0) > 0) data.StunTick = tInt(Number(ent.ravager_stun_ticks));
    if (Number(ent.ravager_roar_ticks || 0) > 0) data.RoarTick = tInt(Number(ent.ravager_roar_ticks));

    // Java 1.21.4 `active_effects` list from explicit array OR individual *_ticks fields
    const effMap = new Map();
    if (Array.isArray(ent.active_effects)) {
      for (const ef of ent.active_effects) {
        if (!ef) continue;
        const eid = stripNs(typeof ef === 'string' ? ef : String(ef.id || ef.effect || ef.name || ''));
        if (!eid) continue;
        effMap.set(eid, {
          duration: Math.max(1, Number(ef.duration ?? ef.ticks ?? 200)),
          amplifier: Math.max(0, Number(ef.amplifier ?? 0)),
        });
      }
    }
    for (const [fName, effId] of ENTITY_EFFECT_TICK_MAP) {
      const dur = Number(ent[fName] || 0);
      if (dur > 0 && !effMap.has(effId)) {
        effMap.set(effId, { duration: Math.round(dur), amplifier: 0 });
      }
    }
    if (effMap.size > 0) {
      const effList = [];
      for (const [effId, info] of effMap.entries()) {
        effList.push({
          id: tStr(`minecraft:${effId}`),
          duration: tInt(info.duration),
          amplifier: tByte(info.amplifier),
          show_particles: tByte(1),
        });
      }
      data.active_effects = tList(TAG_COMPOUND, effList);
    }

    if (Array.isArray(ent.armor_items) && ent.armor_items.length) {
      const padded = [0, 1, 2, 3].map((i) => buildEquipmentItemNbt(ent.armor_items[i]));
      if (ent.boots && !padded[0].id) padded[0] = buildEquipmentItemNbt({ item: ent.boots, count: 1 });
      if (ent.leggings && !padded[1].id) padded[1] = buildEquipmentItemNbt({ item: ent.leggings, count: 1 });
      if (ent.chestplate && !padded[2].id) padded[2] = buildEquipmentItemNbt({ item: ent.chestplate, count: 1 });
      if (ent.helmet && !padded[3].id) padded[3] = buildEquipmentItemNbt({ item: ent.helmet, count: 1 });
      if (Number(ent.frost_walker_level || 0) > 0 && padded[0].id) {
        padded[0].components = { 'minecraft:enchantments': { levels: { 'minecraft:frost_walker': tInt(Number(ent.frost_walker_level)) } } };
      }
      data.ArmorItems = tList(TAG_COMPOUND, padded);
    } else if (ent.helmet || ent.chestplate || ent.leggings || ent.boots) {
      const bSlot = ent.boots ? buildEquipmentItemNbt({ item: ent.boots, count: 1 }) : {};
      if (Number(ent.frost_walker_level || 0) > 0 && bSlot.id) {
        bSlot.components = { 'minecraft:enchantments': { levels: { 'minecraft:frost_walker': tInt(Number(ent.frost_walker_level)) } } };
      }
      const lSlot = ent.leggings ? buildEquipmentItemNbt({ item: ent.leggings, count: 1 }) : {};
      const cSlot = ent.chestplate ? buildEquipmentItemNbt({ item: ent.chestplate, count: 1 }) : {};
      const hSlot = ent.helmet ? buildEquipmentItemNbt({ item: ent.helmet, count: 1 }) : {};
      data.ArmorItems = tList(TAG_COMPOUND, [bSlot, lSlot, cSlot, hSlot]);
    }
    if (Array.isArray(ent.hand_items) && ent.hand_items.length) {
      const padded = [0, 1].map((i) => buildEquipmentItemNbt(ent.hand_items[i]));
      if (ent.offhand_item && !padded[1].id) padded[1] = buildEquipmentItemNbt({ item: ent.offhand_item, count: 1 });
      data.HandItems = tList(TAG_COMPOUND, padded);
    } else {
      const held = ent.held_item || ent.allay_held_item || ent.hand_item || '';
      const offh = ent.offhand_item || ent.off_hand || ent.offhand || '';
      if (held || offh) {
        const mainSlot = held ? { id: tStr(String(held).includes(':') ? String(held) : `minecraft:${held}`), count: tInt(1) } : {};
        const offSlot = offh ? { id: tStr(String(offh).includes(':') ? String(offh) : `minecraft:${offh}`), count: tInt(1) } : {};
        data.HandItems = tList(TAG_COMPOUND, [mainSlot, offSlot]);
      }
    }
    if (ent.inventory?.slots?.length) {
      data.Inventory = tList(TAG_COMPOUND, buildItemsNbtList(ent.inventory.slots));
    }
    attachWaveEntityNbt(ent, stripNs(mcId), data);
  } else if (et === 'armor_stand') {
    mcId = 'minecraft:armor_stand';
    if (Array.isArray(ent.armor_items) && ent.armor_items.length) {
      data.ArmorItems = tList(TAG_COMPOUND, [0, 1, 2, 3].map((i) => buildEquipmentItemNbt(ent.armor_items[i])));
    }
    if (Array.isArray(ent.hand_items) && ent.hand_items.length) {
      data.HandItems = tList(TAG_COMPOUND, [0, 1].map((i) => buildEquipmentItemNbt(ent.hand_items[i])));
    }
    if (ent.show_arms) data.ShowArms = tByte(1);
    if (ent.no_base_plate) data.NoBasePlate = tByte(1);
    if (ent.small) data.Small = tByte(1);
    if (ent.invisible) data.Invisible = tByte(1);
    if (ent.marker) data.Marker = tByte(1);
    if (ent.pose && typeof ent.pose === 'object') {
      const poseTag = {};
      let hasPose = false;
      for (const pk of ARMOR_STAND_POSE_KEYS) {
        const snake = pk.replace(/([a-z])([A-Z])/g, '$1_$2').toLowerCase();
        const arr = ent.pose[pk] || ent.pose[pk.toLowerCase()] || ent.pose[snake];
        if (Array.isArray(arr) && arr.length >= 3) {
          poseTag[pk] = tList(TAG_FLOAT, [Number(arr[0] || 0), Number(arr[1] || 0), Number(arr[2] || 0)]);
          hasPose = true;
        }
      }
      if (hasPose) data.Pose = poseTag;
    }
  } else if (et === 'item') {
    mcId = 'minecraft:item';
    const nm = String(ent.item || 'stone');
    data.Item = {
      id: tStr(nm.includes(':') ? nm : `minecraft:${nm}`),
      count: tInt(ent.count || 1),
    };
  } else if (et === 'primed_tnt') {
    mcId = 'minecraft:tnt';
    data.fuse = tShort(ent.fuse !== undefined ? ent.fuse : 80);
    if (ent.underwater_tnt) data.underwater_tnt = tByte(1);
  } else if (et === 'area_effect_cloud') {
    mcId = 'minecraft:area_effect_cloud';
    data.Radius = tFloat(Number(ent.radius ?? 3.0));
    data.Duration = tInt(Number(ent.duration ?? 600));
    if (ent.is_dragon_breath) data.is_dragon_breath = tByte(1);
    const pot = String(ent.potion_effect || ent.potion || ent.effect || '').toLowerCase();
    if (pot) {
      data.potion_contents = { potion: tStr(pot.includes(':') ? pot : `minecraft:${pot}`) };
    }
    if (ent.color !== undefined) data.Color = tInt(Number(ent.color));
  } else if (et === 'evoker_fangs') {
    mcId = 'minecraft:evoker_fangs';
    data.Warmup = tInt(Number(ent.warmup ?? ent.evoker_fangs_warmup ?? 0));
  } else if (et === 'shulker_bullet') {
    mcId = 'minecraft:shulker_bullet';
    if (ent.steps !== undefined) data.Steps = tInt(Number(ent.steps));
    if (ent.shulker_bullet_target !== undefined) data.shulker_bullet_target = tInt(Number(ent.shulker_bullet_target));
  } else if (et === 'falling_block') {
    mcId = 'minecraft:falling_block';
    const blkName = String(ent.block || 'sand');
    data.BlockState = { Name: tStr(blkName.includes(':') ? blkName : `minecraft:${blkName}`) };
  } else if (et === 'minecart' || et === 'hopper_minecart' || et === 'chest_minecart' || et === 'tnt_minecart' || et === 'furnace_minecart') {
    const variant = ent.variant || (et === 'hopper_minecart' ? 'hopper' : et === 'chest_minecart' ? 'chest' : et === 'tnt_minecart' ? 'tnt' : et === 'furnace_minecart' ? 'furnace' : 'normal');
    mcId = variant === 'normal' ? 'minecraft:minecart' : `minecraft:${variant}_minecart`;
    if (ent.inventory?.slots?.length) data.Items = tList(TAG_COMPOUND, buildItemsNbtList(ent.inventory.slots));
    if (ent.fuse !== undefined) data.TNTFuse = tInt(ent.fuse);
    if (ent.fuel !== undefined) data.Fuel = tShort(ent.fuel);
  } else if (et === 'end_crystal') {
    mcId = 'minecraft:end_crystal';
    data.ShowBottom = tByte(ent.show_bottom === false ? 0 : 1);
    if (Array.isArray(ent.beam_target) && ent.beam_target.length >= 3) {
      data.BeamTarget = {
        X: tInt(Math.round(Number(ent.beam_target[0]) - minX)),
        Y: tInt(Math.round(Number(ent.beam_target[1]) - minY)),
        Z: tInt(Math.round(Number(ent.beam_target[2]) - minZ)),
      };
    }
  } else if (et === 'boat' || et === 'chest_boat') {
    const wood = ent.wood || 'oak';
    const isChest = et === 'chest_boat' || !!ent.inventory;
    mcId = isChest ? `minecraft:${wood}_chest_boat` : `minecraft:${wood}_boat`;
    if (ent.inventory?.slots?.length) data.Items = tList(TAG_COMPOUND, buildItemsNbtList(ent.inventory.slots));
  } else if (et === 'item_frame' || et === 'glow_item_frame') {
    mcId = (et === 'glow_item_frame' || ent.glow) ? 'minecraft:glow_item_frame' : 'minecraft:item_frame';
    data.Facing = tByte(ITEM_FRAME_FACING_BYTE[ent.facing || 'north'] ?? 2);
    data.ItemRotation = tByte((ent.rotation | 0) & 7);
    if (ent.has_item !== false) {
      const nm = String(ent.item || 'diamond');
      data.Item = { id: tStr(nm.includes(':') ? nm : `minecraft:${nm}`), count: tInt(1) };
    }
  } else if (et === 'xp_orb') {
    mcId = 'minecraft:experience_orb';
    data.Value = tShort(ent.value || 5);
  } else if (
    et === 'projectile' || et === 'arrow' || et === 'spectral_arrow' || et === 'trident' || et === 'egg' ||
    et === 'snowball' || et === 'ender_pearl' || et === 'wind_charge' ||
    et === 'splash_potion' || et === 'lingering_potion' || et === 'experience_bottle' ||
    et === 'firework_rocket' || et === 'fishing_bobber' || et === 'wither_skull' ||
    et === 'large_fireball' || et === 'fireball' || et === 'small_fireball' || et === 'dragon_fireball'
  ) {
    const pKind = et === 'projectile' ? String(ent.projectile || 'snowball').toLowerCase() : et;
    if (pKind === 'splash_potion' || pKind === 'lingering_potion') {
      mcId = 'minecraft:potion';
      const eff = String(ent.potion || ent.effect || ent.potion_effect || 'water').toLowerCase();
      data.Item = {
        id: tStr(`minecraft:${pKind}`),
        count: tInt(1),
        components: {
          'minecraft:potion_contents': {
            potion: tStr(eff.includes(':') ? eff : `minecraft:${eff}`),
          },
        },
      };
    } else if (pKind === 'firework_rocket') {
      mcId = 'minecraft:firework_rocket';
      if (ent.firework_lifetime !== undefined) data.LifeTime = tInt(Number(ent.firework_lifetime));
    } else if (pKind === 'wither_skull') {
      mcId = 'minecraft:wither_skull';
      if (ent.dangerous || ent.charged || ent.wither_skull_charged) data.dangerous = tByte(1);
    } else if (pKind === 'large_fireball' || pKind === 'fireball') {
      mcId = 'minecraft:fireball';
      data.ExplosionPower = tByte(Number(ent.explosion_power ?? 1));
      if (ent.fireball_reflected || ent.reflected) data.fireball_reflected = tByte(1);
    } else {
      mcId = `minecraft:${pKind === 'arrow' && ent.arrow_is_spectral ? 'spectral_arrow' : pKind}`;
    }
    attachWaveEntityNbt(ent, '', data);
    if (Number(ent.arrow_piercing || 0) > 0) data.PierceLevel = tByte(Math.min(127, Number(ent.arrow_piercing) | 0));
    if (pKind === 'trident') {
      data.item = enchantedItem('trident', {
        impaling: ent.trident_impaling, loyalty: ent.trident_loyalty, channeling: ent.trident_channeling ? 1 : 0,
      });
      if (Array.isArray(ent.trident_owner_pos) && ent.trident_owner_pos.length >= 3) {
        data.TridentOwnerPos = tList(TAG_DOUBLE, [ent.trident_owner_pos[0] - minX, ent.trident_owner_pos[1] - minY, ent.trident_owner_pos[2] - minZ]);
      }
    }
    if (pKind === 'arrow' && (ent.potion_effect || ent.potion || ent.arrow_effect)) {
      const pot = String(ent.potion_effect || ent.potion || ent.arrow_effect);
      data.item = {
        id: tStr('minecraft:tipped_arrow'),
        count: tInt(1),
        components: {
          'minecraft:potion_contents': { potion: tStr(pot.includes(':') ? pot : `minecraft:${pot}`) },
        },
      };
    }
    if (ent.arrow_on_fire || ent.flaming || Number(ent.on_fire || 0) > 0) {
      data.Fire = tShort(Number(ent.on_fire || 100));
    }
  }

  attachCommonEntityNbt(ent, data);

  if (Array.isArray(ent.passengers) && ent.passengers.length) {
    const passTags = [];
    for (const p of ent.passengers) {
      const pb = entityToNbtData(p, minX, minY, minZ);
      if (pb) {
        passTags.push({
          id: tStr(pb.mcId),
          Pos: tList(TAG_DOUBLE, pb.pos),
          ...pb.data,
        });
      }
    }
    if (passTags.length) data.Passengers = tList(TAG_COMPOUND, passTags);
  }

  return { mcId, pos: [rx, ry, rz], data };
}

const KNOWN_NON_MOB_ENTITY_IDS = new Set([
  'item', 'tnt', 'primed_tnt', 'falling_block', 'minecart', 'hopper_minecart', 'chest_minecart', 'tnt_minecart', 'furnace_minecart',
  'boat', 'chest_boat', 'item_frame', 'glow_item_frame', 'armor_stand', 'experience_orb', 'xp_orb', 'end_crystal', 'ender_crystal',
  'arrow', 'spectral_arrow', 'trident', 'egg', 'snowball', 'ender_pearl', 'wind_charge',
  'potion', 'splash_potion', 'lingering_potion', 'experience_bottle', 'firework_rocket', 'fishing_bobber', 'wither_skull',
  'large_fireball', 'fireball', 'small_fireball', 'dragon_fireball', 'shulker_bullet', 'area_effect_cloud', 'evoker_fangs',
]);

function extractEntityFromNbt(rawEnt, offsetX = 0, offsetY = 0, offsetZ = 0, fallbackPos = null) {
  if (!rawEnt || typeof rawEnt !== 'object') return null;
  const nbt = rawEnt.nbt && typeof rawEnt.nbt === 'object' ? rawEnt.nbt : (rawEnt.Data && typeof rawEnt.Data === 'object' ? rawEnt.Data : rawEnt);
  const rawPos = Array.isArray(rawEnt.Pos) ? rawEnt.Pos : (Array.isArray(rawEnt.pos) ? rawEnt.pos : (Array.isArray(nbt.Pos) ? nbt.Pos : null));
  let pos;
  if (rawPos && rawPos.length >= 3) {
    pos = [Number(rawPos[0]) + offsetX, Number(rawPos[1]) + offsetY, Number(rawPos[2]) + offsetZ];
  } else if (Array.isArray(fallbackPos) && fallbackPos.length >= 3) {
    pos = [Number(fallbackPos[0]), Number(fallbackPos[1]), Number(fallbackPos[2])];
  } else {
    return null;
  }
  const rawVel = Array.isArray(nbt.Motion) && nbt.Motion.length >= 3 ? nbt.Motion.map(Number) : [0, 0, 0];
  const rawId = stripNs(String(nbt.identifier || nbt.id || rawEnt.identifier || rawEnt.Id || rawEnt.id || ''));
  const id = rawId === 'thrown_trident' ? 'trident' : rawId;
  if (!id) return null;

  const base = { pos, vel: rawVel };
  if (Array.isArray(nbt.Rotation) && nbt.Rotation.length >= 1) {
    const yaw = Number(nbt.Rotation[0] || 0);
    if (yaw !== 0) base.yaw = yaw;
  }
  let ent = null;

  if (id === 'item') {
    const it = nbt.Item || {};
    ent = { ...base, type: 'item', item: stripNs(String(it.id || 'stone')), count: Number(it.count ?? it.Count ?? 1) };
  } else if (id === 'tnt' || id === 'primed_tnt') {
    ent = { ...base, type: 'primed_tnt', fuse: Number(nbt.fuse ?? nbt.Fuse ?? 80) };
    if (Number(nbt.underwater_tnt || 0) !== 0) ent.underwater_tnt = true;
  } else if (id === 'area_effect_cloud') {
    ent = { ...base, type: 'area_effect_cloud', radius: Number(nbt.Radius ?? 3.0), duration: Number(nbt.Duration ?? 600) };
    if (Number(nbt.is_dragon_breath || 0) !== 0) ent.is_dragon_breath = true;
    const rawPot = nbt.potion_contents?.potion || nbt.Potion || '';
    if (rawPot) ent.potion_effect = stripNs(String(rawPot));
    if (nbt.Color !== undefined) ent.color = Number(nbt.Color);
  } else if (id === 'evoker_fangs') {
    ent = { ...base, type: 'evoker_fangs', warmup: Number(nbt.Warmup ?? 0) };
  } else if (id === 'shulker_bullet') {
    ent = { ...base, type: 'shulker_bullet', projectile: 'shulker_bullet' };
    if (nbt.Steps !== undefined) ent.steps = Number(nbt.Steps);
    if (nbt.shulker_bullet_target !== undefined) ent.shulker_bullet_target = Number(nbt.shulker_bullet_target);
  } else if (id === 'falling_block') {
    const blk = stripNs(String(nbt.BlockState?.Name || 'sand'));
    ent = { ...base, type: 'falling_block', block: blk };
  } else if (id === 'minecart' || id === 'hopper_minecart' || id === 'chest_minecart' || id === 'tnt_minecart' || id === 'furnace_minecart') {
    ent = { ...base, type: id };
    if (Array.isArray(nbt.Items) && nbt.Items.length) {
      const inv = extractInventory(nbt, { type: id === 'hopper_minecart' ? 'hopper' : 'chest' });
      if (inv) ent.inventory = inv;
    }
    if (nbt.TNTFuse !== undefined && Number(nbt.TNTFuse) >= 0) ent.fuse = Number(nbt.TNTFuse);
    if (nbt.Fuel !== undefined && Number(nbt.Fuel) > 0) ent.fuel = Number(nbt.Fuel);
  } else if (id === 'end_crystal' || id === 'ender_crystal') {
    ent = { ...base, type: 'end_crystal', show_bottom: nbt.ShowBottom === undefined ? true : Boolean(Number(nbt.ShowBottom)) };
    if (nbt.BeamTarget && typeof nbt.BeamTarget === 'object') {
      ent.beam_target = [
        Number(nbt.BeamTarget.X ?? nbt.BeamTarget.x ?? 0) + offsetX,
        Number(nbt.BeamTarget.Y ?? nbt.BeamTarget.y ?? 0) + offsetY,
        Number(nbt.BeamTarget.Z ?? nbt.BeamTarget.z ?? 0) + offsetZ,
      ];
    }
  } else if (id === 'boat' || id.endsWith('_boat') || id === 'chest_boat' || id.endsWith('_chest_boat')) {
    const isChest = id.includes('chest_boat') || (Array.isArray(nbt.Items) && nbt.Items.length > 0);
    const wood = id.replace(/_chest_boat$/, '').replace(/_boat$/, '') || 'oak';
    ent = { ...base, type: isChest ? 'chest_boat' : 'boat', wood: (wood === 'boat' || wood === 'chest') ? 'oak' : wood };
    if (Array.isArray(nbt.Items) && nbt.Items.length) {
      const inv = extractInventory(nbt, { type: 'chest' });
      if (inv) ent.inventory = inv;
    }
  } else if (id === 'item_frame' || id === 'glow_item_frame') {
    const facing = ITEM_FRAME_BYTE_TO_FACING[Number(nbt.Facing ?? 2)] || 'north';
    ent = {
      ...base,
      type: id,
      facing,
      glow: id === 'glow_item_frame',
      has_item: !!nbt.Item,
      item: nbt.Item ? stripNs(String(nbt.Item.id || 'diamond')) : undefined,
      rotation: Number(nbt.ItemRotation || 0) & 7,
    };
  } else if (id === 'armor_stand') {
    const yaw = Array.isArray(nbt.Rotation) ? Number(nbt.Rotation[0] || 0) : 0;
    ent = { ...base, type: 'armor_stand', yaw };
    const armor = extractEquipmentList(nbt.ArmorItems, 4);
    if (armor) {
      ent.armor_items = armor;
      if (armor[3]?.item) ent.helmet = armor[3].item;
    }
    const hands = extractEquipmentList(nbt.HandItems, 2);
    if (hands) ent.hand_items = hands;
    if (Number(nbt.ShowArms || 0) !== 0) ent.show_arms = true;
    if (Number(nbt.NoBasePlate || 0) !== 0) ent.no_base_plate = true;
    if (Number(nbt.Small || 0) !== 0) ent.small = true;
    if (Number(nbt.Invisible || 0) !== 0) ent.invisible = true;
    if (Number(nbt.Marker || 0) !== 0) ent.marker = true;
    if (nbt.Pose && typeof nbt.Pose === 'object') {
      const pose = {};
      let hasPose = false;
      for (const pk of ARMOR_STAND_POSE_KEYS) {
        const arr = nbt.Pose[pk];
        if (Array.isArray(arr) && arr.length >= 3) {
          pose[pk] = [Number(arr[0] || 0), Number(arr[1] || 0), Number(arr[2] || 0)];
          hasPose = true;
        }
      }
      if (hasPose) ent.pose = pose;
    }
  } else if (id === 'experience_orb' || id === 'xp_orb') {
    ent = { ...base, type: 'xp_orb', value: Number(nbt.Value || 5) };
  } else if (id === 'potion' || id === 'splash_potion' || id === 'lingering_potion') {
    const itemId = stripNs(String(nbt.Item?.id || id));
    const pType = itemId === 'lingering_potion' || id === 'lingering_potion' ? 'lingering_potion' : 'splash_potion';
    const rawPot = nbt.Item?.components?.['minecraft:potion_contents']?.potion || nbt.Item?.tag?.Potion || nbt.Potion || 'water';
    ent = { ...base, type: pType, projectile: pType, potion: stripNs(String(rawPot)) };
  } else if (id === 'firework_rocket') {
    ent = { ...base, type: 'firework_rocket', projectile: 'firework_rocket' };
    if (nbt.LifeTime !== undefined) ent.firework_lifetime = Number(nbt.LifeTime);
  } else if (id === 'wither_skull') {
    ent = { ...base, type: 'wither_skull', projectile: 'wither_skull' };
    if (Number(nbt.dangerous || 0) !== 0) {
      ent.dangerous = true;
      ent.wither_skull_charged = true;
    }
  } else if (id === 'large_fireball' || id === 'fireball') {
    ent = { ...base, type: 'large_fireball', projectile: 'large_fireball' };
    if (nbt.ExplosionPower !== undefined) ent.explosion_power = Number(nbt.ExplosionPower);
    if (Number(nbt.fireball_reflected || 0) !== 0) ent.fireball_reflected = true;
  } else if (
    id === 'arrow' || id === 'spectral_arrow' || id === 'trident' || id === 'egg' || id === 'snowball' ||
    id === 'ender_pearl' || id === 'wind_charge' || id === 'experience_bottle' || id === 'fishing_bobber' ||
    id === 'small_fireball' || id === 'dragon_fireball'
  ) {
    ent = { ...base, type: id, projectile: id };
    if (Number(nbt.Fire || 0) > 0) {
      ent.on_fire = Number(nbt.Fire);
      if (id === 'arrow' || id === 'spectral_arrow') ent.arrow_on_fire = true;
    }
    if (id === 'spectral_arrow' || (id === 'arrow' && Number(readEngineTag(nbt, 'arrow_is_spectral') || 0) !== 0)) {
      ent.type = 'arrow';
      ent.projectile = 'arrow';
      ent.arrow_is_spectral = true;
    }
    if (Number(nbt.PierceLevel || 0) > 0) ent.arrow_piercing = Number(nbt.PierceLevel);
    if (id === 'trident') {
      const tri = nbt.item || nbt.Trident;
      const imp = itemEnchantLevel(tri, 'impaling') || Number(readEngineTag(nbt, 'trident_impaling') || 0);
      const loy = itemEnchantLevel(tri, 'loyalty') || Number(readEngineTag(nbt, 'trident_loyalty') || 0);
      if (imp > 0) ent.trident_impaling = imp;
      if (loy > 0) ent.trident_loyalty = loy;
      if (itemEnchantLevel(tri, 'channeling') > 0 || Number(readEngineTag(nbt, 'trident_channeling') || 0) > 0) ent.trident_channeling = true;
      const op = readEngineTag(nbt, 'trident_owner_pos');
      if (Array.isArray(op) && op.length >= 3) ent.trident_owner_pos = [Number(op[0]) + offsetX, Number(op[1]) + offsetY, Number(op[2]) + offsetZ];
    }
    readWaveEntityNbt(nbt, '', ent);
    if (id === 'arrow') {
      const tipPot = nbt.item?.components?.['minecraft:potion_contents']?.potion || nbt.Potion || '';
      if (tipPot) ent.potion_effect = stripNs(String(tipPot));
    }
  } else if (!KNOWN_NON_MOB_ENTITY_IDS.has(id)) {
    ent = { ...base, type: 'mob', mob: id };
    if (nbt.Health !== undefined) ent.health = Number(nbt.Health);
    if (Number(nbt.Sheared || 0) !== 0) ent.sheared = true;
    if (Number(nbt.Age || 0) < 0) ent.baby = true;
    if (Number(nbt.Fire || 0) > 0) ent.on_fire = Number(nbt.Fire);
    if (Number(nbt.powered || 0) !== 0) ent.charged = true;
    if (nbt.Type !== undefined) {
      if (String(nbt.Type).toLowerCase() === 'brown') ent.mooshroom_brown = true;
      ent.variant_type = typeof nbt.Type === 'number' ? Number(nbt.Type) : stripNs(String(nbt.Type));
    }
    const rawVar = nbt.variant ?? nbt.Variant;
    if (rawVar !== undefined && rawVar !== '') {
      ent.variant = typeof rawVar === 'number' ? Number(rawVar) : stripNs(String(rawVar));
    }
    if (nbt.cured_count !== undefined) ent.cured_count = Number(nbt.cured_count);
    if (Number(nbt.armadillo_rolled || 0) !== 0 || (id === 'armadillo' && (nbt.state === 'scared' || nbt.state === 'rolling' || nbt.state === 'unrolling'))) {
      ent.armadillo_rolled = true;
    }
    if (nbt.gold_armor_pieces !== undefined) ent.gold_armor_pieces = Number(nbt.gold_armor_pieces);
    if (nbt.leather_armor_pieces !== undefined) ent.leather_armor_pieces = Number(nbt.leather_armor_pieces);
    if (nbt.helmet_durability !== undefined) ent.helmet_durability = Number(nbt.helmet_durability);
    // Wave 18 & Wave 19 Mob NBT Import Parity
    if (nbt.carriedBlockState?.Name) ent.enderman_held_block = stripNs(String(nbt.carriedBlockState.Name));
    if (nbt.Peek !== undefined) ent.shulker_peek = Number(nbt.Peek);
    if (Number(nbt.strider_shivering || 0) !== 0) ent.strider_shivering = true;
    if (Number(nbt.AngerTime || 0) > 0) ent.zombified_piglin_anger = Number(nbt.AngerTime);
    if (nbt.HasLeftHorn !== undefined) ent.goat_left_horn = Boolean(Number(nbt.HasLeftHorn));
    if (nbt.HasRightHorn !== undefined) ent.goat_right_horn = Boolean(Number(nbt.HasRightHorn));
    if (Number(nbt.IsScreamingGoat || 0) !== 0) ent.goat_screaming = true;
    if (nbt.PuffState !== undefined) ent.puffer_state = Number(nbt.PuffState);
    if (Number(nbt.creeper_swell || 0) > 0) ent.creeper_swell = Number(nbt.creeper_swell);
    if (nbt.LifeTicks !== undefined && Number(nbt.LifeTicks) > 0) ent.vex_life_ticks = Number(nbt.LifeTicks);
    if (nbt.Air !== undefined && Number(nbt.Air) < 300) ent.air_lost = Math.max(0, 300 - Number(nbt.Air));
    if (nbt.crackiness !== undefined && nbt.crackiness !== '') ent.crackiness = nbt.crackiness;
    if (Number(nbt.guardian_beam_ticks || 0) > 0) ent.guardian_beam_ticks = Number(nbt.guardian_beam_ticks);
    if (Number(nbt.IsImmuneToZombification || 0) !== 0) ent.is_immune_to_zombification = true;
    const rawWsPos = Array.isArray(nbt.workstation_pos)
      ? nbt.workstation_pos
      : (Array.isArray(nbt.Brain?.memories?.['minecraft:job_site']?.value?.pos) ? nbt.Brain.memories['minecraft:job_site'].value.pos : null);
    if (rawWsPos && rawWsPos.length >= 3) {
      ent.workstation_pos = [
        Number(rawWsPos[0]) + offsetX,
        Number(rawWsPos[1]) + offsetY,
        Number(rawWsPos[2]) + offsetZ,
      ];
    }
    if (Number(nbt.RestocksToday || 0) > 0) ent.restocks_today = Number(nbt.RestocksToday);
    if (Number(nbt.trade_uses || 0) > 0) ent.trade_uses = Number(nbt.trade_uses);
    if (Number(nbt.sniffer_dig_ticks || 0) > 0) ent.sniffer_dig_ticks = Number(nbt.sniffer_dig_ticks);
    if (Number(nbt.blaze_charge_ticks || 0) > 0) ent.blaze_charge_ticks = Number(nbt.blaze_charge_ticks);
    if (Number(nbt.StunTick || 0) > 0) ent.ravager_stun_ticks = Number(nbt.StunTick);
    if (Number(nbt.RoarTick || 0) > 0) ent.ravager_roar_ticks = Number(nbt.RoarTick);

    const rawEffs = Array.isArray(nbt.active_effects) ? nbt.active_effects : (Array.isArray(nbt.ActiveEffects) ? nbt.ActiveEffects : []);
    if (rawEffs.length) {
      const parsedEffs = [];
      for (const ef of rawEffs) {
        if (!ef || typeof ef !== 'object') continue;
        const eid = stripNs(String(ef.id || ef.Id || '')).toLowerCase();
        if (!eid) continue;
        const dur = Number(ef.duration ?? ef.Duration ?? 200);
        const amp = Number(ef.amplifier ?? ef.Amplifier ?? 0);
        parsedEffs.push({ id: eid, duration: dur, amplifier: amp });
        const tickField = EFFECT_ID_TO_TICK_FIELD[eid];
        if (tickField && dur > 0) ent[tickField] = dur;
      }
      if (parsedEffs.length) ent.active_effects = parsedEffs;
    }

    if (nbt.Color !== undefined) {
      ent.color = normalizeDyeColorName(nbt.Color, 'white');
    }
    if (nbt.VillagerData && typeof nbt.VillagerData === 'object') {
      if (nbt.VillagerData.profession) ent.profession = stripNs(String(nbt.VillagerData.profession)).toLowerCase();
      if (nbt.VillagerData.type) ent.villager_type = stripNs(String(nbt.VillagerData.type)).toLowerCase();
      if (nbt.VillagerData.level !== undefined) ent.villager_level = Number(nbt.VillagerData.level);
    }
    const rawOx = nbt.oxidation ?? nbt.weather_state ?? nbt.copper_oxidation;
    if (rawOx !== undefined) {
      ent.oxidation = typeof rawOx === 'number' ? Number(rawOx) : stripNs(String(rawOx)).toLowerCase();
    }
    if (nbt.Size !== undefined) {
      ent.size = Number(nbt.Size);
      ent.slime_size = Number(nbt.Size);
    }
    const armor = extractEquipmentList(nbt.ArmorItems, 4);
    if (armor) {
      ent.armor_items = armor;
      if (armor[0]?.item) ent.boots = armor[0].item;
      if (armor[1]?.item) ent.leggings = armor[1].item;
      if (armor[2]?.item) ent.chestplate = armor[2].item;
      if (armor[3]?.item) ent.helmet = armor[3].item;
    }
    let fwLvl = nbt.frost_walker_level !== undefined ? Number(nbt.frost_walker_level) : 0;
    if (!fwLvl && Array.isArray(nbt.ArmorItems) && nbt.ArmorItems[0]) {
      const b0 = nbt.ArmorItems[0];
      const encs = b0?.components?.['minecraft:enchantments'];
      const lvls = encs?.levels || encs;
      if (lvls && typeof lvls === 'object') {
        const v = lvls['minecraft:frost_walker'] ?? lvls.frost_walker;
        if (v !== undefined) fwLvl = Number(v) || 0;
      }
      if (!fwLvl && Array.isArray(b0?.tag?.Enchantments)) {
        const fe = b0.tag.Enchantments.find((e) => stripNs(String(e?.id || '')) === 'frost_walker');
        if (fe) fwLvl = Number(fe.lvl || 1);
      }
    }
    if (fwLvl > 0) ent.frost_walker_level = fwLvl;
    const hands = extractEquipmentList(nbt.HandItems, 2);
    if (hands) {
      ent.hand_items = hands;
      if (hands[0]?.item) ent.held_item = hands[0].item;
      if (hands[1]?.item) {
        ent.offhand_item = hands[1].item;
        if (!ent.held_item) ent.held_item = hands[1].item;
      }
    }
    if (Array.isArray(nbt.Inventory) && nbt.Inventory.length) {
      const inv = extractInventory({ Items: nbt.Inventory }, { type: 'hopper' });
      if (inv) ent.inventory = inv;
      if (!ent.held_item) {
        const inv0 = nbt.Inventory.find((it) => it && typeof it === 'object' && it.id);
        if (inv0 && inv0.id) ent.held_item = stripNs(String(inv0.id));
      }
    }
    readWaveEntityNbt(nbt, id, ent);
  }

  if (!ent) return null;
  readCommonEntityNbt(nbt, ent);

  if (Array.isArray(nbt.Passengers) && nbt.Passengers.length) {
    const passengers = [];
    for (const pRaw of nbt.Passengers) {
      const pEnt = extractEntityFromNbt(pRaw, offsetX, offsetY, offsetZ, pos);
      if (pEnt) passengers.push(pEnt);
    }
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
  const entities = [
    ...(baseCircuit?.entities || []).map((e) => structuredClone(e)),
    ...(incomingCircuit?.entities || []).map((e) => shiftEntityPos(structuredClone(e), dx, dy, dz)),
  ];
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
      version: tInt(18163713),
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
        version: tInt(18163713),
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
    const built = entityToNbtData(e, minX, minY, minZ);
    if (built) {
      toBedrockEntityTags(e, built.data);
      // Bedrock has its own id for a thrown trident and no spectral arrow entity.
      if (built.mcId === 'minecraft:spectral_arrow') built.data.ArrowIsSpectral = tByte(1);
      const bedrockId = { 'minecraft:trident': 'minecraft:thrown_trident', 'minecraft:spectral_arrow': 'minecraft:arrow' }[built.mcId] || built.mcId;
      nbtEntities.push({
        identifier: tStr(bedrockId),
        id: tStr(bedrockId),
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
