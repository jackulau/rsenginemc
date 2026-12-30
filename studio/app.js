/**
 * RSEngineMC Studio Controller
 * Connects Three.js 3D Viewport + rsforge.wasm + Browser NBT + Time-Travel/Branching +
 * Causal Backtrace + Compiled JIT + Parallel Trials + Formal Verifier + Headed MC Bridge.
 */

import { WasmEngine } from './wasm_bridge.js';
import { RedstoneRenderer3D } from './renderer3d.js';
import {
  renderHotbarIcon,
  renderItemIcon,
  initMinecraftAssets,
  getBlockCatalog,
  getCatalogEntry,
  getAssetStatus,
  loadResourcePackZip,
  onAssetsUpdated,
} from './textures.js';
import {
  parseAnySchematicFile,
  exportLitematicBytes,
  exportSchemBytes,
  exportStructureNbtBytes,
  exportMcfunctionText,
  mergeCircuits,
} from './nbt.js';

const TEMPLATE_LABELS = {
  __blank__: 'Blank Canvas (Build)',
  xor_gate: 'Compact XOR Gate',
  minecraft_piston_door: 'Minecraft 2×2 Piston Gatehouse',
  impulsesv_item_sorter: 'ImpulseSV Item Sorter',
  shulker_loader_slice: 'Shulker Box Loader',
  cpu_pipeline_32: '32-Stage CPU Pipeline',
  xor_bulky: 'Bulky XOR Gate (Compact Me)',
  unstackable_sorter: 'Unstackable Item Sorter',
  copper_bulb_tff: 'Copper Bulb T-Flip-Flop',
  sticky_piston_tff: 'Sticky Piston Block Spitter',
  tnt_cannon: 'TNT Cannon',
  analog_compare: 'Analog Comparator',
  analog_subtractor: 'Analog Subtractor (0–15)',
  and_gate: 'AND Gate',
  bedrock_movable_chest: 'Movable Chest (Bedrock)',
  blue_ice_item_highway: 'Blue Ice Item Highway',
  cobble_generator: 'Cobblestone Generator',
  concrete_hardener: 'Concrete Hardener',
  daylight_lamp: 'Daylight Sensor Lamp',
  etho_hopper_clock: 'Etho Hopper Clock',
  glass_diode_tower: 'Glass Diode Tower',
  half_adder: 'Half Adder',
  minecart_station: 'Minecart Station',
  nontileable_dust_not: 'Non-Tileable NOT Gate',
  not_gate: 'NOT Gate (Inverter)',
  observer_clock: 'Observer Clock',
  or_gate: 'OR Gate',
  qc_bud_piston: 'Quasi-Connectivity BUD Piston',
  repeater_dlatch: 'Locked Repeater D-Latch',
  sand_gravity_door: 'Sand Gravity Door',
  slime_honey_pusher: 'Slime & Honey Piston Pusher',
  sr_latch: 'SR NOR Latch',
  target_redirect: 'Target Block Redirection',
  tileable_1wide_not: '1-Wide Tileable NOT Gate',
  wireless_sculk_bridge: 'Wireless Sculk Sensor Bridge',
  auto_wool_farm: 'Auto Sheep Wool Farm',
  minecart_unloader_station: 'Minecart Unloader Station',
  iron_golem_farm_killchamber: 'Iron Golem Farm Kill Chamber',
  bonemeal_bamboo_farm: 'Bonemeal Bamboo Farm',
  dropper_item_elevator: 'Dropper Bubble Item Elevator',
  auto_crafter_iron_blocks: '1.21 Auto-Crafter (Iron Blocks)',
};

function formatTemplateName(name) {
  if (!name) return 'Circuit';
  if (TEMPLATE_LABELS[name]) return TEMPLATE_LABELS[name];
  return name.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

function formatPortLabel(name) {
  const map = {
    FILTER_SS: 'Filter Signal',
    SORTED_SS: 'Sorted Signal',
    UNLOCKED: 'Unlocked',
    CAUGHT_SHULKER: 'Caught Shulker',
    SHULKER_SS: 'Shulker Signal',
    OR_OUT: 'OR Out',
    OUT_A: 'Out A',
    OUT_B: 'Out B',
    PUSH: 'Push',
    PULSE: 'Pulse',
    WOOL_SS: 'Wool Barrel',
    OBSERVER: 'Observer',
    SHEAR_NOW: 'Shear Now',
    CHEST_SS: 'Unloaded Chest',
    UNLOADING_RAIL: 'Station Rail',
    RETURNED: 'Returned',
    IRON_CHEST_SS: 'Iron Chest',
    SPAWN: 'Spawn Golem',
    BAMBOO_SS: 'Bamboo Barrel',
    HARVESTER: 'Harvester',
    BONEMEAL: 'Bone Meal',
    TOP_CHEST_SS: 'Top Chest',
    DROPPER_SS: 'Dropper',
    BLOCKS_SS: 'Iron Blocks',
    CRAFTER_SS: 'Crafter Fill',
    PAUSE: 'Pause Hopper',
  };
  return map[name] || name;
}

const CARDINAL_DIRS = ['north', 'east', 'south', 'west'];
const SIX_DIRS = ['north', 'east', 'south', 'west', 'up', 'down'];
const DIRECTIONAL_KINDS = new Set(['repeater', 'comparator', 'piston', 'sticky_piston', 'observer', 'hopper', 'dropper', 'dispenser']);
const SIX_DIR_KINDS = new Set(['piston', 'sticky_piston', 'observer', 'hopper', 'dropper', 'dispenser']);
const ATTACHABLE_KINDS = new Set(['torch', 'lever', 'button']);

const DEFAULT_SPECS = {
  xor_gate: 'Y = A ^ B',
  xor_bulky: 'Y = A ^ B',
  not_gate: 'Y = !A',
  and_gate: 'Y = A & B',
  or_gate: 'Y = A | B',
  half_adder: 'S = A ^ B; C = A & B',
  full_adder: 'S = A ^ B ^ Cin; Cout = (A & B) | (Cin & (A ^ B))',
  mux_2to1: 'Y = (!S & A) | (S & B)',
  analog_subtractor: 'Y = sub(A, B)',
  ripple_adder_4bit: 'S0 = A0 ^ B0',
  cpu_pipeline_32: 'OUT_A = A; OUT_B = B; OR_OUT = A | B',
};

const VERSION_LABELS = {
  java_beta_1_7: 'Java Beta 1.7.3',
  java_1_5: 'Java 1.5 (Redstone)',
  java_1_8: 'Java 1.8 (Slime)',
  java_1_11: 'Java 1.11 (Observers)',
  java_1_16: 'Java 1.16 (Target/Honey)',
  java_1_21: 'Java 1.21.4',
  java_1_21_exp: 'Java 1.21 Exp',
  bedrock_1_21: 'Bedrock 1.21',
};

// Placeable blocks. The first nine fill the hotbar; the rest swap in through the "all blocks" menu.
const BLOCK_LABELS = {
  dust: 'Redstone dust',
  repeater: 'Repeater',
  comparator: 'Comparator',
  torch: 'Redstone torch',
  lever: 'Lever',
  observer: 'Observer',
  piston: 'Piston',
  sticky_piston: 'Sticky piston',
  smooth_stone: 'Smooth stone',
  lamp: 'Redstone lamp',
  copper_bulb: 'Copper bulb',
  hopper: 'Hopper',
  button: 'Stone button',
  target: 'Target block',
  redstone_block: 'Redstone block',
  obsidian: 'Obsidian',
  slime: 'Slime block',
  honey: 'Honey block',
  glass: 'Glass',
  top_slab: 'Top slab',
};
const BLOCK_KINDS = Object.keys(BLOCK_LABELS);
const HOTBAR_SIZE = 9;

const PHASE_NAMES = ['Input', 'Tile tick', 'Block event', 'Block entity', 'Physics', 'Instant propagation'];
const MAX_EVENT_CHIPS = 60;

function getBlockLabel(kind) {
  if (!kind) return 'Block';
  if (BLOCK_LABELS[kind]) return BLOCK_LABELS[kind];
  const cat = getCatalogEntry(kind);
  if (cat?.name) return cat.name;
  return kind.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

const CONTAINER_DIRECT_TYPES = new Set(['barrel', 'chest', 'furnace', 'lectern', 'composter', 'cauldron', 'crafter', 'shulker_box']);
const STORAGE_INV_TYPES = new Set(['hopper', 'dropper', 'dispenser', 'container', 'barrel', 'chest', 'furnace', 'crafter', 'shulker_box']);

function isLecternBlock(blk) {
  return !!blk && (blk.type === 'lectern' || (blk.type === 'container' && blk.kind === 'lectern'));
}

function isStorageContainer(blk) {
  if (!blk) return false;
  if (isLecternBlock(blk)) return false;
  return STORAGE_INV_TYPES.has(blk.type) || blk.type?.endsWith('_shulker_box');
}

function isDirectionalBlock(kind) {
  if (DIRECTIONAL_KINDS.has(kind)) return true;
  const cat = getCatalogEntry(kind);
  if (!cat) return false;
  if (cat.shape === 'stairs' || cat.shape === 'chest' || cat.shape === 'lectern' || cat.shape === 'door' || cat.shape === 'trapdoor' || cat.shape === 'gate' || cat.shape === 'anvil') return true;
  if (kind.endsWith('_log') || kind.endsWith('_wood') || kind.endsWith('_stem') || kind.endsWith('_pillar') || kind === 'hay_block' || kind === 'basalt' || kind === 'bone_block') {
    return true;
  }
  if (
    kind.endsWith('_glazed_terracotta') || kind === 'chiseled_bookshelf' || kind === 'barrel' ||
    kind === 'furnace' || kind === 'blast_furnace' || kind === 'smoker' || kind === 'crafter' ||
    kind === 'loom' || kind === 'beehive' || kind === 'bee_nest' || kind === 'carved_pumpkin' ||
    kind === 'jack_o_lantern' || kind === 'vault' || kind === 'calibrated_sculk_sensor' ||
    kind === 'stonecutter' || kind === 'grindstone' || kind === 'end_portal_frame' || kind === 'bell' ||
    kind.endsWith('command_block')
  ) {
    return true;
  }
  return false;
}

const state = {
  engine: null,
  renderer: null,
  circuit: null,
  originalCircuit: null,
  optimizedCircuit: null,
  showingBefore: false,
  version: 'java_1_21',
  timelineId: null,
  tlState: null,
  jitId: null,
  tool: 'interact',
  placeFacing: 'east',
  manualFacing: false,
  hotbar: BLOCK_KINDS.slice(0, HOTBAR_SIZE),
  slot: HOTBAR_SIZE - 1,
  selectedPos: null,
  playing: false,
  playTimer: null,
  visualTrials: [],
  trialMode: 'blocks',
  browserCat: 'all',
  browserQuery: '',
  browserRenderedCount: 0,
  browserFiltered: [],
  codeLang: 'pseudocode',
  decompileReport: null,
  decompileTimer: null,
};

// --- DOM helpers ---
const $ = (id) => document.getElementById(id);
const JIT_LOG_IDLE = $('jitLog').textContent;
const VERIFY_IDLE = $('verifyOutput').textContent;
const TRIALS_IDLE = $('trialResultsList').textContent;

/** Build an element. Children are appended as text, so names from imported files are never parsed as HTML. */
function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, val] of Object.entries(props)) {
    if (val === null || val === undefined || val === false) continue;
    if (key.startsWith('on')) el[key] = val;
    else el.setAttribute(key, val === true ? '' : val);
  }
  el.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}

function svg(tag, attrs = {}, ...children) {
  const el = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [key, val] of Object.entries(attrs)) el.setAttribute(key, val);
  el.append(...children);
  return el;
}

const icon = (name, cls = 'i') => svg('svg', { class: cls, 'aria-hidden': 'true' }, svg('use', { href: `#i-${name}` }));
const hint = (text) => h('p', { class: 'hint' }, text);
const kvRow = (key, val) => h('div', {}, h('dt', {}, key), h('dd', {}, val));
const samePos = (a, b) => a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
const fmtPos = (pos) => pos.join(', ');
const plural = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;
const fileBase = (name) => (name || 'rsenginemc_circuit').replace(/[^a-zA-Z0-9_-]/g, '_');

function toast(msg, ms = 2600) {
  const el = $('toast');
  el.textContent = msg;
  el.classList.add('show');
  clearTimeout(toast._t);
  toast._t = setTimeout(() => el.classList.remove('show'), ms);
}

/** Status readouts are a small dot plus text; tone is 'pass' | 'warn' | 'fail' | ''. */
function setStatus(id, text, tone = '') {
  $(id).textContent = text;
  $(id).dataset.tone = tone;
}

function setPressed(buttons, isActive) {
  for (const btn of buttons) btn.setAttribute('aria-pressed', String(isActive(btn)));
}

/** Wrap an engine-backed handler so failures surface as a toast instead of dying in the console. */
function guard(fn) {
  return async (...args) => {
    if (!state.engine) return toast('The engine is still loading.');
    try {
      await fn(...args);
    } catch (err) {
      console.error(err);
      toast(`Error: ${err.message}`, 4000);
    }
  };
}

/** Disable a button and swap its label while work runs, yielding once so the label paints first. */
async function withBusy(id, label, fn) {
  const btn = $(id);
  const text = btn.querySelector('span') || btn;
  const idle = text.textContent;
  btn.disabled = true;
  text.textContent = label;
  try {
    await new Promise((resolve) => setTimeout(resolve, 20));
    return await fn();
  } finally {
    btn.disabled = false;
    text.textContent = idle;
  }
}

