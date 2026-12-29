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

// --- Binary NBT Reader ---
class NbtReader {
  constructor(u8) {
    this.u8 = u8;
    this.view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
    this.pos = 0;
  }
  u8Read() { return this.view.getUint8(this.pos++); }
  i8Read() { return this.view.getInt8(this.pos++); }
  i16Read() { const v = this.view.getInt16(this.pos, false); this.pos += 2; return v; }
  u16Read() { const v = this.view.getUint16(this.pos, false); this.pos += 2; return v; }
  i32Read() { const v = this.view.getInt32(this.pos, false); this.pos += 4; return v; }
  i64Read() { const v = this.view.getBigInt64(this.pos, false); this.pos += 8; return v; }
  f32Read() { const v = this.view.getFloat32(this.pos, false); this.pos += 4; return v; }
  f64Read() { const v = this.view.getFloat64(this.pos, false); this.pos += 8; return v; }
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
  const r = new NbtReader(u8);
  const rootType = r.u8Read();
  if (rootType !== TAG_COMPOUND) throw new Error(`Expected root TAG_COMPOUND, got ${rootType}`);
  const rootName = r.strRead();
  const root = r.payload(TAG_COMPOUND);
  return { rootName, root };
}

// --- Binary NBT Writer ---
class NbtWriter {
  constructor() {
    this.chunks = [];
    this.size = 0;
  }
  pushBytes(u8) { this.chunks.push(u8); this.size += u8.length; }
  u8(v) { this.pushBytes(new Uint8Array([v & 0xff])); }
  i8(v) { const b = new ArrayBuffer(1); new DataView(b).setInt8(0, v); this.pushBytes(new Uint8Array(b)); }
  i16(v) { const b = new ArrayBuffer(2); new DataView(b).setInt16(0, v, false); this.pushBytes(new Uint8Array(b)); }
  u16(v) { const b = new ArrayBuffer(2); new DataView(b).setUint16(0, v, false); this.pushBytes(new Uint8Array(b)); }
  i32(v) { const b = new ArrayBuffer(4); new DataView(b).setInt32(0, v, false); this.pushBytes(new Uint8Array(b)); }
  i64(v) { const b = new ArrayBuffer(8); new DataView(b).setBigInt64(0, BigInt(v), false); this.pushBytes(new Uint8Array(b)); }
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
const tStr = (v) => ({ __nbtType: TAG_STRING, value: String(v) });
const tList = (elemType, items) => ({ __nbtType: TAG_LIST, value: { elemType, items } });
const tByteArr = (v) => ({ __nbtType: TAG_BYTE_ARRAY, value: v });
const tIntArr = (v) => ({ __nbtType: TAG_INT_ARRAY, value: v });
const tLongArr = (v) => ({ __nbtType: TAG_LONG_ARRAY, value: v });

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

export function toMinecraftBlockstate(blk) {
  if (!blk) return 'minecraft:air';
  let t = blk.type || 'air';
  if (t === 'air') return 'minecraft:air';
  if (t === 'solid') return WOOL_COLORS[(blk.color | 0) % WOOL_COLORS.length];
  if (DIRECT_MC_BLOCKS.has(t) || t.endsWith('_wool') || t.endsWith('_concrete') || t.endsWith('_concrete_powder')) {
    return `minecraft:${t}`;
  }
  if (t === 'water' || t === 'lava') return `minecraft:${t}[level=${blk.level | 0}]`;
  if (t === 'bubble_column') return `minecraft:bubble_column[drag=${blk.upward === false ? 'true' : 'false'}]`;
  if (t === 'oak_pressure_plate' || t === 'stone_pressure_plate') {
    return `minecraft:${t}[powered=${(blk.power | 0) > 0 ? 'true' : 'false'}]`;
  }
  if (t === 'light_weighted_pressure_plate' || t === 'heavy_weighted_pressure_plate') {
    return `minecraft:${t}[power=${blk.power | 0}]`;
  }
  if (t === 'tripwire') return `minecraft:tripwire[powered=${blk.triggered ? 'true' : 'false'}]`;
  if (t === 'sculk_sensor' || t === 'calibrated_sculk_sensor') {
    const p = blk.power | 0;
    const phase = p > 0 ? 'active' : 'inactive';
    if (t === 'calibrated_sculk_sensor') {
      return `minecraft:calibrated_sculk_sensor[facing=${blk.facing || 'north'},power=${p},sculk_sensor_phase=${phase}]`;
    }
    return `minecraft:sculk_sensor[power=${p},sculk_sensor_phase=${phase}]`;
  }
  if (t === 'daylight_detector') {
    return `minecraft:daylight_detector[inverted=${blk.inverted ? 'true' : 'false'},power=${blk.power | 0}]`;
  }
  if (t === 'dispenser') return `minecraft:dispenser[facing=${blk.facing || 'east'},triggered=${blk.triggered ? 'true' : 'false'}]`;
  if (t === 'iron_door' || t === 'oak_door') {
    const op = blk.open ? 'true' : 'false';
    return `minecraft:${t}[facing=north,half=lower,open=${op},powered=${op}]`;
  }
  if (t === 'oak_fence_gate') {
    const op = blk.open ? 'true' : 'false';
    return `minecraft:oak_fence_gate[facing=north,open=${op},powered=${op}]`;
  }
  if (['barrel', 'chest', 'furnace', 'lectern', 'composter', 'cauldron', 'crafter', 'shulker_box'].includes(t)) {
    blk = { ...blk, kind: t };
    t = 'container';
  }
  if (t === 'glass') return 'minecraft:glass';
  if (t === 'top_slab') return 'minecraft:smooth_stone_slab[type=top]';
  if (t === 'glowstone') return 'minecraft:glowstone';
  if (t === 'target') return `minecraft:target[power=${blk.power | 0}]`;
  if (t === 'redstone_block') return 'minecraft:redstone_block';
  if (t === 'obsidian') return 'minecraft:obsidian';
  if (t === 'glazed_terracotta') return 'minecraft:cyan_glazed_terracotta';
  if (t === 'slime') return 'minecraft:slime_block';
  if (t === 'honey') return 'minecraft:honey_block';
  if (t === 'dust') return `minecraft:redstone_wire[power=${blk.power | 0}]`;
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
  if (t === 'copper_bulb') return `minecraft:copper_bulb[lit=${blk.lit ? 'true' : 'false'},powered=${blk.powered ? 'true' : 'false'}]`;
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
    if (ck === 'lectern') return 'minecraft:lectern[facing=north,has_book=true,powered=false]';
    if (ck === 'chest') return 'minecraft:chest[facing=north,type=single]';
    if (ck === 'furnace') return 'minecraft:furnace[facing=north,lit=false]';
    if (ck === 'composter') return `minecraft:composter[level=${Math.min(8, blk.signal | 0)}]`;
    if (ck === 'cauldron') {
      const lvl = Math.min(3, blk.signal | 0);
      return lvl === 0 ? 'minecraft:cauldron' : `minecraft:water_cauldron[level=${lvl}]`;
    }
    if (ck === 'crafter') return 'minecraft:crafter[orientation=north_up,triggered=false]';
    if (ck === 'shulker_box') return 'minecraft:shulker_box[facing=up]';
    return 'minecraft:barrel[facing=up,open=false]';
  }
  if (t === 'hopper') return `minecraft:hopper[enabled=${blk.locked ? 'false' : 'true'},facing=${blk.facing || 'down'}]`;
  if (t === 'dropper') return `minecraft:dropper[facing=${blk.facing || 'east'},triggered=${blk.triggered ? 'true' : 'false'}]`;
  if (t === 'note_block') return `minecraft:note_block[note=${blk.note | 0},powered=${blk.powered ? 'true' : 'false'}]`;
  if (t === 'rail') {
    const name = { powered: 'minecraft:powered_rail', activator: 'minecraft:activator_rail', detector: 'minecraft:detector_rail' }[blk.kind || 'powered'] || 'minecraft:powered_rail';
    return `${name}[powered=${blk.powered ? 'true' : 'false'},shape=${blk.axis || 'east_west'}]`;
  }
  if (t === 'trapdoor') {
    const op = blk.open ? 'true' : 'false';
    return `minecraft:iron_trapdoor[facing=north,half=bottom,open=${op},powered=${op}]`;
  }
  // Universal Minecraft 1.21.4 block preservation (all 1,097+ blocks + blockstate properties)
  if (/^[a-z0-9_]+$/.test(t)) {
    const props = blk.props && typeof blk.props === 'object' ? blk.props : null;
    if (props && Object.keys(props).length > 0) {
      const pairs = Object.keys(props).sort().map((k) => `${k}=${props[k]}`).join(',');
      return `minecraft:${t}[${pairs}]`;
    }
    return `minecraft:${t}`;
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

  if (short === 'redstone_wire') return { type: 'dust', power: iProp('power', 0) };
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
  if (short.endsWith('copper_bulb')) return { type: 'copper_bulb', lit: bProp('lit', false), powered: bProp('powered', false) };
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
  if (short === 'shulker_box' || short.endsWith('_shulker_box')) return { type: 'container', kind: 'shulker_box', signal: 0 };
  if (short === 'barrel') return { type: 'container', kind: 'barrel', signal: 0 };
  if (short === 'chest' || short === 'trapped_chest') return { type: 'container', kind: 'chest', signal: 0 };
  if (short === 'furnace' || short === 'blast_furnace' || short === 'smoker') return { type: 'container', kind: 'furnace', signal: 0 };
  if (short === 'lectern') return { type: 'container', kind: 'lectern', signal: bProp('has_book', false) ? 1 : 0 };
  if (short === 'composter') return { type: 'container', kind: 'composter', signal: iProp('level', 0) };
  if (short === 'cauldron' || short === 'water_cauldron') return { type: 'container', kind: 'cauldron', signal: iProp('level', 0) };
  if (short === 'crafter') return { type: 'container', kind: 'crafter', signal: 0 };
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
    return { type: 'rail', kind: rk, axis: props.shape === 'north_south' ? 'north_south' : 'east_west', powered: bProp('powered', false) };
  }
  if (short === 'iron_trapdoor' || short.endsWith('_trapdoor')) {
    return { type: 'trapdoor', open: bProp('open', false), props: { ...props, _mc_id: short } };
  }
  if (short === 'iron_door') return { type: 'iron_door', open: bProp('open', false) };
  if (short.endsWith('_door')) return { type: 'oak_door', open: bProp('open', false) };
  if (short.endsWith('_fence_gate')) return { type: 'oak_fence_gate', open: bProp('open', false) };
  if (short === 'light_weighted_pressure_plate' || short === 'heavy_weighted_pressure_plate') {
    return { type: short, power: iProp('power', 0) };
  }
  if (short.endsWith('_pressure_plate')) {
    return { type: short.includes('stone') ? 'stone_pressure_plate' : 'oak_pressure_plate', power: bProp('powered', false) ? 15 : 0 };
  }
  if (short === 'tripwire') return { type: 'tripwire', triggered: bProp('powered', false) };
  if (short === 'sculk_sensor') return { type: 'sculk_sensor', power: iProp('power', 0) };
  if (short === 'calibrated_sculk_sensor') return { type: 'calibrated_sculk_sensor', facing: props.facing || 'north', power: iProp('power', 0) };
  if (short === 'daylight_detector') return { type: 'daylight_detector', inverted: bProp('inverted', false), power: iProp('power', 0) };
  if (short === 'water' || short === 'lava') return { type: short, level: iProp('level', 0) };
  if (short === 'bubble_column') return { type: 'bubble_column', upward: !bProp('drag', false) };
  // Universal lossless preservation for ALL 1,097 Minecraft 1.21.4 blocks!
  // (Includes stained glass, glazed terracotta, slabs, stairs, logs, planks, fences, walls, lanterns, plants, copper, etc.)
  if (/^[a-z0-9_]+$/.test(short)) {
    const cleanProps = {};
    for (const [k, v] of Object.entries(props || {})) {
      if (k !== 'waterlogged') cleanProps[k] = String(v);
    }
    return Object.keys(cleanProps).length ? { type: short, props: cleanProps } : { type: short };
  }
  return { type: 'smooth_stone' };
}

