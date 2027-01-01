// Round trip of every entity field the engine serialises, through every format the Studio writes.
// Used by test_wasm.mjs. The samples and the rules are those of python/tests/test_entity_roundtrip.py.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const SAMPLES = new URL('../python/tests/entity_samples.json', import.meta.url);
const GAME_TAGS = new URL('../python/tests/entity_game_tags.json', import.meta.url);
const JSON_RS = new URL('../engine/src/json.rs', import.meta.url);
const ORIGIN = [3, 2, 5];
const WIDTH = 10;
const REF_FIELDS = [
  'passenger', 'passenger2', 'vehicle', 'owner_id', 'hooked_entity', 'guardian_target', 'fireball_source_id',
  'shulker_bullet_target', 'warden_target', 'mate', 'arrow_pierced_ids', 'leash_holder', 'caravan_head',
  'caravan_tail', 'spit_target',
];
const POS_FIELDS = [
  'workstation_pos', 'allay_note_pos', 'creaking_heart_pos', 'beam_target', 'door_break_pos', 'goat_ram_target',
  'trident_owner_pos', 'home_pos', 'leash_knot', 'walk_target',
];
// `id` is renumbered on import and `alive` is always true in a file, which holds only living entities.
const NOT_COMPARED = new Set(['id', 'alive', 'pos']);

/** Keys written by `entity_to_json_with_meta`, the engine's entity contract. */
export function contractKeys() {
  const text = fs.readFileSync(JSON_RS, 'utf8');
  const start = text.indexOf('pub fn entity_to_json_with_meta');
  const body = text.slice(start, text.indexOf('\npub fn ', start + 10));
  return new Set([...body.matchAll(/\bo\.insert\(\s*"([a-z0-9_]+)"/g)].map((m) => m[1]));
}

/** Every sample on a floor whose min corner is not the world origin. */
export function sampleCircuit() {
  const entities = JSON.parse(fs.readFileSync(SAMPLES, 'utf8')).entities.map((fields, i) => ({
    id: 10 + 7 * i,
    pos: [ORIGIN[0] + (i % WIDTH) + 0.5, ORIGIN[1] + 1, ORIGIN[2] + Math.floor(i / WIDTH) + 0.5],
    vel: [0, 0, 0],
    ...fields,
  }));
  const blocks = [];
  for (let z = 0; z <= Math.floor((entities.length - 1) / WIDTH); z++) {
    for (let x = 0; x < WIDTH; x++) blocks.push({ pos: [ORIGIN[0] + x, ORIGIN[1], ORIGIN[2] + z], type: 'solid' });
  }
  return { name: 'entities', blocks, entities };
}

export async function throughEveryFormat(nbt, circuit) {
  const utf8 = (s) => new TextEncoder().encode(s);
  const files = [
    ['litematic', 'c.litematic', await nbt.exportLitematicBytes(circuit)],
    ['schem v2', 'c2.schem', await nbt.exportSchemBytes(circuit)],
    ['schem v3', 'c3.schem', await nbt.exportSchemV3Bytes(circuit)],
    ['structure nbt', 'c.nbt', await nbt.exportStructureNbtBytes(circuit)],
    ['mcstructure', 'c.mcstructure', await nbt.exportMcstructureBytes(circuit)],
    ['mcfunction', 'c.mcfunction', utf8(nbt.exportMcfunctionText(circuit))],
    ['datapack', 'c.zip', await nbt.exportDatapackZipBytes(circuit)],
  ];
  const out = [];
  for (const [fmt, name, bytes] of files) out.push([fmt, await nbt.parseAnySchematicFile(name, bytes)]);
  return out;
}

/** Reads the files of another exporter in `dir` and writes the Studio's own there (see test_entity_roundtrip.py). */
async function exchangeFiles(dir) {
  const [nbt, { WasmEngine }] = await Promise.all([import('./nbt.js'), import('./wasm_bridge.js')]);
  const eng = await WasmEngine.load(fileURLToPath(new URL('./rsforge.wasm', import.meta.url)));
  const circuit = sampleCircuit();
  const problems = {};
  for (const name of fs.readdirSync(dir).filter((n) => n.startsWith('python.'))) {
    const found = differences(eng, circuit, await nbt.parseAnySchematicFile(name, new Uint8Array(fs.readFileSync(path.join(dir, name)))));
    if (Object.keys(found).length) problems[name] = found;
  }
  fs.writeFileSync(path.join(dir, 'studio.litematic'), await nbt.exportLitematicBytes(circuit));
  fs.writeFileSync(path.join(dir, 'studio.mcstructure'), await nbt.exportMcstructureBytes(circuit));
  console.log(JSON.stringify(problems));
}

/** The circuit's entities as the engine understands them. */
export function engineEntities(eng, circuit) {
  const { name, blocks, entities } = circuit;
  const opened = eng.call('timeline_open', { circuit: { name, blocks, entities } });
  eng.call('timeline_close', { timeline_id: opened.timeline_id });
  return opened.state.entities;
}

/** Entities by position, with references and stored positions made independent of ids and of the origin. */
function comparable(entities, corner) {
  const place = (p) => p.map((v, i) => Math.round((v - corner[i]) * 1000) / 1000);
  const at = new Map(entities.map((e) => [e.id, place(e.pos).join()]));
  const out = new Map();
  for (const ent of entities) {
    const got = Object.fromEntries(Object.entries(ent).filter(([k]) => !NOT_COMPARED.has(k)));
    for (const k of REF_FIELDS) if (k in got) got[k] = [got[k]].flat().map((r) => at.get(r) ?? 'dangling');
    for (const k of POS_FIELDS) if (k in got) got[k] = place(got[k]);
    if (got.sniffer_dug_history) got.sniffer_dug_history = got.sniffer_dug_history.map(place);
    if ('wind_launch_y' in got) got.wind_launch_y -= corner[1];
    out.set(at.get(ent.id), got);
  }
  return out;
}

function same(a, b) {
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) <= 1e-4 * Math.max(1, Math.abs(a));
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => same(x, b[i]));
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
    return [...keys].every((k) => k in a && k in b && same(a[k], b[k]));
  }
  return a === b;
}