function downloadBlob(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = h('a', { href: url, download: filename });
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function formatTps(tps) {
  if (!isFinite(tps) || tps <= 0) return '--';
  if (tps >= 1e6) return `${(tps / 1e6).toFixed(2)}M TPS`;
  if (tps >= 1e3) return `${(tps / 1e3).toFixed(1)}K TPS`;
  return `${Math.round(tps)} TPS`;
}

// --- Circuit & Timeline Management ---

/** resetCamera marks a different layout: it also clears the selection and any results for the previous one. */
function openCircuit(circuit, { resetCamera = true, actions = null } = {}) {
  stopPlayback();
  if (state.timelineId !== null) {
    try { state.engine.call('timeline_close', { timeline_id: state.timelineId }); } catch {}
    state.timelineId = null;
  }
  resetJit();

  state.circuit = structuredClone(circuit);
  showCausalEdges([]);
  state.renderer.setDiffHighlights([]);
  if (resetCamera) {
    clearSelection();
    clearResults();
  }

  const params = {
    circuit: state.circuit,
    version: state.version,
    keyframe_interval: 8,
  };
  if (actions && actions.length) params.actions = actions;
  const opened = state.engine.call('timeline_open', params);
  state.timelineId = opened.timeline_id;
  state.tlState = opened.state;
  ruler.reset();

  // Update Y-slice range sliders (keep "All" unbounded so newly built blocks above flat floors never clip)
  const ys = (state.tlState.blocks || []).map((b) => b.pos[1]);
  const minY = ys.length ? Math.min(...ys) : 0;
  const maxY = ys.length ? Math.max(...ys) : 10;
  const sliderMaxY = maxY === minY ? minY + 10 : maxY;
  $('cutMinY').min = minY; $('cutMinY').max = sliderMaxY; $('cutMinY').value = minY; $('cutMinYVal').textContent = minY;
  $('cutMaxY').min = minY; $('cutMaxY').max = sliderMaxY; $('cutMaxY').value = sliderMaxY; $('cutMaxYVal').textContent = 'All';
  state.renderer.xray.minY = -Infinity;
  state.renderer.xray.maxY = Infinity;

  renderTimelineState(resetCamera);
  scheduleDecompile(true);
}

/** Open an unrelated circuit: load its default spec and trials, and drop the last compaction. */
function openFresh(circuit) {
  openCircuit(circuit, { resetCamera: true });
  if (DEFAULT_SPECS[circuit.name]) $('specInput').value = DEFAULT_SPECS[circuit.name];
  generatePresetTrials();
  $('btnToggleBeforeAfter').hidden = true;
  $('climbSummary').replaceChildren();
}

function clearResults() {
  $('verifyOutput').textContent = VERIFY_IDLE;
  $('trialStats').textContent = '';
  $('trialResultsList').replaceChildren(hint(TRIALS_IDLE));
  const qt = $('btnQuickTest');
  if (qt) {
    qt.dataset.tone = '';
    $('quickTestLabel').textContent = 'Run tests';
  }
}

function renderTimelineState(frameCam = false) {
  const st = state.tlState;
  if (!st) return;
  const blocks = st.blocks || [];
  const entities = st.entities || [];

  state.renderer.updateScene(blocks, entities);
  if (frameCam) state.renderer.frameCircuit(blocks);

  // Top-left HUD (clean, readable, zero cryptic FPS/branch clutter)
  const branches = st.branches || [];
  const branch = branches.find((b) => b.id === st.active_branch);
  $('hudCircuitName').textContent = formatTemplateName(state.circuit?.name);
  const entWord = entities.every((e) => e.type === 'item') ? 'item' : 'entity';
  $('hudCircuitInfo').textContent =
    plural(blocks.length, 'block') + (entities.length ? `, ${entities.length === 1 ? `1 ${entWord}` : `${entities.length} ${entWord === 'entity' ? 'entities' : 'items'}`}` : '');
  renderEntitiesList(entities);
  const showBranch = branches.length > 1;
  $('hudBranchWrap').hidden = !showBranch;
  if (showBranch) $('hudBranch').textContent = st.active_branch === 0 ? 'Main' : `Branch #${st.active_branch}`;
  renderPorts();

  // Overview scrubber. The CSS gradient needs the thumb centre, which is inset by half its 8px width.
  const maxGt = Math.max(st.max_gt || 0, st.gt || 0, 20);
  const scrubber = $('tlScrubber');
  const at = (gt) => `calc(4px + (100% - 8px) * ${(gt / maxGt).toFixed(4)})`;
  scrubber.max = maxGt;
  scrubber.value = st.gt;
  scrubber.style.setProperty('--pos', at(st.gt));
  scrubber.style.setProperty('--sim', at(st.max_gt || 0));
  $('gtDisplay').textContent = `Tick ${st.gt} / ${st.max_gt}`;

  renderBranches();
  refreshSubticks(st.gt);
  ruler.draw();
  ruler.scheduleFill();
  if (state.selectedPos) updateInspector(state.selectedPos);
}

/**
 * Clean, intuitive Input toggle buttons & Output signal readouts (no confusing red/green lights).
 */
function renderPorts() {
  const st = state.tlState;
  const inputs = state.circuit.inputs || [];
  const outputs = Object.entries(st.outputs || {});
  const isAnalogIn = (p) => p.kind === 'analog' || p.analog === true;
  const isAnalogOut = (name) => {
    const portDef = (state.circuit.outputs || []).find((p) => p.name === name);
    return portDef?.kind === 'analog' || name.endsWith('_SS');
  };
  const readInput = (p) => {
    const blk = (state.tlState.blocks || []).find((b) => samePos(b.pos, p.pos));
    const on = !!blk && (!!blk.powered || (blk.signal | 0) > 0);
    return { on, value: isAnalogIn(p) ? (blk?.signal ?? 0) : (on ? 1 : 0) };
  };

  const key = JSON.stringify([inputs, outputs.map(([name]) => name)]);
  if (renderPorts.key !== key) {
    renderPorts.key = key;
    $('hudInputs').replaceChildren(...inputs.map((p) => h('button', {
      class: 'port',
      title: isAnalogIn(p) ? `Click to adjust analog signal ${p.name} (0–15)` : `Click to flip ${formatPortLabel(p.name)} ON / OFF`,
      onclick: guard(() => {
        const cur = readInput(p);
        applyTimelineAction({ type: 'set_input', port: p.name, value: isAnalogIn(p) ? (cur.value + 5) % 16 : (cur.on ? 0 : 1) });
      }),
    }, h('span', { class: 'pname' }, formatPortLabel(p.name)), h('span', { class: 'pval' }))));

    $('hudOutputs').replaceChildren(...outputs.map(([name]) => {
      const analog = isAnalogOut(name);
      return h('div', {
        class: 'port',
        title: analog ? `${formatPortLabel(name)} redstone signal strength (0–15)` : `${formatPortLabel(name)} output state`,
      },
      h('span', { class: 'pname' }, formatPortLabel(name)),
      h('span', { class: 'pval' }));
    }));
  }

  inputs.forEach((p, i) => {
    const el = $('hudInputs').children[i];
    const { on, value } = readInput(p);
    el.dataset.on = String(on);
    el.querySelector('.pval').textContent = isAnalogIn(p) ? `${value}/15` : (on ? 'ON' : 'OFF');
  });
  outputs.forEach(([name, value], i) => {
    const el = $('hudOutputs').children[i];
    const analog = isAnalogOut(name);
    el.dataset.on = String(value > 0);
    el.querySelector('.pval').textContent = analog ? `${value}/15` : (value > 0 ? 'ON' : 'OFF');
  });
}

function renderBranches() {
  const st = state.tlState;
  const branches = st.branches || [];
  $('branchField').hidden = branches.length <= 1;
  const sel = $('branchSelect');
  const labels = branches.map((br) => (br.id === 0 ? 'Main timeline' : `Branch #${br.id} (from Tick ${br.forked_at_gt})`));
  const key = labels.join('\n');
  if (renderBranches.key !== key) {
    renderBranches.key = key;
    sel.replaceChildren(...branches.map((br, i) => h('option', { value: br.id }, labels[i])));
  }
  sel.value = String(st.active_branch);
}

function refreshSubticks(gt) {
  if (state.timelineId === null) return;
  const evs = state.engine.call('timeline_subticks', { timeline_id: state.timelineId, gt }).events || [];
  ruler.record(gt, evs.length);
  $('subtickSummary').textContent = plural(evs.length, 'event');

  const strip = $('subtickStrip');
  if (!evs.length) {
    strip.replaceChildren(hint(`No sub-tick events at GT ${gt}. Step forward or toggle an input.`));
    return;
  }
  const chips = evs.slice(0, MAX_EVENT_CHIPS).map((ev) => h('button', {
    class: `micro-chip p${ev.phase}`,
    title: `Phase ${ev.phase}: ${PHASE_NAMES[ev.phase] ?? 'Unknown'}${ev.detail ? `\n${ev.detail}` : ''}`,
    onclick: guard(() => {
      if (!ev.pos) return;
      state.renderer.focusBlock(ev.pos);
      updateInspector(ev.pos);
      traceCausalAt(ev.pos);
    }),
  },
  h('span', {}, h('span', { class: 'phase' }, `P${ev.phase}`), ev.kind),
  h('span', { class: 'detail' }, [ev.pos ? fmtPos(ev.pos) : '', ev.detail || ''].filter(Boolean).join('  '))));
  if (evs.length > MAX_EVENT_CHIPS) chips.push(hint(`+${evs.length - MAX_EVENT_CHIPS} more`));
  strip.replaceChildren(...chips);
  strip.scrollLeft = 0;
}

function applyTimelineAction(action, gt = null) {
  if (state.timelineId === null) return;
  const targetGt = gt !== null ? gt : state.tlState.gt;
  const prevBranch = state.tlState.active_branch;
  const res = state.engine.call('timeline_edit_at', {
    timeline_id: state.timelineId,
    gt: targetGt,
    action,
  });
  state.tlState = res.state;
  ruler.reset();
  if (res.branch_id !== prevBranch) toast(`Edited GT ${targetGt} in the past. Now on branch #${res.branch_id}.`);
  renderTimelineState(false);
  if (action?.type === 'set_block') scheduleDecompile(false);
}

function stepTimeline(ticks) {
  if (state.timelineId === null) return;
  state.tlState = state.engine.call('timeline_step', { timeline_id: state.timelineId, ticks });
  renderTimelineState(false);
}

function seekTimeline(gt) {
  if (state.timelineId === null) return;
  state.tlState = state.engine.call('timeline_seek', { timeline_id: state.timelineId, gt: Math.max(0, gt | 0) });
  renderTimelineState(false);
}

function setPlaying(playing) {
  state.playing = playing;
  $('btnPlay').classList.toggle('playing', playing);
  $('btnPlay').setAttribute('aria-label', playing ? 'Pause' : 'Play');
  const qs = $('btnQuickSim');
  if (qs) {
    qs.dataset.active = String(playing);
    $('quickSimLabel').textContent = playing ? 'Pause' : 'Simulate';
  }
}

function startPlayback() {
  if (state.playing || state.timelineId === null) return;
  setPlaying(true);
  const tickMs = () => Math.max(25, Math.round(1000 / Number($('playSpeed').value || 20)));
  const loop = () => {
    if (!state.playing) return;
    try {
      stepTimeline(1);
    } catch (err) {
      stopPlayback();
      toast(`Playback stopped: ${err.message}`, 4000);
      return;
    }
    state.playTimer = setTimeout(loop, tickMs());
  };
  loop();
}

function stopPlayback() {
  const wasPlaying = state.playing;
  setPlaying(false);
  clearTimeout(state.playTimer);
  if (wasPlaying) ruler.scheduleFill();
}

const togglePlayback = () => (state.playing ? stopPlayback() : startPlayback());
const stepBy = (ticks) => {
  stopPlayback();
  if (ticks < 0) seekTimeline((state.tlState?.gt || 0) + ticks);
  else stepTimeline(ticks);
};

// --- Tick Ruler: a paged close-up of the timeline with per-tick update activity ---
const ruler = {
  TICK_W: 14,
  start: 0,
  dragging: false,
  activity: new Map(), // gt -> { count, final }; the newest tick can still gain events, so it is not final
  fillTimer: 0,
  tooSlow: false,

  reset() {
    this.activity.clear();
    this.tooSlow = false;
  },

  record(gt, count) {
    this.activity.set(gt, { count, final: gt < state.tlState.max_gt });
  },

  /** Fetch missing activity counts for the visible ticks in short slices, only while paused. */
  scheduleFill() {
    clearTimeout(this.fillTimer);
    if (state.playing || this.tooSlow) return;
    this.fillTimer = setTimeout(() => this.fill(), 30);
  },

  fill() {
    const st = state.tlState;
    if (!st || state.timelineId === null || state.playing) return;
    const last = Math.min(st.max_gt, this.start + Math.ceil($('tickRuler').clientWidth / this.TICK_W));
    const sliceStart = performance.now();
    for (let gt = this.start; gt <= last; gt++) {
      const known = this.activity.get(gt);
      if (known && (known.final || gt >= st.max_gt)) continue;
      const callStart = performance.now();
      const sub = state.engine.call('timeline_subticks', { timeline_id: state.timelineId, gt });
      this.record(gt, (sub.events || []).length);
      const now = performance.now();
      if (now - callStart > 12) { this.tooSlow = true; break; }
      if (now - sliceStart > 5) {
        this.fillTimer = setTimeout(() => this.fill(), 0);
        break;
      }
    }
    this.draw();
  },

  draw() {
    const canvas = $('tickRuler');
    const w = canvas.clientWidth;
    const hgt = canvas.clientHeight;
    const st = state.tlState;
    if (!w || !hgt || !st) return;

    const dpr = window.devicePixelRatio || 1;
    const pw = Math.round(w * dpr);
    const ph = Math.round(hgt * dpr);
    if (canvas.width !== pw || canvas.height !== ph) { canvas.width = pw; canvas.height = ph; }
    const ctx = canvas.getContext('2d');
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, hgt);

    // Page the window only when the playhead leaves it, and never mid-drag (the target would run away)
    const { TICK_W } = this;
    const cols = Math.floor(w / TICK_W);
    if (!this.dragging && (st.gt < this.start || st.gt > this.start + cols - 2)) {
      this.start = Math.max(0, st.gt - Math.floor(cols / 4));
    }
    const mid = (gt) => (gt - this.start) * TICK_W + TICK_W / 2;

    // Hatch the ticks that have not been simulated yet
    const simEnd = Math.max(0, (st.max_gt + 1 - this.start) * TICK_W);
    if (simEnd < w) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(simEnd, 0, w - simEnd, hgt);
      ctx.clip();
      ctx.strokeStyle = '#181b21';
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let x = simEnd - (simEnd % 6) - hgt; x < w; x += 6) { ctx.moveTo(x, hgt); ctx.lineTo(x + hgt, 0); }
      ctx.stroke();
      ctx.restore();
    }

    ctx.font = "10px 'JetBrains Mono', ui-monospace, 'Cascadia Mono', Consolas, monospace";
    ctx.textBaseline = 'middle';
    for (let gt = this.start; gt <= this.start + cols; gt++) {
      const x = Math.floor(mid(gt));
      const major = gt % 5 === 0;
      ctx.fillStyle = major ? '#363b48' : '#252832';
      ctx.fillRect(x, 0, 1, major ? 10 : 4);
      if (major) {
        ctx.fillStyle = '#8a909e';
        ctx.fillText(String(gt), x + 4, 7);
      }
      const count = this.activity.get(gt)?.count || 0;
      if (count) {
        const bar = Math.min(12, Math.round(2 + 2 * Math.log2(count)));
        ctx.fillStyle = '#595f6d';
        ctx.fillRect(x - 2, hgt - bar, 5, bar);
      }
    }

    // Ticks where an input or block was edited, and where this branch forked
    ctx.fillStyle = '#e4e7ec';
    for (const gt of new Set(st.edit_ticks || [])) {
      if (gt >= this.start && gt <= this.start + cols) ctx.fillRect(Math.floor(mid(gt)) - 1, 0, 3, 3);
    }
    const branch = (st.branches || []).find((b) => b.id === st.active_branch);
    if (branch && branch.id > 0 && branch.forked_at_gt >= this.start) {
      ctx.strokeStyle = '#8a909e';
      ctx.setLineDash([2, 2]);
      ctx.beginPath();
      ctx.moveTo(Math.floor(mid(branch.forked_at_gt)) + 0.5, 0);
      ctx.lineTo(Math.floor(mid(branch.forked_at_gt)) + 0.5, hgt);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    const px = Math.floor(mid(st.gt));
    ctx.fillStyle = '#7cc4fa';
    ctx.fillRect(px, 0, 1, hgt);
    ctx.fillRect(px - 3, 0, 7, 3);
  },

  wire() {
    const canvas = $('tickRuler');
    const seekTo = (e) => {
      const cols = Math.floor(canvas.clientWidth / this.TICK_W);
      const col = Math.floor((e.clientX - canvas.getBoundingClientRect().left) / this.TICK_W);
      const gt = this.start + Math.max(0, Math.min(cols - 1, col));
      if (gt !== state.tlState?.gt) seekTimeline(gt);
    };
    canvas.onpointerdown = guard((e) => {
      if (e.button !== 0) return;
      canvas.setPointerCapture(e.pointerId);
      this.dragging = true;
      stopPlayback();
      seekTo(e);
    });
    const drag = guard(seekTo);
    canvas.onpointermove = (e) => { if (this.dragging) drag(e); };
    canvas.onpointerup = canvas.onpointercancel = () => {
      this.dragging = false;
      this.draw();
      this.scheduleFill();
    };
    new ResizeObserver(() => { this.draw(); this.scheduleFill(); }).observe($('rulerWrap'));
  },
};