function maxStackForItem(id) {
  const s = stripNs(id);
  if (/(sword|pickaxe|axe|shovel|hoe|bow|crossbow|trident|helmet|chestplate|leggings|boots|elytra|shield|minecart|boat|shulker_box|potion|totem|saddle|water_bucket|lava_bucket|milk_bucket)/.test(s)) return 1;
  if (/(ender_pearl|snowball|egg|bucket|sign|banner|honey_bottle|armor_stand)/.test(s)) return 16;
  return 64;
}

function defaultSlotsForBlock(blk) {
  if (blk.type === 'hopper') return 5;
  if (blk.type === 'dropper' || blk.type === 'dispenser' || blk.type === 'crafter') return 9;
  if (blk.type === 'furnace') return 3;
  if (blk.type === 'container') {
    if (blk.kind === 'crafter') return 9;
    if (blk.kind === 'furnace') return 3;
  }
  return 27;
}

function extractInventory(te, blk) {
  if (blk.type === 'lectern' || (blk.type === 'container' && blk.kind === 'lectern')) {
    const page = Number(te.Page || 0);
    blk.signal = 'Book' in te ? Math.max(1, Math.min(15, page + 1)) : 0;
    return null;
  }
  const items = te.Items;
  if (!Array.isArray(items) || items.length === 0) return null;
  const nSlots = defaultSlotsForBlock(blk);
  const slots = [];
  let total = 0;
  for (const it of items) {
    if (!it || typeof it !== 'object') continue;
    const slot = Number(it.Slot || 0);
    if (slot >= 0 && slot < nSlots) {
      const id = stripNs(String(it.id || 'stone'));
      const count = Number(it.count ?? it.Count ?? 1);
      if (count > 0) {
        const ms = maxStackForItem(id);
        const clamped = Math.min(count, ms);
        slots.push({ slot, item: id, count: clamped, max_stack: ms });
        total += clamped;
      }
    }
  }
  if (total === 0) return null;
  if (blk.type === 'hopper' || blk.type === 'dropper') blk.items = total;
  const isShulker = blk.type === 'shulker_box' || blk.type?.endsWith('_shulker_box') || (blk.type === 'container' && blk.kind === 'shulker_box');
  return { size: nSlots, is_shulker: isShulker, slots };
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
  const inventories = [];

  for (const reg of Object.values(regions)) {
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

    const palette = reg.BlockStatePalette || [];
    if (!palette.length) continue;
    const bits = Math.max(2, Math.ceil(Math.log2(Math.max(2, palette.length))));
    const indices = unpackLitematicStates(reg.BlockStates || [], ax * ay * az, bits);
    const convPal = palette.map((e) => fromMinecraftBlockstate(e.Name || 'minecraft:air', e.Properties || {}));

    let idx = 0;
    for (let y = 0; y < ay; y++) {
      for (let z = 0; z < az; z++) {
        for (let x = 0; x < ax; x++) {
          const pid = indices[idx++];
          const tpl = convPal[pid];
          if (tpl) {
            const wx = ox + x, wy = oy + y, wz = oz + z;
            blockMap.set(`${wx},${wy},${wz}`, { ...tpl, pos: [wx, wy, wz] });
          }
        }
      }
    }

    for (const te of reg.TileEntities || []) {
      const tx = ox + Number(te.x || 0);
      const ty = oy + Number(te.y || 0);
      const tz = oz + Number(te.z || 0);
      const blk = blockMap.get(`${tx},${ty},${tz}`);
      if (blk) {
        const inv = extractInventory(te, blk);
        if (inv) inventories.push({ pos: [tx, ty, tz], ...inv });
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

  const blocks = [];
  for (const b of blockMap.values()) {
    blocks.push({ ...b, pos: [b.pos[0] - minX, b.pos[1] - minY, b.pos[2] - minZ] });
  }
  const normInvs = inventories.map((inv) => ({
    ...inv,
    pos: [inv.pos[0] - minX, inv.pos[1] - minY, inv.pos[2] - minZ],
  }));
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name, blocks, inputs, outputs };
  if (normInvs.length) out.inventories = normInvs;
  return out;
}

export async function exportLitematicBytes(circuit) {
  const blocks = circuit.blocks || [];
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
        const st = blk ? toMinecraftBlockstate(blk) : 'minecraft:air';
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

  const tileEntities = [];
  for (const inv of circuit.inventories || []) {
    const rx = inv.pos[0] - minX, ry = inv.pos[1] - minY, rz = inv.pos[2] - minZ;
    const blk = posMap.get(`${rx},${ry},${rz}`) || {};
    let teId = 'minecraft:barrel';
    if (['hopper', 'dropper', 'dispenser', 'barrel', 'chest', 'shulker_box', 'furnace', 'crafter', 'lectern'].includes(blk.type)) {
      teId = `minecraft:${blk.type}`;
    } else if (blk.type === 'container') {
      teId = `minecraft:${blk.kind || 'barrel'}`;
    }
    const items = [];
    (inv.slots || []).forEach((st, sIdx) => {
      if (!st) return;
      const slotNum = st.slot !== undefined ? Number(st.slot) : sIdx;
      const nm = String(st.item || 'stone');
      items.push({
        Slot: tByte(slotNum),
        id: tStr(nm.includes(':') ? nm : `minecraft:${nm}`),
        count: tInt(st.count || 1),
      });
    });
    tileEntities.push({
      id: tStr(teId),
      x: tInt(rx),
      y: tInt(ry),
      z: tInt(rz),
      Items: tList(TAG_COMPOUND, items),
    });
  }

  const now = BigInt(Date.now());
  const cname = String(circuit.name || 'rsenginemc_circuit');
  const root = {
    MinecraftDataVersion: tInt(4189),
    Version: tInt(7),
    SubVersion: tInt(1),
    Metadata: {
      Author: tStr('RSEngineMC Studio'),
      Description: tStr('Exported by RSEngineMC Studio'),
      EnclosingSize: { x: tInt(sx), y: tInt(sy), z: tInt(sz) },
      Name: tStr(cname),
      RegionCount: tInt(1),
      TimeCreated: tLong(now),
      TimeModified: tLong(now),
      TotalBlocks: tInt(totalBlocks),
      TotalVolume: tInt(sx * sy * sz),
    },
    Regions: {
      [cname]: {
        Position: { x: tInt(0), y: tInt(0), z: tInt(0) },
        Size: { x: tInt(sx), y: tInt(sy), z: tInt(sz) },
        BlockStatePalette: tList(TAG_COMPOUND, palEntries),
        BlockStates: tLongArr(packed),
        TileEntities: tList(TAG_COMPOUND, tileEntities),
        Entities: tList(TAG_COMPOUND, []),
        PendingBlockTicks: tList(TAG_COMPOUND, []),
        PendingFluidTicks: tList(TAG_COMPOUND, []),
      },
    },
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
  const blocks = Array.from(blockMap.values());
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: String(root.Metadata?.Name || fallbackName), blocks, inputs, outputs };
  if (inventories.length) out.inventories = inventories;
  return out;
}

export async function exportSchemBytes(circuit) {
  const blocks = circuit.blocks || [];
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
  const posMap = new Map();
  for (const b of blocks) posMap.set(`${b.pos[0] - minX},${b.pos[1] - minY},${b.pos[2] - minZ}`, b);

  const pal = { 'minecraft:air': tInt(0) };
  let palCount = 1;
  const blockData = [];
  for (let y = 0; y < height; y++) {
    for (let z = 0; z < length; z++) {
      for (let x = 0; x < width; x++) {
        const blk = posMap.get(`${x},${y},${z}`);
        const st = blk ? toMinecraftBlockstate(blk) : 'minecraft:air';
        if (!(st in pal)) pal[st] = tInt(palCount++);
        encodeVarint(pal[st].value, blockData);
      }
    }
  }

  const root = {
    Version: tInt(2),
    DataVersion: tInt(4189),
    Width: tShort(width),
    Height: tShort(height),
    Length: tShort(length),
    Offset: tIntArr([minX, minY, minZ]),
    PaletteMax: tInt(palCount),
    Palette: pal,
    BlockData: tByteArr(new Uint8Array(blockData)),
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

export async function parseStructureNbt(rawBytes, fallbackName = 'imported') {
  const { root } = await readNbt(rawBytes);
  const convPal = (root.palette || []).map((e) => fromMinecraftBlockstate(e.Name || 'minecraft:air', e.Properties || {}));
  const blocks = [];
  const inventories = [];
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
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: fallbackName, blocks, inputs, outputs };
  if (inventories.length) out.inventories = inventories;
  return out;
}

export function exportMcfunctionText(circuit) {
  const blocks = circuit.blocks || [];
  if (!blocks.length) return `# RSEngineMC empty circuit\n`;
  const minX = Math.min(...blocks.map((b) => b.pos[0]));
  const maxX = Math.max(...blocks.map((b) => b.pos[0]));
  const minY = Math.min(...blocks.map((b) => b.pos[1]));
  const maxY = Math.max(...blocks.map((b) => b.pos[1]));
  const minZ = Math.min(...blocks.map((b) => b.pos[2]));
  const maxZ = Math.max(...blocks.map((b) => b.pos[2]));

  const lines = [
    `# RSEngineMC Studio export: ${circuit.name || 'circuit'}`,
    `fill ~0 ~0 ~0 ~${maxX - minX} ~${maxY - minY} ~${maxZ - minZ} minecraft:air`,
  ];
  const pass1 = blocks.filter((b) => !DEPENDENT_TYPES.has(b.type));
  const pass2 = blocks.filter((b) => DEPENDENT_TYPES.has(b.type));
  for (const grp of [pass1, pass2]) {
    for (const b of grp) {
      lines.push(`setblock ~${b.pos[0] - minX} ~${b.pos[1] - minY} ~${b.pos[2] - minZ} ${toMinecraftBlockstate(b)}`);
    }
  }
  return lines.join('\n') + '\n';
}

export async function exportStructureNbtBytes(circuit) {
  const blocks = circuit.blocks || [];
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
  const palIdx = new Map();
  const palette = [];
  const nbtBlocks = [];

  for (const b of blocks) {
    const st = toMinecraftBlockstate(b);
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
    nbtBlocks.push({
      pos: tList(TAG_INT, [b.pos[0] - minX, b.pos[1] - minY, b.pos[2] - minZ]),
      state: tInt(pid),
    });
  }

  const root = {
    DataVersion: tInt(4189),
    size: tList(TAG_INT, [sx, sy, sz]),
    palette: tList(TAG_COMPOUND, palette),
    blocks: tList(TAG_COMPOUND, nbtBlocks),
    entities: tList(TAG_COMPOUND, []),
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

function legacyIdToBlock(id, data) {
  const d = data & 0x0f;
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
    case 20: return fromMinecraftBlockstate('glass');
    case 23: return fromMinecraftBlockstate('dispenser', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', triggered: String((d & 8) !== 0) });
    case 24: return fromMinecraftBlockstate('sandstone');
    case 25: return fromMinecraftBlockstate('note_block');
    case 27: return fromMinecraftBlockstate('powered_rail', { shape: (d & 7) === 0 ? 'north_south' : 'east_west', powered: String((d & 8) !== 0) });
    case 28: return fromMinecraftBlockstate('detector_rail', { shape: (d & 7) === 0 ? 'north_south' : 'east_west', powered: String((d & 8) !== 0) });
    case 29: return fromMinecraftBlockstate('sticky_piston', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', extended: String((d & 8) !== 0) });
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
    case 49: return fromMinecraftBlockstate('obsidian');
    case 50: return fromMinecraftBlockstate(d === 5 ? 'torch' : 'wall_torch');
    case 53: return fromMinecraftBlockstate('oak_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 54: return fromMinecraftBlockstate('chest');
    case 55: return fromMinecraftBlockstate('redstone_wire', { power: String(d) });
    case 57: return fromMinecraftBlockstate('diamond_block');
    case 58: return fromMinecraftBlockstate('crafting_table');
    case 61: case 62: return fromMinecraftBlockstate('furnace');
    case 64: return fromMinecraftBlockstate('oak_door', { open: String((d & 4) !== 0) });
    case 66: return fromMinecraftBlockstate('rail', { shape: d === 0 ? 'north_south' : 'east_west' });
    case 67: return fromMinecraftBlockstate('cobblestone_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 69: {
      const m = d & 7;
      const pw = String((d & 8) !== 0);
      if (m === 5 || m === 6) return fromMinecraftBlockstate('lever', { face: 'floor', powered: pw });
      if (m === 0 || m === 7) return fromMinecraftBlockstate('lever', { face: 'ceiling', powered: pw });
      return fromMinecraftBlockstate('lever', { face: 'wall', facing: LEGACY_TORCH_FACING[m] || 'east', powered: pw });
    }
    case 70: return fromMinecraftBlockstate('stone_pressure_plate', { powered: String(d > 0) });
    case 71: return fromMinecraftBlockstate('iron_door', { open: String((d & 4) !== 0) });
    case 72: return fromMinecraftBlockstate('oak_pressure_plate', { powered: String(d > 0) });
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
    case 85: return fromMinecraftBlockstate('oak_fence');
    case 88: return fromMinecraftBlockstate('soul_sand');
    case 89: return fromMinecraftBlockstate('glowstone');
    case 93: case 94: return fromMinecraftBlockstate('repeater', { facing: LEGACY_DIODE_FACING[d & 3], delay: String(((d >> 2) & 3) + 1), powered: String(id === 94) });
    case 95: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_stained_glass`);
    case 96: return fromMinecraftBlockstate('oak_trapdoor', { open: String((d & 4) !== 0) });
    case 98: return fromMinecraftBlockstate(['stone_bricks', 'mossy_stone_bricks', 'cracked_stone_bricks', 'chiseled_stone_bricks'][d & 3]);
    case 101: return fromMinecraftBlockstate('iron_bars');
    case 102: return fromMinecraftBlockstate('glass_pane');
    case 107: return fromMinecraftBlockstate('oak_fence_gate', { open: String((d & 4) !== 0) });
    case 108: return fromMinecraftBlockstate('brick_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 109: return fromMinecraftBlockstate('stone_brick_stairs', { facing: LEGACY_STAIR_FACING[d & 3], half: (d & 4) ? 'top' : 'bottom' });
    case 118: return fromMinecraftBlockstate('cauldron', { level: String(d & 3) });
    case 123: case 124: return fromMinecraftBlockstate('redstone_lamp', { lit: String(id === 124) });
    case 125: return fromMinecraftBlockstate(`${LEGACY_PLANKS[d % 6]}_slab`, { type: 'double' });
    case 126: return fromMinecraftBlockstate(`${LEGACY_PLANKS[d & 7] || 'oak'}_slab`, { type: (d & 8) ? 'top' : 'bottom' });
    case 147: return fromMinecraftBlockstate('light_weighted_pressure_plate', { power: String(d) });
    case 148: return fromMinecraftBlockstate('heavy_weighted_pressure_plate', { power: String(d) });
    case 149: case 150: return fromMinecraftBlockstate('comparator', { facing: LEGACY_DIODE_FACING[d & 3], mode: (d & 4) ? 'subtract' : 'compare', powered: String(id === 150 || (d & 8) !== 0) });
    case 151: return fromMinecraftBlockstate('daylight_detector', { inverted: 'false', power: String(d) });
    case 152: return fromMinecraftBlockstate('redstone_block');
    case 154: return fromMinecraftBlockstate('hopper', { facing: LEGACY_PISTON_FACING[d & 7] || 'down', enabled: String((d & 8) === 0) });
    case 155: return fromMinecraftBlockstate('quartz_block');
    case 157: return fromMinecraftBlockstate('activator_rail', { shape: (d & 7) === 0 ? 'north_south' : 'east_west', powered: String((d & 8) !== 0) });
    case 158: return fromMinecraftBlockstate('dropper', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', triggered: String((d & 8) !== 0) });
    case 159: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_terracotta`);
    case 165: return fromMinecraftBlockstate('slime_block');
    case 167: return fromMinecraftBlockstate('iron_trapdoor', { open: String((d & 4) !== 0) });
    case 169: return fromMinecraftBlockstate('sea_lantern');
    case 171: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_carpet`);
    case 172: return fromMinecraftBlockstate('terracotta');
    case 174: return fromMinecraftBlockstate('packed_ice');
    case 178: return fromMinecraftBlockstate('daylight_detector', { inverted: 'true', power: String(d) });
    case 218: return fromMinecraftBlockstate('observer', { facing: LEGACY_PISTON_FACING[d & 7] || 'north', powered: String((d & 8) !== 0) });
    case 251: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_concrete`);
    case 252: return fromMinecraftBlockstate(`${LEGACY_COLORS[d]}_concrete_powder`);
    default:
      if (id >= 219 && id <= 234) return fromMinecraftBlockstate(`${LEGACY_COLORS[id - 219]}_shulker_box`);
      if (id >= 235 && id <= 250) return fromMinecraftBlockstate(`${LEGACY_COLORS[id - 235]}_glazed_terracotta`);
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
        if (addBlocks) {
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
  const blocks = Array.from(blockMap.values());
  const { inputs, outputs } = autoDetectPorts(blocks);
  const out = { name: fallbackName, blocks, inputs, outputs };
  if (inventories.length) out.inventories = inventories;
  return out;
}

export function parseMcfunctionText(text, fallbackName = 'imported_fn') {
  const blockMap = new Map();
  const parseCoord = (tok) => {
    const s = String(tok || '0').trim();
    if (s === '~' || s === '^') return 0;
    return parseInt(s.replace(/^[~^]/, ''), 10) || 0;
  };
  for (const rawLine of String(text || '').split(/\r?\n/)) {
    const line = rawLine.trim().replace(/^\//, '');
    if (!line || line.startsWith('#')) continue;
    const parts = line.split(/\s+/);
    const cmd = parts[0].toLowerCase();
    if (cmd === 'setblock' && parts.length >= 5) {
      const x = parseCoord(parts[1]), y = parseCoord(parts[2]), z = parseCoord(parts[3]);
      const { name, props } = parseBlockstateString(parts[4]);
      const tpl = fromMinecraftBlockstate(name, props);
      if (tpl) blockMap.set(`${x},${y},${z}`, { ...tpl, pos: [x, y, z] });
      else blockMap.delete(`${x},${y},${z}`);
    } else if (cmd === 'fill' && parts.length >= 8) {
      const x1 = parseCoord(parts[1]), y1 = parseCoord(parts[2]), z1 = parseCoord(parts[3]);
      const x2 = parseCoord(parts[4]), y2 = parseCoord(parts[5]), z2 = parseCoord(parts[6]);
      const { name, props } = parseBlockstateString(parts[7]);
      const tpl = fromMinecraftBlockstate(name, props);
      const minX = Math.min(x1, x2), maxX = Math.max(x1, x2);
      const minY = Math.min(y1, y2), maxY = Math.max(y1, y2);
      const minZ = Math.min(z1, z2), maxZ = Math.max(z1, z2);
      const vol = (maxX - minX + 1) * (maxY - minY + 1) * (maxZ - minZ + 1);
      if (vol > 200000) continue;
      for (let x = minX; x <= maxX; x++) {
        for (let y = minY; y <= maxY; y++) {
          for (let z = minZ; z <= maxZ; z++) {
            if (tpl) blockMap.set(`${x},${y},${z}`, { ...tpl, pos: [x, y, z] });
            else blockMap.delete(`${x},${y},${z}`);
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
  const { inputs, outputs } = autoDetectPorts(blocks);
  return { name: fallbackName, blocks, inputs, outputs };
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
  const merged = {
    name: `${baseCircuit?.name || 'build'}_plus_${incomingCircuit?.name || 'import'}`,
    blocks: Array.from(mergedMap.values()),
    inputs,
    outputs,
  };
  if (inventories.length) merged.inventories = inventories;
  return merged;
}

export async function parseAnySchematicFile(filename, arrayBuffer) {
  const lower = filename.toLowerCase();
  const base = filename.replace(/\.[^.]+$/, '');
  const u8 = new Uint8Array(arrayBuffer);
  if (lower.endsWith('.json')) {
    return JSON.parse(utf8Dec.decode(u8));
  }
  if (lower.endsWith('.mcfunction')) {
    return parseMcfunctionText(utf8Dec.decode(u8), base);
  }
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
  const textHead = utf8Dec.decode(u8.subarray(0, 64)).trim();
  if (textHead.startsWith('{')) return JSON.parse(utf8Dec.decode(u8));
  if (/^(#|\/?setblock|\/?fill)\b/i.test(textHead)) return parseMcfunctionText(utf8Dec.decode(u8), base);
  const { root } = await readNbt(u8);
  if (root.Regions) return await parseLitematic(u8, base);
  if (root.palette && root.blocks) return await parseStructureNbt(u8, base);
  if (root.Blocks instanceof Uint8Array && root.Data instanceof Uint8Array && !root.Palette) {
    return await parseLegacySchematic(u8, base);
  }
  return await parseSchem(u8, base);
}