/** {field: ["mob: before -> after"]} for everything the trip lost, changed or invented. */
export function differences(eng, circuit, loaded) {
  const corner = (c) => [0, 1, 2].map((i) => Math.min(...c.blocks.map((b) => b.pos[i])));
  const before = comparable(engineEntities(eng, circuit), corner(circuit));
  const after = comparable(engineEntities(eng, loaded), corner(loaded));
  const out = {};
  const note = (key, text) => (out[key] ||= []).push(text);
  for (const [at, src] of before) {
    const name = src.mob || src.type;
    const got = after.get(at);
    if (!got) {
      note('(entity)', `${name}: missing`);
      continue;
    }
    for (const key of new Set([...Object.keys(src), ...Object.keys(got)])) {
      if (!same(src[key], got[key])) note(key, `${name}: ${JSON.stringify(src[key])} -> ${JSON.stringify(got[key])}`);
    }
  }
  for (const at of after.keys()) if (!before.has(at)) note('(entity)', `${after.get(at).mob || after.get(at).type}: not in the original`);
  return out;
}

/** Tags that the exporter misses and game-written values that the importer misreads, as text. */
export function gameTagProblems(nbt) {
  const cases = JSON.parse(fs.readFileSync(GAME_TAGS, 'utf8'));
  const problems = [];
  for (const [ent, tags] of cases.export) {
    const text = nbt.exportMcfunctionText({ blocks: [{ pos: [0, 0, 0], type: 'solid' }], entities: [{ pos: [0.5, 1, 0.5], ...ent }] });
    for (const tag of tags) if (!text.replace(/[\s"']/g, '').includes(tag)) problems.push(`${ent.mob || ent.type}: no ${tag}`);
  }
  for (const [kind, snbt, want] of cases.import) {
    const [got] = nbt.parseMcfunctionText(`setblock ~ ~ ~ minecraft:stone\nsummon minecraft:${kind} ~0.5 ~1 ~0.5 ${snbt}`).entities;
    for (const [k, v] of Object.entries(want)) if (!same(got[k] ?? null, v)) problems.push(`${kind} ${snbt}: ${k} is ${got[k]}, not ${v}`);
  }
  return problems;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await exchangeFiles(process.argv[2]);