// --- Inspector, Storage-Tech & Causal Backtrace ---
function clearSelection() {
  state.selectedPos = null;
  state.renderer.setSelectedPos(null);
  $('selectedBlockInfo').replaceChildren(
    hint('Click any block to inspect or adjust it. In Interact mode, click levers to flip, repeaters to set delay (1–4t), and comparators to toggle subtract mode.')
  );
  $('blockQuickActions').hidden = true;
  $('blockQuickActions').replaceChildren();
  $('inventoryCard').hidden = true;
}

function renderBlockQuickActions(blk) {
  const box = $('blockQuickActions');
  box.replaceChildren();
  if (!blk) { box.hidden = true; return; }

  const rows = [];
  const setProp = (patch, msg) => {
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, ...patch } });
    if (msg) toast(msg);
  };

  if (blk.type === 'repeater') {
    const cur = blk.delay || 1;
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Delay'),
      h('div', { class: 'segmented sm' }, ...[1, 2, 3, 4].map((d) => h('button', {
        'aria-pressed': String(cur === d),
        onclick: guard(() => setProp({ delay: d }, `Repeater delay: ${d} redstone tick${d > 1 ? 's' : ''}`)),
      }, `${d}t`)))));
  }
  if (blk.type === 'comparator') {
    const sub = blk.mode === 'subtract';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Mode'),
      h('div', { class: 'segmented sm' },
        h('button', { 'aria-pressed': String(!sub), onclick: guard(() => setProp({ mode: 'compare' }, 'Comparator: Compare mode')) }, 'Compare'),
        h('button', { 'aria-pressed': String(sub), onclick: guard(() => setProp({ mode: 'subtract' }, 'Comparator: Subtract mode')) }, 'Subtract'))));
  }
  if (blk.type === 'lever' || blk.type === 'button') {
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Power'),
      h('button', { class: 'sm', onclick: guard(() => toggleInteractiveBlock(blk)) }, blk.powered ? 'Turn OFF' : 'Turn ON')));
  }
  if (isLecternBlock(blk)) {
    const sig = blk.signal | 0;
    const out = h('output', { class: 'mono' }, `${sig}/15`);
    const rng = h('input', {
      type: 'range', min: 0, max: 15, value: sig, 'aria-label': 'Lectern signal strength',
      onchange: guard((e) => {
        const v = Number(e.target.value);
        out.textContent = `${v}/15`;
        const port = (state.circuit.inputs || []).find((p) => samePos(p.pos, blk.pos));
        if (port) applyTimelineAction({ type: 'set_input', port: port.name, value: v });
        else setProp({ signal: v }, `Lectern signal: ${v}/15`);
      }),
    });
    rows.push(h('div', { class: 'slider-row' }, h('label', {}, 'Signal'), rng, out));
  }
  if (blk.type === 'chiseled_bookshelf') {
    const curF = blk.props?.facing || 'north';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Facing'),
      h('div', { class: 'segmented sm' }, ...CARDINAL_DIRS.map((d) => h('button', {
        'aria-pressed': String(curF === d),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), facing: d } }, `Bookshelf facing: ${d}`)),
      }, d[0].toUpperCase())))));
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Slots'),
      h('div', { class: 'segmented sm' }, ...[0, 1, 2, 3, 4, 5].map((si) => {
        const occ = blk.props?.[`slot_${si}_occupied`] === 'true';
        return h('button', {
          'aria-pressed': String(occ),
          title: `Toggle book slot ${si + 1}`,
          onclick: guard(() => setProp({
            props: { ...(blk.props || {}), [`slot_${si}_occupied`]: occ ? 'false' : 'true' },
          }, `Slot ${si + 1}: ${occ ? 'Empty' : 'Book'}`)),
        }, String(si + 1));
      }))));
  }
  if (DIRECTIONAL_KINDS.has(blk.type)) {
    const dirs = SIX_DIR_KINDS.has(blk.type) ? SIX_DIRS : CARDINAL_DIRS;
    const cur = blk.facing || 'east';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Facing'),
      h('div', { class: 'segmented sm' }, ...dirs.map((d) => h('button', {
        'aria-pressed': String(cur === d),
        title: `Face ${d}`,
        onclick: guard(() => setProp({ facing: d }, `Rotated ${getBlockLabel(blk.type)} to ${d}`)),
      }, d[0].toUpperCase())))));
  }
  const cat = getCatalogEntry(blk.type);
  if (cat?.shape === 'slab') {
    const cur = blk.props?.type || 'bottom';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Slab'),
      h('div', { class: 'segmented sm' }, ...['bottom', 'top', 'double'].map((st) => h('button', {
        'aria-pressed': String(cur === st),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), type: st } }, `Slab type: ${st}`)),
      }, st)))));
  }
  if (cat?.shape === 'stairs') {
    const curF = blk.props?.facing || 'east';
    const curH = blk.props?.half || 'bottom';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Facing'),
      h('div', { class: 'segmented sm' }, ...CARDINAL_DIRS.map((d) => h('button', {
        'aria-pressed': String(curF === d),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), facing: d } }, `Stairs facing: ${d}`)),
      }, d[0].toUpperCase())))));
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Half'),
      h('div', { class: 'segmented sm' }, ...['bottom', 'top'].map((hf) => h('button', {
        'aria-pressed': String(curH === hf),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), half: hf } }, `Stairs half: ${hf}`)),
      }, hf)))));
  }
  if (blk.type?.endsWith('_log') || blk.type?.endsWith('_wood') || blk.type?.endsWith('_pillar') || blk.type === 'hay_block') {
    const curA = blk.props?.axis || 'y';
    rows.push(h('div', { class: 'action-row' },
      h('span', { class: 'action-label' }, 'Axis'),
      h('div', { class: 'segmented sm' }, ...['y', 'x', 'z'].map((ax) => h('button', {
        'aria-pressed': String(curA === ax),
        onclick: guard(() => setProp({ props: { ...(blk.props || {}), axis: ax } }, `Axis: ${ax.toUpperCase()}`)),
      }, ax.toUpperCase())))));
  }

  box.hidden = rows.length === 0;
  box.replaceChildren(...rows);
}

function updateInspector(pos) {
  state.selectedPos = pos;
  const blk = (state.tlState?.blocks || []).find((b) => samePos(b.pos, pos));
  const props = blk ? Object.entries(blk).filter(([k]) => k !== 'pos' && k !== 'type') : [];
  const label = blk ? (blk.kind ? getBlockLabel(blk.kind) : getBlockLabel(blk.type)) : 'Air';
  $('selectedBlockInfo').replaceChildren(
    h('div', { class: 'block-head' }, h('b', {}, label), h('span', {}, fmtPos(pos))),
    h('dl', { class: 'kv' }, props.map(([k, v]) => kvRow(k, typeof v === 'string' ? v : JSON.stringify(v)))),
  );
  renderBlockQuickActions(blk);

  // Containers, hoppers and droppers show authentic Minecraft pixel-art inventory slots
  const isStorage = isStorageContainer(blk);
  $('inventoryCard').hidden = !isStorage;
  if (!isStorage) return;

  const inv = (state.tlState?.inventories || []).find((iv) => samePos(iv.pos, pos));
  const invSize = inv?.size || (blk.type === 'hopper' ? 5 : ((blk.type === 'dropper' || blk.type === 'dispenser' || blk.type === 'crafter' || blk.kind === 'crafter') ? 9 : ((blk.type === 'furnace' || blk.kind === 'furnace') ? 3 : 27)));
  const dense = new Array(invSize).fill(null);
  for (const s of inv?.slots || []) {
    if (s && s.slot >= 0 && s.slot < invSize) dense[s.slot] = s;
  }
  const total = inv?.total_items ?? dense.reduce((acc, s) => acc + (s ? s.count : 0), 0);
  const sig = inv?.signal ?? blk.signal ?? '-';
  $('invMeta').textContent = `${plural(total, 'item')} · SS ${sig}`;
  const grid = $('invGrid');
  grid.classList.toggle('slots-5', invSize === 5);
  grid.replaceChildren(...dense.map((s) => (s
    ? h('div', {
        class: 'inv-slot filled',
        title: `${s.count} × ${String(s.item).replace(/^minecraft:/, '').replace(/_/g, ' ')} (max stack ${s.max_stack})`,
      },
      h('img', { src: renderItemIcon(s.item), alt: s.item, draggable: 'false' }),
      s.count > 1 ? h('span', { class: 'cnt' }, s.count) : h('span', { class: 'cnt' }, '1'))
    : h('div', { class: 'inv-slot', title: 'Empty slot' }))));
}

function renderEntitiesList(entities) {
  const card = $('entitiesCard');
  const list = $('entitiesList');
  if (!card || !list) return;
  if (!entities || !entities.length) {
    card.hidden = true;
    list.replaceChildren();
    return;
  }
  card.hidden = false;
  $('entitiesCount').textContent = String(entities.length);
  list.replaceChildren(...entities.slice(0, 24).map((e) => {
    const posStr = (e.pos || [0, 0, 0]).map((v) => v.toFixed(1)).join(', ');
    let label = e.type || 'entity';
    let meta = posStr;
    if (e.type === 'mob') {
      label = `${(e.mob || 'mob').replace(/_/g, ' ')}`;
      const hp = `${Math.max(0, Math.round(e.health ?? 0))}/${Math.round(e.max_health ?? 0)} HP`;
      const flags = [hp];
      if (e.sheared) flags.push('sheared');
      if (e.on_fire > 0) flags.push('burning');
      if (e.baby) flags.push('baby');
      meta = `${flags.join(' · ')} · (${posStr})`;
    } else if (e.type?.includes('minecart')) {
      label = e.type.replace(/_/g, ' ');
      const items = e.inventory?.total_items;
      meta = `${items !== undefined ? `${items} items · ` : ''}(${posStr})`;
    } else if (e.type === 'item') {
      label = `${e.count || 1}x ${(e.item || 'item').replace(/_/g, ' ')}`;
      meta = `(${posStr})`;
    } else {
      label = label.replace(/_/g, ' ');
    }
    return h('div', { class: 'list-item' },
      h('span', { class: 'gt' }, `#${e.id}`),
      h('span', { class: 'main' }, label, h('span', { class: 'sub' }, meta)));
  }));
}

/** Draw causal edges in the viewport and list them. emptyText explains an empty list. */
function showCausalEdges(edges, emptyText = 'Use the Trace tool on a block, or select one and choose Trace cause.') {
  state.renderer.setCausalEdges(edges);
  $('causalCount').textContent = plural(edges.length, 'edge');
  if (!edges.length) {
    $('causalList').replaceChildren(hint(emptyText));
    return;
  }
  $('causalList').replaceChildren(...edges.map((e) => h('button', {
    class: 'list-item',
    title: `Go to the cause at GT ${e.from_gt}`,
    onclick: guard(() => {
      stopPlayback();
      seekTimeline(e.from_gt);
      state.renderer.focusBlock(e.from_pos);
      updateInspector(e.from_pos);
    }),
  },
  h('span', { class: 'gt' }, e.from_gt === e.to_gt ? `GT ${e.from_gt}` : `GT ${e.from_gt}-${e.to_gt}`),
  h('span', { class: 'main' }, `${e.from_pos.join(',')} → ${e.to_pos.join(',')}`,
    h('span', { class: 'sub' }, e.kind || e.detail || '')))));
}

function traceCausalAt(pos) {
  if (state.timelineId === null || !pos) return;
  const trace = state.engine.call('timeline_causal_trace', {
    timeline_id: state.timelineId,
    gt: state.tlState.gt,
    pos,
    window_gt: 32,
    max_depth: 20,
  });
  const edges = trace.edges || [];
  showCausalEdges(edges, `Nothing changed ${fmtPos(pos)} in the last 32 ticks. Toggle an input, step forward, then trace again.`);
  toast(edges.length
    ? `${plural(edges.length, 'causal link')} to ${fmtPos(pos)}`
    : `No causal links to ${fmtPos(pos)} in the last 32 ticks`);
}

// --- 3D Viewport Click & Minecraft Creative Interactions ---
function toggleInteractiveBlock(blk) {
  const port = (state.circuit.inputs || []).find((p) => samePos(p.pos, blk.pos));
  if (port) {
    applyTimelineAction({ type: 'set_input', port: port.name, value: blk.powered ? 0 : 1 });
  } else {
    applyTimelineAction({
      type: 'set_block',
      pos: blk.pos,
      block: { ...blk, powered: !blk.powered },
    });
  }
}

function normalToAttachment(normal) {
  if (!normal) return 'down';
  const [nx, ny, nz] = normal;
  if (ny > 0) return 'down';
  if (ny < 0) return 'up';
  if (nx > 0) return 'west';
  if (nx < 0) return 'east';
  if (nz > 0) return 'north';
  if (nz < 0) return 'south';
  return 'down';
}

function getEffectivePlaceFacing(kind) {
  if (!isDirectionalBlock(kind)) return 'east';
  if (state.manualFacing) {
    if (!SIX_DIR_KINDS.has(kind) && (state.placeFacing === 'up' || state.placeFacing === 'down')) {
      return 'east';
    }
    return state.placeFacing;
  }
  if (kind === 'hopper') return 'down';
  return state.renderer?.getHorizontalLookFacing() || 'east';
}

function updateBuildBanner() {
  const banner = $('buildBanner');
  if (state.tool !== 'place') {
    banner.hidden = true;
    state.renderer?.setHoverConfig({ tool: state.tool, showArrow: false });
    return;
  }
  const kind = state.hotbar[state.slot];
  const directional = isDirectionalBlock(kind);
  const facing = getEffectivePlaceFacing(kind);
  banner.hidden = false;
  $('btnRotateBlock').hidden = !directional;
  $('buildBannerText').textContent = directional
    ? `Placing ${getBlockLabel(kind)} · Facing ${facing}`
    : `Placing ${getBlockLabel(kind)}`;
  state.renderer?.setHoverConfig({ tool: 'place', facing, showArrow: directional });
}

function rotatePlaceFacing() {
  const kind = state.hotbar[state.slot];
  if (!isDirectionalBlock(kind)) return;
  const dirs = SIX_DIR_KINDS.has(kind) ? SIX_DIRS : CARDINAL_DIRS;
  const cur = getEffectivePlaceFacing(kind);
  state.placeFacing = dirs[(dirs.indexOf(cur) + 1) % dirs.length];
  state.manualFacing = true;
  updateBuildBanner();
}

function onBlockClick3D(blk, adjPos, normal) {
  updateInspector(blk.pos);

  if (state.tool === 'causal') {
    traceCausalAt(blk.pos);
    return;
  }
  if (state.tool === 'erase') {
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { type: 'air' } });
    return;
  }
  if (state.tool === 'place') {
    const kind = state.hotbar[state.slot];
    applyTimelineAction({ type: 'set_block', pos: adjPos, block: makePaletteBlock(kind, normal) });
    return;
  }

  // Interact mode — authentic Minecraft block interactions!
  if (blk.type === 'lever' || blk.type === 'button') {
    toggleInteractiveBlock(blk);
  } else if (blk.type === 'repeater') {
    const nextDelay = ((blk.delay || 1) % 4) + 1;
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, delay: nextDelay } });
    toast(`Repeater delay: ${nextDelay} redstone tick${nextDelay > 1 ? 's' : ''}`);
  } else if (blk.type === 'comparator') {
    const nextMode = blk.mode === 'subtract' ? 'compare' : 'subtract';
    applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, mode: nextMode } });
    toast(`Comparator mode: ${nextMode === 'subtract' ? 'Subtract' : 'Compare'}`);
  } else if (isLecternBlock(blk)) {
    const nextSig = ((blk.signal | 0) + 5) % 16;
    const port = (state.circuit.inputs || []).find((p) => samePos(p.pos, blk.pos));
    if (port) applyTimelineAction({ type: 'set_input', port: port.name, value: nextSig });
    else applyTimelineAction({ type: 'set_block', pos: blk.pos, block: { ...blk, signal: nextSig } });
    toast(`Lectern signal: ${nextSig}/15`);
  }
}

function onFloorPlace3D(adjPos, normal) {
  if (state.tool !== 'place') return;
  const kind = state.hotbar[state.slot];
  applyTimelineAction({ type: 'set_block', pos: adjPos, block: makePaletteBlock(kind, normal) });
}

function onPickBlock3D(blk) {
  if (!blk) return;
  const kind = blk.type === 'solid' ? 'smooth_stone' : (blk.type === 'container' && blk.kind ? blk.kind : blk.type);
  if (kind && kind !== 'air') {
    pickBlock(kind);
    toast(`Picked ${getBlockLabel(kind)}`);
  }
}

function makePaletteBlock(kind, normal = [0, 1, 0]) {
  const facing = getEffectivePlaceFacing(kind);
  const attached = ATTACHABLE_KINDS.has(kind) || kind.endsWith('_button') || kind === 'redstone_torch' ? normalToAttachment(normal) : 'down';
  if (kind === 'dust' || kind === 'redstone_wire') return { type: 'dust', power: 0 };
  if (kind === 'torch' || kind === 'redstone_torch') return { type: 'torch', attached: attached === 'up' ? 'down' : attached, lit: true };
  if (kind === 'repeater') return { type: 'repeater', facing, delay: 1, powered: false, locked: false };
  if (kind === 'comparator') return { type: 'comparator', facing, mode: 'compare', output: 0 };
  if (kind === 'lever') return { type: 'lever', attached, powered: false };
  if (kind === 'button' || kind.endsWith('_button')) return { type: 'button', attached, powered: false, wood: kind !== 'button' && !kind.includes('stone') };
  if (kind === 'lamp' || kind === 'redstone_lamp') return { type: 'lamp', lit: false };
  if (kind === 'copper_bulb' || kind.endsWith('_copper_bulb')) return { type: 'copper_bulb', lit: false, powered: false };
  if (kind === 'piston' || kind === 'sticky_piston') return { type: kind, facing, extended: false };
  if (kind === 'observer') return { type: 'observer', facing, powered: false };
  if (kind === 'hopper') return { type: 'hopper', facing, items: 0, cooldown: 0, locked: false };
  if (kind === 'dropper' || kind === 'dispenser') return { type: kind, facing, triggered: false, items: 0 };
  if (kind === 'slime_block') return { type: 'slime' };
  if (kind === 'honey_block') return { type: 'honey' };
  if (['barrel', 'chest', 'furnace', 'lectern', 'composter', 'cauldron', 'crafter', 'shulker_box'].includes(kind)) {
    return { type: 'container', kind, signal: kind === 'lectern' ? 1 : 0 };
  }
  if (kind.endsWith('_shulker_box')) return { type: kind, props: { facing: 'up' } };
  if (kind === 'iron_door' || kind === 'oak_door') return { type: kind, open: false };
  if (kind.endsWith('_door')) return { type: kind, props: { facing, half: 'lower', open: 'false' } };
  if (kind === 'iron_trapdoor') return { type: 'trapdoor', open: false, props: { _mc_id: kind, facing, half: 'bottom' } };
  if (kind.endsWith('_trapdoor')) return { type: kind, props: { facing, half: 'bottom', open: 'false' } };
  if (kind === 'oak_fence_gate') return { type: 'oak_fence_gate', open: false };
  if (kind.endsWith('_fence_gate')) return { type: kind, props: { facing, open: 'false' } };
  if (kind.endsWith('_rail') || kind === 'rail') {
    const rk = { powered_rail: 'powered', activator_rail: 'activator', detector_rail: 'detector' }[kind] || 'normal';
    return { type: 'rail', kind: rk, axis: facing === 'north' || facing === 'south' ? 'north_south' : 'east_west', powered: false };
  }
  // Universal Minecraft 1.21.4 block placement with automatic orientation/axis/half!
  const cat = getCatalogEntry(kind);
  if (cat?.shape === 'stairs') {
    const half = normal && normal[1] < 0 ? 'top' : 'bottom';
    return { type: kind, props: { facing, half } };
  }
  if (cat?.shape === 'slab') {
    const slabType = normal && normal[1] < 0 ? 'top' : 'bottom';
    return { type: kind, props: { type: slabType } };
  }
  if (kind.endsWith('_log') || kind.endsWith('_wood') || kind.endsWith('_stem') || kind.endsWith('_pillar') || kind === 'hay_block') {
    const axis = normal && Math.abs(normal[0]) > 0 ? 'x' : (normal && Math.abs(normal[2]) > 0 ? 'z' : 'y');
    return { type: kind, props: { axis } };
  }
  if (isDirectionalBlock(kind)) {
    return { type: kind, props: { facing } };
  }
  return { type: kind };
}

// --- Tools & Hotbar ---
function setTool(tool) {
  state.tool = tool;
  setPressed(document.querySelectorAll('.tool-btn'), (btn) => btn.dataset.tool === tool);
  $('viewportWrap').dataset.tool = tool;
  updateBuildBanner();
}

function selectSlot(index) {
  state.slot = index;
  state.manualFacing = false;
  setPressed($('hotbarSlots').children, (btn) => Number(btn.dataset.slot) === index);
  setTool('place');
}

const blockIcon = (kind) => h('img', { src: renderHotbarIcon(kind), 'data-bid': kind, alt: '', draggable: 'false' });

function refreshVisibleIcons() {
  for (const img of document.querySelectorAll('img[data-bid]')) {
    img.src = renderHotbarIcon(img.dataset.bid);
  }
  const st = getAssetStatus();
  const texLbl = $('texSourceLabel');
  if (texLbl) texLbl.textContent = `Textures: ${st.source}`;
}

function renderHotbar() {
  $('hotbarSlots').replaceChildren(...state.hotbar.map((kind, i) => {
    const lbl = getBlockLabel(kind);
    return h('button', {
      class: 'slot',
      'data-slot': i,
      'data-name': lbl,
      'aria-label': `Slot ${i + 1}: ${lbl}`,
      'aria-pressed': String(i === state.slot),
      onclick: () => selectSlot(i),
    }, h('span', { class: 'key' }, i + 1), blockIcon(kind));
  }));
}

// --- Full 1,087-Block Searchable Creative Inventory Browser ---
const BROWSER_PAGE = 84;

function getBrowserEntries() {
  const catList = getBlockCatalog();
  if (catList.length) return catList;
  return BLOCK_KINDS.map((id) => ({ id, name: getBlockLabel(id), cat: 'redstone' }));
}

function makeBrowserTile(entry) {
  return h('button', {
    class: 'bb-tile',
    title: `${entry.name} (minecraft:${entry.id})`,
    'aria-label': entry.name,
    onclick: () => {
      $('blockMenu').hidePopover();
      pickBlock(entry.id);
      toast(`Equipped ${entry.name}`);
    },
  },
  h('img', { src: renderHotbarIcon(entry.id), 'data-bid': entry.id, alt: '', loading: 'lazy', draggable: 'false' }),
  h('span', {}, entry.name));
}

function appendBrowserPage() {
  const grid = $('blockBrowserGrid');
  if (!grid) return;
  const start = state.browserRenderedCount;
  if (start >= state.browserFiltered.length) return;
  const slice = state.browserFiltered.slice(start, start + BROWSER_PAGE);
  const frag = document.createDocumentFragment();
  for (const entry of slice) frag.appendChild(makeBrowserTile(entry));
  grid.appendChild(frag);
  state.browserRenderedCount = start + slice.length;
}

function renderBlockBrowser(resetScroll = true) {
  const grid = $('blockBrowserGrid');
  if (!grid) return;
  const all = getBrowserEntries();
  const q = state.browserQuery.trim().toLowerCase();
  const cat = state.browserCat;

  const filtered = all.filter((b) => {
    if (cat !== 'all' && b.cat !== cat) return false;
    if (!q) return true;
    return b.name.toLowerCase().includes(q) || b.id.includes(q);
  });

  state.browserFiltered = filtered;
  state.browserRenderedCount = 0;
  $('blockBrowserCount').textContent = `${filtered.length.toLocaleString()} / ${all.length.toLocaleString()}`;
  const st = getAssetStatus();
  const texLbl = $('texSourceLabel');
  if (texLbl) texLbl.textContent = `Textures: ${st.source}`;

  grid.replaceChildren();
  if (!filtered.length) {
    grid.appendChild(h('div', { class: 'bb-empty' }, `No blocks match "${state.browserQuery}".`));
    return;
  }
  appendBrowserPage();
  if (resetScroll) grid.scrollTop = 0;
}

/** Pick any block: jump to its slot if it is on the hotbar, otherwise swap it into the current slot. */
function pickBlock(kind) {
  const existing = state.hotbar.indexOf(kind);
  if (existing === -1) {
    state.hotbar[state.slot] = kind;
    renderHotbar();
  }
  selectSlot(existing === -1 ? state.slot : existing);
}

// --- Orientation Compass ---
const COMPASS_AXES = [
  { view: 'east', opposite: 'west', letter: 'E', name: '+X', axis: 'x', col: 0, sign: 1 },
  { view: 'west', opposite: 'east', letter: 'W', name: '-X', axis: 'x', col: 0, sign: -1 },
  { view: 'top', opposite: 'bottom', letter: 'U', name: '+Y', axis: 'y', col: 1, sign: 1 },
  { view: 'bottom', opposite: 'top', letter: 'D', name: '-Y', axis: 'y', col: 1, sign: -1 },
  { view: 'south', opposite: 'north', letter: 'S', name: '+Z', axis: 'z', col: 2, sign: 1 },
  { view: 'north', opposite: 'south', letter: 'N', name: '-Z', axis: 'z', col: 2, sign: -1 },
];
const COMPASS_CENTER = 52;
const COMPASS_ARM = 30;

function buildCompass() {
  for (const a of COMPASS_AXES) {
    const cls = `axis-${a.axis}${a.sign < 0 ? ' neg' : ''}`;
    a.line = svg('line', { class: cls, x1: COMPASS_CENTER, y1: COMPASS_CENTER });
    $('compassLines').append(a.line);
    if (a.sign > 0) {
      a.text = svg('text', { class: cls }, a.name);
      $('compassLines').append(a.text);
    }
    a.btn = h('button', {
      class: `axis-btn ${cls}`,
      title: `${a.name} (${a.letter})`,
      'aria-label': `View from ${a.view}, ${a.name}`,
      // Already looking down this axis: flip to the far side, as in other CAD viewports
      onclick: () => state.renderer?.snapView(a.depth > 0.99 ? a.opposite : a.view),
    }, a.letter);
    $('compass').append(a.btn);
  }
  $('btnViewIso').onclick = () => state.renderer?.snapView('iso');
  updateCompass({ x: -0.2597, y: 0.2893, z: 0.0819, w: 0.9177 }); // the renderer's starting camera
}

/** Project the world axes into camera space. q is the camera's world rotation. */
function updateCompass({ x, y, z, w }) {
  const right = [1 - 2 * (y * y + z * z), 2 * (x * y + w * z), 2 * (x * z - w * y)];
  const up = [2 * (x * y - w * z), 1 - 2 * (x * x + z * z), 2 * (y * z + w * x)];
  const back = [2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y)];
  for (const a of COMPASS_AXES) {
    const dx = right[a.col] * a.sign;
    const dy = -up[a.col] * a.sign;
    a.depth = back[a.col] * a.sign;
    const px = COMPASS_CENTER + dx * COMPASS_ARM;
    const py = COMPASS_CENTER + dy * COMPASS_ARM;
    a.line.setAttribute('x2', px.toFixed(1));
    a.line.setAttribute('y2', py.toFixed(1));
    a.btn.style.transform = `translate(${(px - 9).toFixed(1)}px, ${(py - 9).toFixed(1)}px)`;
    a.btn.style.zIndex = String(10 + Math.round(a.depth * 9));
    a.btn.style.opacity = (0.8 + 0.2 * a.depth).toFixed(2);
    if (a.text) {
      const len = Math.hypot(dx, dy) || 1;
      a.text.setAttribute('x', (px + (dx / len) * 14).toFixed(1));
      a.text.setAttribute('y', (py + (dy / len) * 14).toFixed(1));
      a.text.style.opacity = Math.max(0, Math.min(1, (len - 0.4) / 0.25)).toFixed(2);
    }
  }
}

// --- Live Build-to-Code Decompiler ---
const CODE_EXTENSIONS = {
  pseudocode: 'txt',
  python: 'py',
  javascript: 'js',
  verilog: 'v',
  dsl: 'build.py',
};

const CODE_KEYWORDS = {
  pseudocode: new Set(['PORTS', 'BEHAVIOR', 'MECHANICS', 'NOTES', 'SIGNAL', 'FLOW', 'INPUT', 'OUTPUT', 'SET', 'STATE', 'IF', 'ELSE', 'OTHERWISE', 'ON', 'RISING', 'PULSE', 'HOLD', 'LOOP', 'EVERY', 'AND', 'OR', 'XOR', 'NOT', 'TOGGLE', 'OFF', 'ON']),
  python: new Set(['def', 'class', 'return', 'if', 'elif', 'else', 'for', 'in', 'from', 'import', 'and', 'or', 'not', 'int', 'bool', 'dict', 'list', 'str', 'None', 'True', 'False', 'self', 'max', 'min']),
  javascript: new Set(['export', 'function', 'class', 'const', 'let', 'return', 'if', 'else', 'constructor', 'this', 'Boolean', 'Math', 'true', 'false']),
  verilog: new Set(['module', 'endmodule', 'input', 'output', 'wire', 'reg', 'assign', 'initial', 'always', 'posedge', 'begin', 'end', 'if', 'else']),
  dsl: new Set(['from', 'import', 'True', 'False']),
};

function highlightCodeLine(line, lang, inBlockComment = false) {
  const frag = document.createDocumentFragment();
  if (inBlockComment || /^\s*(\/\*\*|\*|\*\/|""")/.test(line)) {
    frag.append(h('span', { class: 'tok-cm' }, line));
    return frag;
  }
  const kws = CODE_KEYWORDS[lang] || CODE_KEYWORDS.python;
  const cmIdx = lang === 'python' || lang === 'dsl' || lang === 'pseudocode'
    ? line.indexOf('#')
    : line.indexOf('//');
  const altCmIdx = lang === 'pseudocode' ? line.indexOf('//') : -1;
  let splitAt = cmIdx;
  if (altCmIdx !== -1 && (splitAt === -1 || altCmIdx < splitAt)) splitAt = altCmIdx;

  const codePart = splitAt >= 0 ? line.slice(0, splitAt) : line;
  const cmPart = splitAt >= 0 ? line.slice(splitAt) : '';

  const tokenRe = /("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b\d+(?:'[bdh][0-9a-fA-F]+|\.\d+)?\b|\b[A-Za-z_][A-Za-z0-9_]*\b)/g;
  let last = 0;
  let m;
  while ((m = tokenRe.exec(codePart)) !== null) {
    if (m.index > last) frag.append(codePart.slice(last, m.index));
    const tok = m[0];
    if (tok[0] === '"' || tok[0] === "'") frag.append(h('span', { class: 'tok-str' }, tok));
    else if (/^\d/.test(tok)) frag.append(h('span', { class: 'tok-num' }, tok));
    else if (kws.has(tok)) frag.append(h('span', { class: 'tok-kw' }, tok));
    else if (/^[A-Z][A-Z0-9_]*$/.test(tok) && tok.length <= 16) frag.append(h('span', { class: 'tok-id' }, tok));
    else frag.append(tok);
    last = m.index + tok.length;
  }
  if (last < codePart.length) frag.append(codePart.slice(last));
  if (cmPart) frag.append(h('span', { class: 'tok-cm' }, cmPart));
  return frag;
}

function renderCodeView() {
  const rep = state.decompileReport;
  if (!rep) return;
  $('codeKindLabel').textContent = rep.kind_label || rep.kind || 'Build';
  $('codeHeadline').textContent = rep.headline || '';

  const eqBox = $('codeEquations');
  const eqs = rep.equations || [];
  eqBox.hidden = eqs.length === 0;
  eqBox.replaceChildren(...eqs.map((e) => h('div', { class: 'eq-pill' },
    h('span', {}, `${e.output} = ${e.plain}`),
    h('span', { class: 'eq-lat' }, `${e.latency_gt} GT`))));

  const src = rep.code?.[state.codeLang] || '';
  const codeEl = h('code', {});
  const lines = src.split('\n');
  let inDoc = false;
  lines.forEach((ln, idx) => {
    const trimmed = ln.trim();
    const startsDoc = (state.codeLang === 'python' && trimmed.startsWith('"""')) || (state.codeLang === 'javascript' && trimmed.startsWith('/**'));
    const singleLineDoc = state.codeLang === 'python' && trimmed.startsWith('"""') && trimmed.endsWith('"""') && trimmed.length >= 6;
    const isCommentLine = inDoc || startsDoc;
    codeEl.append(highlightCodeLine(ln, state.codeLang, isCommentLine));
    if (startsDoc && !singleLineDoc) inDoc = true;
    else if (inDoc && (trimmed.endsWith('"""') || trimmed.endsWith('*/'))) inDoc = false;
    if (idx < lines.length - 1) codeEl.append('\n');
  });
  $('codeViewer').replaceChildren(codeEl);

  const steps = rep.signal_steps || [];
  $('codeFlowCount').textContent = plural(steps.length, 'step');
  $('codeFlowList').replaceChildren(...(steps.length
    ? steps.map((st, i) => h('button', {
        class: 'list-item',
        title: `Focus ${st.label} at (${st.pos.join(', ')})`,
        onclick: () => {
          state.renderer?.focusBlock(st.pos);
          updateInspector(st.pos);
        },
      },
      h('span', { class: 'gt' }, String(i + 1)),
      h('span', { class: 'main' }, st.label,
        h('span', { class: 'sub' }, [fmtPos(st.pos), st.detail].filter(Boolean).join(' · ')))))
    : [hint('Place redstone components (levers, dust, repeaters, pistons, lamps) to trace live signal flow.')]));
}

function refreshDecompileNow() {
  if (!state.engine || !state.circuit) return;
  try {
    const blocks = state.tlState?.blocks || state.circuit.blocks || [];
    const occupied = new Set(blocks.map((b) => b.pos.join(',')));
    const liveCircuit = {
      ...state.circuit,
      blocks,
      inputs: (state.circuit.inputs || []).filter((p) => occupied.has(p.pos.join(','))),
      outputs: (state.circuit.outputs || []).filter((p) => occupied.has(p.pos.join(','))),
      inventories: state.tlState?.inventories || state.circuit.inventories,
    };
    state.decompileReport = state.engine.call('decompile_circuit', {
      circuit: liveCircuit,
      version: state.version,
    });
    renderCodeView();
  } catch (err) {
    console.error(err);
    $('codeHeadline').textContent = `Decompile error: ${err.message}`;
  }
}

function scheduleDecompile(immediate = false) {
  clearTimeout(state.decompileTimer);
  if (immediate) {
    refreshDecompileNow();
  } else {
    state.decompileTimer = setTimeout(refreshDecompileNow, 120);
  }
}

// --- Compiled Redstone JIT ---
const JIT_STEP_BUTTONS = { btnJitStep1k: 1_000, btnJitStep50k: 50_000, btnJitStep250k: 250_000 };

function closeJit() {
  if (state.jitId !== null) {
    try { state.engine.call('jit_close', { jit_id: state.jitId }); } catch {}
    state.jitId = null;
  }
  for (const id of Object.keys(JIT_STEP_BUTTONS)) $(id).disabled = true;
}

function resetJit() {
  closeJit();
  setStatus('jitBadge', 'Idle');
  for (const id of ['jitVoxelTps', 'jitFastTps', 'jitSpeedup', 'jitCollapsed']) $(id).textContent = '--';
  $('jitDetail').textContent = '';
  $('jitLog').textContent = JIT_LOG_IDLE;
}

function compileAndBenchJit() {
  if (!state.circuit) return;
  try {
    resetJit();
    const comp = state.engine.call('jit_compile', { circuit: state.circuit, version: state.version });
    if (!comp.compiled) {
      setStatus('jitBadge', 'Not compiled', 'warn');
      $('jitDetail').textContent = comp.reason || 'Circuit has moving parts or fluids, so it runs on the voxel engine.';
      $('jitLog').textContent = `Not eligible for JIT: ${comp.reason}\nTry a static logic circuit such as cpu_pipeline_32, xor_gate, ripple_adder_4bit or full_adder.`;
      return;
    }
    state.jitId = comp.jit_id;
    for (const id of Object.keys(JIT_STEP_BUTTONS)) $(id).disabled = false;

    // wasm32 has no usable Instant::now, so time both engines from JS
    const vStart = performance.now();
    state.engine.call('simulate', { circuit: state.circuit, version: state.version, ticks: 500 });
    const vMs = Math.max(0.1, performance.now() - vStart);
    const voxelTps = 500 / (vMs / 1000);

    const jTicks = 100_000;
    const jStart = performance.now();
    const jStep = state.engine.call('jit_step', { jit_id: state.jitId, ticks: jTicks });
    const jMs = Math.max(0.1, performance.now() - jStart);
    const jitTps = jTicks / (jMs / 1000);
    const speedup = jitTps / Math.max(1, voxelTps);

    // Also run the engine's bit-exact verification check
    const bench = state.engine.call('jit_benchmark', { circuit: state.circuit, version: state.version, ticks: 2000 });

    $('jitVoxelTps').textContent = formatTps(voxelTps);
    $('jitFastTps').textContent = formatTps(jitTps);
    $('jitSpeedup').textContent = `${speedup.toFixed(0)}x`;
    $('jitCollapsed').textContent = String(comp.collapsed_dust);
    setStatus('jitBadge', bench.bit_exact ? 'Bit-exact' : 'Mismatch', bench.bit_exact ? 'pass' : 'fail');
    $('jitDetail').textContent = `${comp.node_count} nodes, ${comp.edge_count} edges, ${bench.checks_passed}/${bench.checks_total} checks passed`;
    $('jitLog').textContent =
      `Compiled ${state.circuit.name}\n` +
      `Voxel      ${formatTps(voxelTps)}\n` +
      `JIT        ${formatTps(jitTps)} (${speedup.toFixed(1)}x)\n` +
      `Bit-exact  ${bench.bit_exact} (${bench.checks_passed}/${bench.checks_total})\n` +
      `JIT GT     ${jStep.gt}\n` +
      `Outputs    ${JSON.stringify(jStep.outputs)}`;
  } catch (err) {
    $('jitLog').textContent = `JIT error: ${err.message}`;
  }
}

function jitBurstStep(ticks) {
  if (state.jitId === null) return;
  const t0 = performance.now();
  const res = state.engine.call('jit_step', { jit_id: state.jitId, ticks });
  const ms = Math.max(0.05, performance.now() - t0);
  const tps = ticks / (ms / 1000);
  $('jitLog').textContent =
    `Stepped ${ticks.toLocaleString()} GT in ${ms.toFixed(2)} ms (${formatTps(tps)})\n` +
    `JIT GT     ${res.gt.toLocaleString()}\n` +
    `Outputs    ${JSON.stringify(res.outputs)}`;
}

// --- Visual-Block + Code Parallel Trial Runner ---
function generatePresetTrials() {
  const cname = state.circuit?.name || '';
  const inputs = state.circuit?.inputs || [];
  const outputs = state.circuit?.outputs || [];
  const blocks = state.circuit?.blocks || [];
  const hasStorage = blocks.some((b) => b.type === 'hopper' || b.type === 'dropper' || b.type === 'dispenser' || b.type === 'container' || CONTAINER_DIRECT_TYPES.has(b.type));
  let trials = [];
  if (cname === 'minecraft_piston_door') {
    trials = [
      {
        name: 'door_closes_and_locks',
        total_ticks: 20,
        actions: [{ gt: 0, type: 'set_input', port: 'DOOR', value: 1 }],
        assertions: [
          { at_gt: 16, type: 'output_equals', port: 'LOCKED_L', expected: 1 },
          { at_gt: 16, type: 'output_equals', port: 'LOCKED_R', expected: 1 },
          { type: 'no_burnout' },
        ],
      },
      {
        name: 'door_retracts_open',
        total_ticks: 36,
        actions: [
          { gt: 0, type: 'set_input', port: 'DOOR', value: 1 },
          { gt: 14, type: 'set_input', port: 'DOOR', value: 0 },
        ],
        assertions: [
          { at_gt: 32, type: 'output_equals', port: 'LOCKED_L', expected: 0 },
          { at_gt: 32, type: 'output_equals', port: 'LOCKED_R', expected: 0 },
          { type: 'no_burnout' },
        ],
      },
    ];
  } else if (cname === 'impulsesv_item_sorter') {
    trials = [
      {
        name: 'diamonds_sorted_to_barrel',
        total_ticks: 80,
        actions: [{ gt: 2, type: 'spawn_item', pos: [1.5, 4.2, 0.5], item: 'diamond', count: 4 }],
        assertions: [
          { at_gt: 80, type: 'container_has_item', pos: [0, 2, 0], item: 'diamond', min_count: 3 },
          { at_gt: 80, type: 'container_total', pos: [1, 3, 0], min_count: 45, max_count: 45 },
          { type: 'no_item_loss' },
        ],
      },
      {
        name: 'cobblestone_rejected',
        total_ticks: 40,
        actions: [{ gt: 2, type: 'spawn_item', pos: [1.5, 4.2, 0.5], item: 'cobblestone', count: 5 }],
        assertions: [
          { at_gt: 40, type: 'container_total', pos: [0, 2, 0], min_count: 0, max_count: 0 },
        ],
      },
    ];
  } else if (cname === 'shulker_loader_slice') {
    trials = [
      {
        name: 'final_item_breaks_and_catches_shulker',
        total_ticks: 40,
        actions: [{ gt: 2, type: 'insert_item', pos: [2, 2, 0], item: 'diamond', count: 1 }],
        assertions: [
          { at_gt: 40, type: 'container_has_item', pos: [2, 0, 0], item: 'shulker_box', min_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'auto_wool_farm') {
    trials = [
      {
        name: 'sheep_sheared_and_wool_collected',
        total_ticks: 95,
        actions: [],
        assertions: [
          { at_gt: 95, type: 'container_has_item', pos: [0, 1, 1], item: 'white_wool', min_count: 2 },
          { at_gt: 95, type: 'entity_count', kind: 'sheep', min_count: 1, max_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'minecart_unloader_station') {
    trials = [
      {
        name: 'cart_unloads_all_iron_and_relaunches',
        total_ticks: 120,
        actions: [],
        assertions: [
          { at_gt: 120, type: 'container_has_item', pos: [0, 1, 1], item: 'iron_ingot', min_count: 6 },
          { at_gt: 120, type: 'entity_count', kind: 'chest_minecart', min_count: 1, max_count: 1 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'iron_golem_farm_killchamber') {
    trials = [
      {
        name: 'lava_blade_kills_golem_saves_loot',
        total_ticks: 380,
        actions: [],
        assertions: [
          { at_gt: 380, type: 'container_has_item', pos: [0, 1, 1], item: 'iron_ingot', min_count: 4 },
          { at_gt: 380, type: 'container_has_item', pos: [0, 1, 1], item: 'poppy', min_count: 1 },
          { at_gt: 380, type: 'entity_count', kind: 'iron_golem', min_count: 0, max_count: 0 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'bonemeal_bamboo_farm') {
    trials = [
      {
        name: 'bonemeal_grows_harvests_and_collects',
        total_ticks: 95,
        actions: [
          { gt: 1, type: 'set_input', port: 'BONEMEAL', value: 1 },
          { gt: 12, type: 'set_input', port: 'BONEMEAL', value: 0 },
        ],
        assertions: [
          { at_gt: 95, type: 'container_has_item', pos: [0, 1, 1], item: 'bamboo', min_count: 2 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (cname === 'dropper_item_elevator') {
    trials = [
      {
        name: 'bubble_elevator_delivers_all_8_diamonds',
        total_ticks: 220,
        actions: [],
        assertions: [
          { at_gt: 220, type: 'container_has_item', pos: [6, 4, 1], item: 'diamond', min_count: 8 },
          { type: 'no_item_loss' },
          { type: 'no_water_flood' },
        ],
      },
    ];
  } else if (cname === 'auto_crafter_iron_blocks') {
    trials = [
      {
        name: 'crafter_compacts_27_ingots_to_3_blocks',
        total_ticks: 280,
        actions: [],
        assertions: [
          { at_gt: 280, type: 'container_has_item', pos: [2, 1, 0], item: 'iron_block', min_count: 3 },
          { type: 'no_item_loss' },
        ],
      },
    ];
  } else if (inputs.length >= 2 && outputs.length >= 1) {
    const in0 = inputs[0].name;
    const in1 = inputs[1].name;
    const out0 = outputs[0].name;
    const knownGate = cname.includes('xor') || cname === 'and_gate' || cname === 'or_gate' || cname === 'half_adder' || cname === 'cpu_pipeline_32';
    for (const [a, b] of [[0, 0], [1, 0], [0, 1], [1, 1]]) {
      const assertions = [{ type: 'no_burnout' }, { type: 'no_water_flood' }];
      if (knownGate) {
        const exp = cname.includes('xor') || cname === 'half_adder' ? (a ^ b)
          : (cname === 'and_gate' ? (a & b) : (a | b));
        assertions.unshift({ at_gt: 40, type: 'output_equals', port: out0, expected: exp });
      }
      trials.push({
        name: `vec_${in0}${a}_${in1}${b}`,
        total_ticks: 40,
        actions: [
          { gt: 0, type: 'set_input', port: in0, value: a },
          { gt: 0, type: 'set_input', port: in1, value: b },
        ],
        assertions,
      });
    }
  } else if (inputs.length === 1) {
    const in0 = inputs[0].name;
    const baseAsserts = [{ type: 'no_burnout' }, { type: 'no_water_flood' }];
    if (hasStorage) baseAsserts.push({ type: 'no_item_loss' });
    trials = [
      { name: `input_${in0}_off`, total_ticks: 30, actions: [{ gt: 0, type: 'set_input', port: in0, value: 0 }], assertions: [...baseAsserts] },
      { name: `input_${in0}_on`, total_ticks: 30, actions: [{ gt: 0, type: 'set_input', port: in0, value: 1 }], assertions: [...baseAsserts] },
    ];
  } else {
    const baseAsserts = [{ type: 'no_burnout' }, { type: 'no_water_flood' }];
    if (hasStorage) baseAsserts.push({ type: 'no_item_loss' });
    trials = [
      {
        name: 'stability_check',
        total_ticks: 40,
        actions: [],
        assertions: baseAsserts,
      },
    ];
  }
  state.visualTrials = trials;
  syncTrialJson();
  renderVisualTrialBlocks();
}

function syncTrialJson() {
  $('trialJsonEditor').value = JSON.stringify(state.visualTrials, null, 2);
}

function parseTrialJson() {
  const trials = JSON.parse($('trialJsonEditor').value);
  if (!Array.isArray(trials)) throw new Error('expected an array of trials');
  return trials;
}

/** Editable rows for the first trial; the rest of the suite is edited as JSON. */
function renderVisualTrialBlocks() {
  if (!state.visualTrials.length) {
    state.visualTrials.push({ name: 'trial_1', total_ticks: 40, actions: [], assertions: [] });
  }
  const trial = state.visualTrials[0];
  trial.actions ||= [];
  trial.assertions ||= [];

  const field = (act, key, type, fallback, cls) => {
    const inp = h('input', { type, value: act[key] ?? fallback, class: cls, 'aria-label': key });
    inp.onchange = () => {
      act[key] = type === 'number' ? Number(inp.value) : inp.value;
      syncTrialJson();
    };
    return inp;
  };
  const removeBtn = (list, idx) => h('button', {
    class: 'remove',
    'aria-label': 'Remove row',
    title: 'Remove',
    onclick: () => {
      list.splice(idx, 1);
      syncTrialJson();
      renderVisualTrialBlocks();
    },
  }, icon('x'));

  const actionRow = (act, idx) => {
    let args = [];
    if (act.type === 'set_input') {
      args = [field(act, 'port', 'text', 'A'), '=', field(act, 'value', 'number', 0)];
    } else if (act.type === 'spawn_item' || act.type === 'insert_item') {
      args = [field(act, 'item', 'text', 'diamond', 'wide'), 'x', field(act, 'count', 'number', 1)];
    }
    return h('div', { class: 'vblock' },
      h('span', { class: 'tag' }, 'GT'), field(act, 'gt', 'number', 0),
      h('span', { class: 'what', title: act.type }, act.type), args, removeBtn(trial.actions, idx));
  };

  const assertRow = (as, idx) => {
    let detail = '';
    if (as.port !== undefined) detail = `${as.port} == ${as.expected}`;
    else if (as.item !== undefined) detail = `${as.item} >= ${as.min_count}`;
    if (detail && as.at_gt !== undefined) detail += ` @${as.at_gt}`;
    const text = detail ? `${as.type} ${detail}` : as.type;
    return h('div', { class: 'vblock' },
      h('span', { class: 'tag' }, 'assert'), h('span', { class: 'what', title: text }, text), removeBtn(trial.assertions, idx));
  };

  const count = state.visualTrials.length;
  $('visualBlocksList').replaceChildren(
    hint(count > 1 ? `Editing ${trial.name}, 1 of ${count}. Use Code to edit the rest.` : `Editing ${trial.name}.`),
    ...trial.actions.map(actionRow),
    ...trial.assertions.map(assertRow),
  );
}

function setTrialMode(mode) {
  if (mode === state.trialMode) return;
  if (mode === 'blocks') {
    try {
      state.visualTrials = parseTrialJson();
    } catch (err) {
      toast(`Fix the trial JSON first: ${err.message}`, 4000);
      return;
    }
    renderVisualTrialBlocks();
  } else {
    syncTrialJson();
  }
  state.trialMode = mode;
  $('btnTrialModeBlocks').setAttribute('aria-pressed', String(mode === 'blocks'));
  $('btnTrialModeCode').setAttribute('aria-pressed', String(mode === 'code'));
  $('trialBlocksPane').hidden = mode !== 'blocks';
  $('trialCodePane').hidden = mode !== 'code';
}

async function runParallelTrialsUI() {
  if (!state.circuit) return;
  let baseTrials;
  try {
    baseTrials = state.trialMode === 'code' ? parseTrialJson() : state.visualTrials;
  } catch (err) {
    toast(`Invalid trial JSON: ${err.message}`, 4000);
    return;
  }
  const reps = Math.max(1, Math.min(64, Number($('trialReplicas').value || 1)));
  const suite = [];
  for (let r = 0; r < reps; r++) {
    for (const tr of baseTrials) {
      suite.push({
        ...tr,
        name: reps > 1 ? `${tr.name}_r${r + 1}` : tr.name,
        seed: (tr.seed || 0) + r,
      });
    }
  }

  const circuit = state.circuit;
  await withBusy('btnRunTrials', `Running ${plural(suite.length, 'trial')}`, async () => {
    const rep = await state.engine.runTrialsParallel(circuit, suite, state.version);
    const total = rep.total ?? rep.outcomes?.length ?? 0;
    const passed = rep.passed ?? 0;
    $('trialStats').textContent = `${passed}/${total} passed, ${(rep.elapsed_ms || 0).toFixed(1)} ms, ${rep.threads_used || 1}T`;
    $('trialStats').dataset.tone = rep.failed === 0 ? 'pass' : 'fail';
    const qt = $('btnQuickTest');
    if (qt) {
      qt.dataset.tone = rep.failed === 0 ? 'pass' : 'fail';
      $('quickTestLabel').textContent = rep.failed === 0 ? `Tests ${passed}/${total}` : `Failed ${rep.failed}/${total}`;
    }
    $('trialResultsList').replaceChildren(...(rep.outcomes || []).map((o, idx) => {
      const failed = o.fail_gt !== null && o.fail_gt !== undefined;
      const jumpGt = failed ? o.fail_gt : (suite[idx]?.total_ticks || 40);
      return h('button', {
        class: `list-item ${o.passed ? 'pass' : 'fail'}`,
        title: `Open this trial at GT ${jumpGt}`,
        onclick: guard(() => {
          openCircuit(circuit, { resetCamera: false, actions: suite[idx]?.actions || [] });
          seekTimeline(jumpGt);
          toast(`${o.name} at GT ${jumpGt}. Use Trace on a block to see why it changed.`);
        }),
      },
      icon(o.passed ? 'check' : 'x'),
      h('span', { class: 'main' }, o.name, h('span', { class: 'sub' }, o.detail)),
      h('span', { class: 'aside' }, failed ? `GT ${o.fail_gt}` : (o.passed ? 'PASS' : 'FAIL')));
    }));
  });
}

// --- Verification, 8-Version Diff, Hill-Climb & Headed Minecraft Bridge ---
function showVerdict(ok, title, ...lines) {
  $('verifyOutput').replaceChildren(
    h('span', { class: 'status', 'data-tone': ok ? 'pass' : 'fail' }, title),
    `\n${lines.filter(Boolean).join('\n')}`,
  );
}

function runFormalCheck(kind) {
  if (!state.circuit) return;
  const spec = $('specInput').value.trim();
  const { circuit, version } = state;
  try {
    if (kind === 'tt') {
      const r = state.engine.call('verify_truth_table', { circuit, version, spec });
      showVerdict(r.verified, `Truth table: ${r.verified ? 'VERIFIED' : 'FAILED'}`,
        `Rules          ${version}`,
        `Vectors        ${r.passed}/${r.total} passed`,
        `Worst latency  ${r.worst_latency_gt} GT`,
        `DRC errors     ${r.drc.error_count}`);
    } else if (kind === 'sat') {
      const r = state.engine.call('verify_symbolic_sat', { circuit, spec });
      showVerdict(r.verified, `SAT proof: ${r.verified ? 'EQUIVALENT (UNSAT)' : r.status}`,
        `CNF variables  ${r.cnf_vars}`,
        `Clauses        ${r.cnf_clauses}`,
        `Gates          ${r.gate_count}`,
        r.notes);
    } else if (kind === 'hazards') {
      const r = state.engine.call('verify_hazards', { circuit });
      showVerdict(r.glitch_free, `Hazards: ${r.glitch_free ? 'GLITCH-FREE' : `${r.hazard_count} FOUND`}`,
        `Transitions    ${r.transitions_tested} tested`);
    } else if (kind === 'tile') {
      const r = state.engine.call('verify_tileable', { circuit, stride: [0, 0, 1] });
      showVerdict(r.tileable, `1-wide tiling: ${r.tileable ? 'TILEABLE' : 'NOT TILEABLE'}`,
        `Collisions     ${r.collision_count}`,
        `Crosstalk      ${r.crosstalk_count}`);
    } else if (kind === 'cross') {
      const r = state.engine.call('verify_cross_version', { circuit, spec });
      const entries = r.entries || [];
      showVerdict(r.all_verified, `Versions: ${entries.filter((e) => e.verified).length}/${entries.length} PASS`,
        ...entries.map((e) => `${e.verified ? 'PASS' : 'FAIL'}  ${e.version.padEnd(14)} ${e.reason}`));
      // Outline the block types whose behaviour differs between versions if any version diverges
      const sensitive = r.all_verified ? [] : (circuit.blocks || [])
        .filter((b) => ['piston', 'sticky_piston', 'glass', 'honey', 'copper_bulb', 'comparator', 'observer', 'container'].includes(b.type))
        .map((b) => b.pos);
      state.renderer.setDiffHighlights(sensitive);
      if (sensitive.length) toast(`Outlined ${plural(sensitive.length, 'version-sensitive block')}`);
    }
  } catch (err) {
    $('verifyOutput').textContent = `Error: ${err.message}`;
  }
}

async function runHillClimbUI() {
  if (!state.circuit) return;
  await withBusy('btnHillClimb', 'Compacting', () => {
    try {
      const original = structuredClone(state.circuit);
      const t0 = performance.now();
      const res = state.engine.call('hill_climb', {
        circuit: state.circuit,
        spec: $('specInput').value.trim(),
        objective: $('climbObjective').value,
        strategy: 'hybrid',
        steps: Number($('climbSteps').value || 600),
        restarts: 1,
        seed: 42,
      });
      const dt = performance.now() - t0;
      const im = res.initial_metrics, bm = res.best_metrics;
      $('climbSummary').replaceChildren(h('dl', { class: 'kv' },
        kvRow('Volume', `${im.volume} → ${bm.volume}`),
        kvRow('Latency', `${im.worst_latency_gt} → ${bm.worst_latency_gt} GT`),
        kvRow('Blocks', `${im.block_count} → ${bm.block_count}`),
        kvRow('Search', `${res.evaluations} evals, ${dt.toFixed(0)} ms`)));
      state.originalCircuit = original;
      state.optimizedCircuit = res.best_circuit;
      showBeforeAfter(false);
    } catch (err) {
      $('climbSummary').replaceChildren(hint(`Error: ${err.message}`));
    }
  });
}

function showBeforeAfter(before) {
  state.showingBefore = before;
  $('btnToggleBeforeAfter').hidden = false;
  $('btnToggleBeforeAfter').textContent = before ? 'Show after' : 'Show before';
  openCircuit(before ? state.originalCircuit : state.optimizedCircuit, { resetCamera: true });
}

const BRIDGE_HINT = 'Start with "python cli.py studio" to use the Minecraft bridge.';

async function checkMcStatus() {
  if (!state.engine.nativeBridge) {
    setStatus('mcStatusBadge', 'Bridge off', 'warn');
    toast(BRIDGE_HINT);
    return;
  }
  const r = await fetch('/api/mc/status');
  const j = await r.json();
  if (j.server_online && j.headed_players?.length) setStatus('mcStatusBadge', j.headed_players[0], 'pass');
  else if (j.server_online) setStatus('mcStatusBadge', 'No player online', 'warn');
  else setStatus('mcStatusBadge', 'Offline', 'fail');
}

async function postBridge(path, body) {
  const r = await fetch(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  return r.json();
}

async function deployToMc() {
  if (!state.engine.nativeBridge) return toast(BRIDGE_HINT);
  const j = await postBridge('/api/mc/deploy', { circuit: state.circuit });
  if (!j.ok) return toast(`Paste failed: ${j.error}`, 4000);
  toast(`Pasted ${plural(j.blocks, 'block')} at ${fmtPos(j.origin)}`);
}

async function verifyInHeadedMc() {
  if (!state.engine.nativeBridge) return toast(BRIDGE_HINT);
  await withBusy('btnMcVerify', 'Verifying', async () => {
    const j = await postBridge('/api/mc/verify', { circuit: state.circuit, spec: $('specInput').value.trim() });
    if (!j.ok) {
      showVerdict(false, 'Minecraft 1.21.4: ERROR', j.error);
      toast(`Live check failed: ${j.error}`, 4000);
      return;
    }
    const ok = !!j.result.all_match;
    showVerdict(ok, `Minecraft 1.21.4: ${ok ? 'MATCH' : 'MISMATCH'}`, JSON.stringify(j.result, null, 2));
    toast(ok ? 'Minecraft matches the simulator' : 'Minecraft does not match the simulator');
  });
}

// --- File Quick-Drop, Merge, Resource Pack & Export ---
async function importPackFile(file) {
  try {
    const buf = await file.arrayBuffer();
    const res = await loadResourcePackZip(buf, file.name);
    toast(`Loaded ${res.loaded.toLocaleString()} Minecraft textures from ${file.name}`);
  } catch (err) {
    console.error(err);
    toast(`Texture pack error: ${err.message}`, 4500);
  }
}

async function importSchematicFile(file, { merge = false } = {}) {
  try {
    const lower = file.name.toLowerCase();
    if (lower.endsWith('.zip') || lower.endsWith('.jar')) {
      await importPackFile(file);
      return;
    }
    const buf = await file.arrayBuffer();
    const parsed = await parseAnySchematicFile(file.name, buf);
    const circuit = merge && state.circuit
      ? mergeCircuits({ ...state.circuit, blocks: state.tlState?.blocks || state.circuit.blocks, inventories: state.tlState?.inventories || state.circuit.inventories }, parsed)
      : parsed;
    openFresh(circuit);

    // Show the import in the template selector, so any template can be picked again afterwards
    const sel = $('templateSelect');
    sel.querySelector('option[value=""]')?.remove();
    sel.prepend(h('option', { value: '', hidden: true }, circuit.name));
    sel.value = '';
    const verb = merge ? 'Merged' : 'Dropped';
    toast(`${verb} ${file.name} (${plural(circuit.blocks.length, 'block')}) — ready to Simulate or Run tests`, 3800);
  } catch (err) {
    console.error(err);
    toast(`Import failed: ${err.message}`, 4000);
  }
}

async function exportCurrentCircuit(fmt) {
  if (!state.circuit || !fmt) return;
  const liveCircuit = {
    ...state.circuit,
    blocks: state.tlState?.blocks || state.circuit.blocks,
    inventories: state.tlState?.inventories || state.circuit.inventories,
  };
  const filename = `${fileBase(liveCircuit.name)}.${fmt}`;
  if (fmt === 'litematic') {
    downloadBlob(new Blob([await exportLitematicBytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'schem') {
    downloadBlob(new Blob([await exportSchemBytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'nbt') {
    downloadBlob(new Blob([await exportStructureNbtBytes(liveCircuit)], { type: 'application/octet-stream' }), filename);
  } else if (fmt === 'mcfunction') {
    downloadBlob(new Blob([exportMcfunctionText(liveCircuit)], { type: 'text/plain' }), filename);
  } else if (fmt === 'json') {
    downloadBlob(new Blob([JSON.stringify(liveCircuit, null, 2)], { type: 'application/json' }), filename);
  }
  toast(`Exported ${filename}`);
}

// --- UI Event Wiring & Bootstrap ---
function selectTab(btn) {
  for (const b of document.querySelectorAll('.tab-btn')) {
    const active = b === btn;
    b.setAttribute('aria-selected', String(active));
    b.tabIndex = active ? 0 : -1;
    $(`tab-${b.dataset.tab}`).hidden = !active;
  }
  if (btn?.dataset?.tab === 'code') refreshDecompileNow();
}

function setPanelVisible(visible) {
  $('appShell').classList.toggle('panel-hidden', !visible);
  $('btnTogglePanel').setAttribute('aria-pressed', String(visible));
  state.renderer?.resize();
}

function wireTopbar() {
  for (const btn of document.querySelectorAll('.tool-btn')) btn.onclick = () => setTool(btn.dataset.tool);
  const envButtons = document.querySelectorAll('.env-btn');
  for (const btn of envButtons) {
    btn.onclick = () => {
      state.renderer?.setEnvironment(btn.dataset.env);
      setPressed(envButtons, (b) => b === btn);
    };
  }
  $('btnTogglePanel').onclick = () => setPanelVisible($('appShell').classList.contains('panel-hidden'));

  $('templateSelect').onchange = guard(() => {
    const val = $('templateSelect').value;
    if (!val) return;
    if (val === '__blank__') {
      const floor = [];
      for (let x = 0; x < 7; x++) for (let z = 0; z < 7; z++) floor.push({ pos: [x, 0, z], type: 'smooth_stone' });
      openFresh({ name: 'custom_circuit', blocks: floor, inputs: [], outputs: [] });
      setTool('place');
      toast('Blank 7×7 redstone platform ready. Press 1–9 to build, R to rotate.');
      return;
    }
    openFresh(state.engine.call('get_template', { name: val }));
  });
  $('versionSelect').onchange = guard(() => {
    state.version = $('versionSelect').value;
    if (state.circuit) openCircuit(state.circuit, { resetCamera: false });
    toast(`Using ${VERSION_LABELS[state.version] || state.version} rules`);
  });

  $('importMenu').addEventListener('beforetoggle', (e) => {
    if (e.newState !== 'open') return;
    const r = $('btnOpenFile').getBoundingClientRect();
    $('importMenu').style.top = `${r.bottom + 6}px`;
    $('importMenu').style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - 236))}px`;
  });
  for (const btn of $('importMenu').querySelectorAll('button')) {
    btn.onclick = () => {
      $('importMenu').hidePopover();
      if (btn.dataset.import === 'open') $('fileInput').click();
      else if (btn.dataset.import === 'merge') $('mergeFileInput').click();
      else if (btn.dataset.import === 'pack') $('packFileInput').click();
    };
  }
  $('fileInput').onchange = guard(async (e) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (file) await importSchematicFile(file, { merge: false });
  });
  $('mergeFileInput').onchange = guard(async (e) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (file) await importSchematicFile(file, { merge: true });
  });
  $('packFileInput').onchange = guard(async (e) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (file) await importPackFile(file);
  });
  $('exportMenu').addEventListener('beforetoggle', (e) => {
    if (e.newState !== 'open') return;
    const r = $('btnExport').getBoundingClientRect();
    $('exportMenu').style.top = `${r.bottom + 6}px`;
    $('exportMenu').style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - 216))}px`;
  });
  for (const btn of $('exportMenu').querySelectorAll('button')) {
    btn.onclick = guard(async () => {
      $('exportMenu').hidePopover();
      await exportCurrentCircuit(btn.dataset.export);
    });
  }
}

function wireViewport() {
  renderHotbar();

  // Quick-Drop + Instant Sim/Test HUD actions
  $('btnQuickDrop').onclick = () => $('fileInput').click();
  $('btnQuickSim').onclick = guard(togglePlayback);
  $('btnQuickTest').onclick = guard(async () => {
    setPanelVisible(true);
    selectTab($('tabbtn-trials'));
    await runParallelTrialsUI();
  });
  $('btnQuickCode').onclick = guard(() => {
    setPanelVisible(true);
    selectTab($('tabbtn-code'));
    refreshDecompileNow();
  });

  // 1,087-Block Searchable Creative Browser
  $('blockMenu').addEventListener('beforetoggle', (e) => {
    if (e.newState !== 'open') return;
    const r = $('btnMoreBlocks').getBoundingClientRect();
    const w = Math.min(512, window.innerWidth - 24);
    $('blockMenu').style.bottom = `${window.innerHeight - r.top + 8}px`;
    $('blockMenu').style.left = `${Math.max(12, Math.min(r.right - w, window.innerWidth - w - 12))}px`;
    renderBlockBrowser(true);
    setTimeout(() => $('blockSearchInput')?.focus(), 20);
  });
  $('blockSearchInput').oninput = (e) => {
    state.browserQuery = e.target.value || '';
    renderBlockBrowser(true);
  };
  for (const btn of $('blockCatTabs').querySelectorAll('button')) {
    btn.onclick = () => {
      state.browserCat = btn.dataset.cat;
      for (const b of $('blockCatTabs').querySelectorAll('button')) {
        b.setAttribute('aria-selected', String(b === btn));
      }
      renderBlockBrowser(true);
    };
  }
  $('blockBrowserGrid').addEventListener('scroll', (e) => {
    const g = e.currentTarget;
    if (g.scrollTop + g.clientHeight >= g.scrollHeight - 90) appendBrowserPage();
  });
  $('btnLoadPackFromBrowser').onclick = () => {
    $('blockMenu').hidePopover();
    $('packFileInput').click();
  };

  $('btnRotateBlock').onclick = () => rotatePlaceFacing();
  buildCompass();

  // Files (builds OR Minecraft resource packs .zip/.jar) can be quick-dropped anywhere in the window
  const overlay = $('dropOverlay');
  const hasFiles = (e) => !!e.dataTransfer?.types.includes('Files');
  window.addEventListener('dragover', (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    $('dropTitle').textContent = e.shiftKey ? 'Drop to merge into current world' : 'Drop build to open & test';
    overlay.classList.add('visible');
  });
  window.addEventListener('dragleave', (e) => { if (!e.relatedTarget) overlay.classList.remove('visible'); });
  const importDropped = guard(importSchematicFile);
  window.addEventListener('drop', (e) => {
    overlay.classList.remove('visible');
    if (!hasFiles(e)) return;
    e.preventDefault();
    const files = Array.from(e.dataTransfer.files || []);
    if (!files.length) return;
    if (files.length === 1) {
      importDropped(files[0], { merge: e.shiftKey });
    } else {
      // Multi-file drop: open first build, merge additional builds (and load any .zip/.jar pack!)
      (async () => {
        let openedFirst = false;
        for (const f of files) {
          const isPack = /\.(zip|jar)$/i.test(f.name);
          await importDropped(f, { merge: !isPack && (e.shiftKey || openedFirst) });
          if (!isPack) openedFirst = true;
        }
      })();
    }
  });
}

function wireTimeline() {
  $('btnReset').onclick = guard(() => { stopPlayback(); seekTimeline(0); });
  $('btnStepBack').onclick = guard(() => stepBy(-1));
  $('btnStepFwd').onclick = guard(() => stepBy(1));
  $('btnStep10').onclick = guard(() => stepBy(10));
  $('btnPlay').onclick = guard(togglePlayback);
  $('tlScrubber').oninput = guard((e) => { stopPlayback(); seekTimeline(Number(e.target.value)); });
  $('branchSelect').onchange = guard((e) => {
    stopPlayback();
    state.tlState = state.engine.call('timeline_switch_branch', {
      timeline_id: state.timelineId,
      branch_id: Number(e.target.value),
    });
    ruler.reset();
    renderTimelineState(false);
  });
  $('btnClearCausal').onclick = guard(() => showCausalEdges([]));
  $('subtickStrip').addEventListener('wheel', (e) => {
    if (!e.deltaY || e.shiftKey) return;
    e.preventDefault();
    $('subtickStrip').scrollLeft += e.deltaY;
  }, { passive: false });
  ruler.wire();
}

function wireInspector() {
  const tabs = [...document.querySelectorAll('.tab-btn')];
  tabs.forEach((btn, i) => {
    btn.onclick = () => selectTab(btn);
    btn.onkeydown = (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!step) return;
      const next = tabs[(i + step + tabs.length) % tabs.length];
      selectTab(next);
      next.focus();
    };
  });

  $('btnTraceSelected').onclick = guard(() => {
    if (!state.selectedPos) return toast('Select a block first.');
    traceCausalAt(state.selectedPos);
  });
  $('btnInsertItem').onclick = guard(() => {
    if (!state.selectedPos) return toast('Select a container first.');
    const item = $('insertItemType').value;
    const count = Number($('insertItemCount').value || 1);
    applyTimelineAction({ type: 'insert_item', pos: state.selectedPos, item, count });
    toast(`Inserted ${count} ${item} at ${fmtPos(state.selectedPos)}`);
  });
  $('btnDropItem').onclick = guard(() => {
    const rawVal = $('dropItemType').value;
    const blocks = state.tlState?.blocks || [];
    if (rawVal.startsWith('entity:')) {
      const et = rawVal.slice('entity:'.length);
      const isCart = et.includes('minecart');
      const rails = blocks.filter((b) => b.type === 'rail');
      const targetPos = state.selectedPos || (isCart && rails[0]?.pos) || blocks[0]?.pos || [1, 1, 1];
      const spawnPos = isCart && rails.some((r) => samePos(r.pos, targetPos))
        ? [targetPos[0] + 0.5, targetPos[1] + 0.0625, targetPos[2] + 0.5]
        : [targetPos[0] + 0.5, targetPos[1] + 1.05, targetPos[2] + 0.5];
      const entObj = { type: et, pos: spawnPos, vel: [0, 0, 0] };
      if (et === 'chest_minecart') {
        entObj.items = [{ item: 'iron_ingot', count: 8 }];
      }
      applyTimelineAction({ type: 'spawn_entity', entity: entObj });
      toast(`Spawned ${et.replace(/_/g, ' ')} at ${fmtPos(targetPos)}`);
      return;
    }
    const hoppers = blocks.filter((b) => b.type === 'hopper');
    hoppers.sort((a, b) => b.pos[1] - a.pos[1]);
    const targetPos = state.selectedPos || hoppers[0]?.pos || [1, 3, 0];
    const item = rawVal;
    const count = Number($('dropItemCount').value || 1);
    applyTimelineAction({
      type: 'spawn_item',
      pos: [targetPos[0] + 0.5, targetPos[1] + 1.25, targetPos[2] + 0.5],
      item,
      count,
    });
    toast(`Dropped ${count} ${item} above ${fmtPos(targetPos)}`);
  });

  // Build-to-Code controls
  const codeLangBtns = $('codeLangGroup').querySelectorAll('button');
  for (const btn of codeLangBtns) {
    btn.onclick = () => {
      state.codeLang = btn.dataset.lang;
      setPressed(codeLangBtns, (b) => b === btn);
      renderCodeView();
    };
  }
  $('btnCopyCode').onclick = async () => {
    const src = state.decompileReport?.code?.[state.codeLang] || '';
    if (!src) return;
    try {
      await navigator.clipboard.writeText(src);
      toast(`Copied ${state.codeLang} code to clipboard`);
    } catch {
      toast('Clipboard unavailable — select and copy directly from the code box.');
    }
  };
  $('btnDownloadCode').onclick = () => {
    const src = state.decompileReport?.code?.[state.codeLang] || '';
    if (!src) return;
    const ext = CODE_EXTENSIONS[state.codeLang] || 'txt';
    const filename = `${fileBase(state.circuit?.name)}.${ext}`;
    downloadBlob(new Blob([src], { type: 'text/plain;charset=utf-8' }), filename);
    toast(`Saved ${filename}`);
  };

  // JIT
  $('btnJitCompile').onclick = guard(() => withBusy('btnJitCompile', 'Compiling', compileAndBenchJit));
  for (const [id, ticks] of Object.entries(JIT_STEP_BUTTONS)) $(id).onclick = guard(() => jitBurstStep(ticks));

  // Trials
  $('btnTrialModeBlocks').onclick = () => setTrialMode('blocks');
  $('btnTrialModeCode').onclick = () => setTrialMode('code');
  $('btnPresetTrials').onclick = guard(generatePresetTrials);
  $('btnAddActionBlock').onclick = guard(() => {
    const port = state.circuit?.inputs?.[0]?.name || 'A';
    state.visualTrials[0].actions.push({ gt: 0, type: 'set_input', port, value: 1 });
    syncTrialJson();
    renderVisualTrialBlocks();
  });
  $('btnAddAssertBlock').onclick = guard(() => {
    const port = state.circuit?.outputs?.[0]?.name || 'Y';
    state.visualTrials[0].assertions.push({ at_gt: 40, type: 'output_equals', port, expected: 1 });
    syncTrialJson();
    renderVisualTrialBlocks();
  });
  $('btnRunTrials').onclick = guard(runParallelTrialsUI);

  // Verify, compactor and headed Minecraft
  $('btnVerifyTT').onclick = guard(() => runFormalCheck('tt'));
  $('btnVerifySat').onclick = guard(() => runFormalCheck('sat'));
  $('btnVerifyHazards').onclick = guard(() => runFormalCheck('hazards'));
  $('btnVerifyTile').onclick = guard(() => runFormalCheck('tile'));
  $('btnCrossVersion').onclick = guard(() => runFormalCheck('cross'));
  $('btnHillClimb').onclick = guard(runHillClimbUI);
  $('btnToggleBeforeAfter').onclick = guard(() => showBeforeAfter(!state.showingBefore));
  $('btnMcStatus').onclick = guard(checkMcStatus);
  $('btnMcDeploy').onclick = guard(deployToMc);
  $('btnMcVerify').onclick = guard(verifyInHeadedMc);
}

function wireCamera() {
  const syncXray = () => {
    const minY = Number($('cutMinY').value);
    const maxY = Number($('cutMaxY').value);
    const isAllMin = minY === Number($('cutMinY').min);
    const isAllMax = maxY === Number($('cutMaxY').max);
    const opacity = (id) => {
      const pct = Number($(id).value);
      $(`${id}Val`).textContent = `${pct}%`;
      return pct / 100;
    };
    $('cutMinYVal').textContent = minY;
    $('cutMaxYVal').textContent = isAllMax ? 'All' : maxY;
    state.renderer?.setXray({
      minY: isAllMin ? -Infinity : minY,
      maxY: isAllMax ? Infinity : maxY,
      solidOpacity: opacity('opSolid'),
      containerOpacity: opacity('opContainer'),
      redstoneOpacity: opacity('opRedstone'),
      showSignalLabels: $('chkSignalLabels').checked,
    });
  };
  for (const id of ['cutMinY', 'cutMaxY', 'opSolid', 'opContainer', 'opRedstone', 'chkSignalLabels']) {
    $(id).oninput = syncXray;
    $(id).onchange = syncXray;
  }
  $('btnResetXray').onclick = () => {
    $('cutMinY').value = $('cutMinY').min;
    $('cutMaxY').value = $('cutMaxY').max;
    for (const id of ['opSolid', 'opContainer', 'opRedstone']) $(id).value = 100;
    $('chkSignalLabels').checked = false;
    syncXray();
  };

  const renderKfList = () => {
    const kfs = state.renderer?.keyframes || [];
    $('kfCount').textContent = plural(kfs.length, 'keyframe');
    $('kfList').replaceChildren(...(kfs.length
      ? kfs.map((k, i) => h('div', { class: 'list-item' },
        h('span', { class: 'gt' }, `Key ${i + 1}`),
        h('span', { class: 'main' }, [k.pos.x, k.pos.y, k.pos.z].map((v) => v.toFixed(1)).join(', '))))
      : [hint('Move the camera and add keyframes, or use Orbit for a full turn.')]));
  };
  $('btnAddKeyframe').onclick = guard(() => { state.renderer.addKeyframe(); renderKfList(); });
  $('btnOrbitPreset').onclick = guard(() => { state.renderer.setOrbitPreset(); renderKfList(); });
  $('btnClearKf').onclick = guard(() => { state.renderer.clearKeyframes(); renderKfList(); });

  const duration = () => Number($('videoDuration').value || 6);
  const simStep = () => ($('chkSimDuringRec').checked ? () => stepTimeline(1) : null);
  $('btnPreviewSpline').onclick = guard(() => {
    state.renderer.playSpline(duration(), simStep());
    renderKfList(); // the renderer adds an orbit when there are fewer than two keyframes
  });
  $('btnRecordVideo').onclick = guard(() => withBusy('btnRecordVideo', 'Recording', async () => {
    try {
      const recording = state.renderer.recordWebM(duration(), simStep());
      renderKfList();
      const blob = await recording;
      const filename = `${fileBase(state.circuit?.name)}_cutaway.webm`;
      downloadBlob(blob, filename);
      toast(`Saved ${filename} (${(blob.size / 1024).toFixed(0)} KB)`);
    } catch (err) {
      toast(`Recording failed: ${err.message}`, 4000);
    }
  }));
  renderKfList();
}

/**
 * Space play/pause, arrows step 1 GT, 1-9 hotbar, Escape back to Interact.
 * Listens in the capture phase so Space never reaches the renderer's fly controls.
 */
function wireKeyboard() {
  const step = guard(stepBy);
  const togglePlay = guard(togglePlayback);
  let usedPointer = false;

  window.addEventListener('keydown', (e) => {
    usedPointer = false;
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const el = document.activeElement;
    const inField = !!el?.matches('textarea, select, input[type="text"], input[type="number"]');

    if (e.key === 'Escape') {
      if (document.querySelector(':popover-open')) return; // the browser closes it
      if (inField) el.blur();
      else setTool('interact');
      return;
    }
    if (inField) return;

    if (e.code === 'Space') {
      if (el?.matches('button, input[type="checkbox"]')) return; // keyboard focus: Space presses the control
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) togglePlay();
    } else if (e.code === 'ArrowLeft' || e.code === 'ArrowRight') {
      if (el?.matches('input[type="range"], [role="tab"]')) return; // these use the arrows themselves
      e.preventDefault();
      step(e.code === 'ArrowLeft' ? -1 : 1);
    } else if (e.code === 'KeyR' && state.tool === 'place') {
      e.preventDefault();
      rotatePlaceFacing();
    } else if (e.code === 'KeyB') {
      e.preventDefault();
      $('blockMenu').togglePopover();
    } else {
      const digit = /^(?:Digit|Numpad)([1-9])$/.exec(e.code);
      if (digit) selectSlot(Number(digit[1]) - 1);
    }
  }, true);

  // Controls used with the pointer give focus back, so the shortcuts keep working afterwards
  window.addEventListener('pointerdown', () => { usedPointer = true; }, true);
  const release = (selector) => () => {
    const el = document.activeElement;
    if (usedPointer && el?.matches(selector)) el.blur();
  };
  document.addEventListener('click', release('button, input[type="checkbox"], input[type="range"]'));
  document.addEventListener('change', release('select, input[type="range"]'));
}

function wireUI() {
  wireTopbar();
  wireViewport();
  wireTimeline();
  wireInspector();
  wireCamera();
  wireKeyboard();
  if (window.matchMedia('(max-width: 900px)').matches) setPanelVisible(false);
}

async function boot() {
  try {
    wireUI();
    state.renderer = new RedstoneRenderer3D($('viewport3d'), {
      onBlockClick: guard(onBlockClick3D),
      onFloorPlace: guard(onFloorPlace3D),
      onPickBlock: guard(onPickBlock3D),
      onCameraChange: (q) => {
        updateCompass(q);
        if (state.tool === 'place' && !state.manualFacing) updateBuildBanner();
      },
    });
    window.__rsStudio = { state, traceCausalAt };
    state.renderer.resize();

    // Load full 1,087-block Minecraft 1.21.4 catalog + auto-attach official Mojang textures when local jar is available!
    await initMinecraftAssets();
    onAssetsUpdated(() => {
      refreshVisibleIcons();
      if (state.selectedPos) updateInspector(state.selectedPos);
    });

    state.engine = await WasmEngine.load('./rsforge.wasm');
    const bridge = await state.engine.detectNativeBridge();
    $('backendBadge').hidden = true;

    // Populate Minecraft versions
    const versions = state.engine.call('list_versions');
    $('versionSelect').replaceChildren(...versions.map((v) =>
      h('option', { value: v.version, selected: v.version === state.version }, VERSION_LABELS[v.version] || v.version)));

    // Populate templates with clean readable Minecraft names (featured + Farms & Entities + Blank Canvas)
    const tpls = state.engine.call('list_templates');
    const farms = ['auto_wool_farm', 'iron_golem_farm_killchamber', 'minecart_unloader_station', 'bonemeal_bamboo_farm', 'dropper_item_elevator', 'auto_crafter_iron_blocks'];
    const featured = ['minecraft_piston_door', 'xor_gate', 'impulsesv_item_sorter', 'shulker_loader_slice', 'cpu_pipeline_32', 'xor_bulky', 'unstackable_sorter', 'copper_bulb_tff', 'sticky_piston_tff', 'tnt_cannon'];
    const farmList = farms.map((name) => tpls.find((t) => t.name === name)).filter(Boolean);
    const featuredList = featured.map((name) => tpls.find((t) => t.name === name)).filter(Boolean);
    const grouped = new Set([...farms, ...featured]);
    const otherList = tpls.filter((t) => !grouped.has(t.name)).sort((a, b) => formatTemplateName(a.name).localeCompare(formatTemplateName(b.name)));
    $('templateSelect').replaceChildren(
      h('optgroup', { label: 'Featured' }, ...featuredList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name)))),
      h('optgroup', { label: 'Farms & Entities' }, ...farmList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name)))),
      h('optgroup', { label: 'Create' }, h('option', { value: '__blank__' }, TEMPLATE_LABELS.__blank__)),
      h('optgroup', { label: 'All circuits' }, ...otherList.map((t) => h('option', { value: t.name }, formatTemplateName(t.name)))),
    );

    // Open the flagship multi-block Minecraft 2x2 Piston Gatehouse (or xor_gate fallback)
    const initialTpl = tpls.some((t) => t.name === 'minecraft_piston_door') ? 'minecraft_piston_door' : 'xor_gate';
    $('templateSelect').value = initialTpl;
    openFresh(state.engine.call('get_template', { name: initialTpl }));
    if (bridge) guard(checkMcStatus)();
  } catch (err) {
    $('backendBadge').hidden = false;
    setStatus('backendBadge', 'Engine load failed', 'fail');
    toast(`Startup error: ${err.message}`, 6000);
    console.error(err);
  }
}

boot();
