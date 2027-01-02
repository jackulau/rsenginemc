import assert from 'node:assert/strict';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { WasmEngine } from './wasm_bridge.js';
import {
  exportLitematicBytes,
  parseLitematic,
  exportSchemBytes,
  parseSchem,
  exportStructureNbtBytes,
  parseStructureNbt,
  exportMcfunctionText,
  parseMcfunctionText,
  mergeCircuits,
  toMinecraftBlockstate,
} from './nbt.js';
import * as nbt from './nbt.js';
import { contractKeys, differences, engineEntities, gameTagProblems, sampleCircuit, throughEveryFormat } from './entity_roundtrip.mjs';
import fs from 'node:fs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const wasmPath = path.join(__dirname, 'rsforge.wasm');

async function main() {
  console.log('=== RSEngineMC WebAssembly + Browser NBT Test Suite ===');
  const eng = await WasmEngine.load(wasmPath);

  // 1. Ping & Templates
  const ping = eng.call('ping');
  assert.equal(ping.engine, 'rsforge');
  assert.ok(ping.features.includes('time_travel'));
  assert.ok(ping.features.includes('subtick_stepping'));
  assert.ok(ping.features.includes('movable_block_entities'));
  assert.ok(ping.features.includes('compiled_jit'));
  assert.ok(ping.features.includes('storage_tech'));
  const tpls = eng.call('list_templates');
  assert.ok(tpls.length >= 64, `Expected >=64 templates, got ${tpls.length}`);
  const versions = eng.call('list_versions');
  assert.ok(versions.length >= 12, `Expected >=12 versions, got ${versions.length}`);
  assert.ok(ping.features.includes('farm_entities'));
  assert.ok(ping.features.includes('auto_crafter'));
  console.log(`[PASS] ping v${ping.version} | ${tpls.length} templates & ${versions.length} versions loaded in WASM`);

  // 2. Deterministic Time-Travel, Branching, Sub-Tick & Causal Backtrace
  const xor = eng.call('get_template', { name: 'xor_gate' });
  const opened = eng.call('timeline_open', { circuit: xor, keyframe_interval: 4 });
  const tid = opened.timeline_id;
  eng.call('timeline_edit_at', { timeline_id: tid, gt: 0, action: { type: 'set_input', port: 'A', value: 1 } });
  const st20 = eng.call('timeline_step', { timeline_id: tid, ticks: 20 });
  assert.equal(st20.gt, 20);
  assert.equal(st20.outputs.Y, 1, 'XOR(1,0) must settle to Y=1');

  // Scrub back to gt=0 -> edit past -> auto-forks Branch #1!
  const st0 = eng.call('timeline_seek', { timeline_id: tid, gt: 0 });
  assert.equal(st0.gt, 0);
  const edited = eng.call('timeline_edit_at', {
    timeline_id: tid,
    gt: 0,
    action: { type: 'set_input', port: 'B', value: 1 },
  });
  assert.equal(edited.branch_id, 1, 'Editing the past must fork Branch #1');
  const st20b1 = eng.call('timeline_step', { timeline_id: tid, ticks: 20 });
  assert.equal(st20b1.outputs.Y, 0, 'Branch #1 XOR(1,1) must be Y=0');

  // Switch back to Branch #0 and seek to gt=20
  const stBack = eng.call('timeline_switch_branch', { timeline_id: tid, branch_id: 0, gt: 20 });
  assert.equal(stBack.outputs.Y, 1, 'Branch #0 must still produce Y=1');

  // Causal Backtrace on Output Lamp
  const yPos = xor.outputs[0].pos;
  const trace = eng.call('timeline_causal_trace', { timeline_id: tid, gt: 20, pos: yPos, window_gt: 24 });
  assert.ok(trace.edges.length > 0, 'Causal backtrace must return causal edges');
  eng.call('timeline_close', { timeline_id: tid });
  console.log(`[PASS] Time-Travel + Git Branching + Causal Backtrace (${trace.edges.length} edges) in WASM`);

  // 2b. Delta-stepping timeline RPC (`timeline_step_delta`)
  const tlDelta = eng.call('timeline_open', { circuit: xor, keyframe_interval: 4 });
  eng.call('timeline_edit_at', { timeline_id: tlDelta.timeline_id, gt: 0, action: { type: 'set_input', port: 'A', value: 1 } });
  const dStep = eng.call('timeline_step_delta', { timeline_id: tlDelta.timeline_id, ticks: 20 });
  assert.equal(dStep.gt, 20);
  assert.equal(dStep.outputs.Y, 1);
  assert.ok(Array.isArray(dStep.changed_blocks) && Array.isArray(dStep.removed_positions));
  eng.call('timeline_close', { timeline_id: tlDelta.timeline_id });

  // 3. Compiled Redstone JIT (honest active-toggle benchmark with hrtime.bigint, zero timer clamp!)
  const pipe = eng.call('get_template', { name: 'cpu_pipeline_32' });
  const jComp = eng.call('jit_compile', { circuit: pipe });
  assert.equal(jComp.compiled, true);
  assert.ok(jComp.node_count > 10 && jComp.collapsed_dust > 20);
  const activeTicks = 500_000;
  const t0Ns = process.hrtime.bigint();
  const jAct = eng.call('jit_bench_active', { jit_id: jComp.jit_id, ticks: activeTicks });
  const elapsedSec = Math.max(1e-9, Number(process.hrtime.bigint() - t0Ns) / 1e9);
  const wasmJitTps = activeTicks / elapsedSec;
  assert.equal(jAct.ticks, activeTicks);
  const jStep = eng.call('jit_step', { jit_id: jComp.jit_id, inputs: { A: 1, B: 0 }, ticks: 200 });
  assert.equal(jStep.outputs.OR_OUT, 1);
  eng.call('jit_close', { jit_id: jComp.jit_id });
  console.log(`[PASS] WASM Active-Toggle Compiled JIT on cpu_pipeline_32: ${(wasmJitTps / 1e6).toFixed(2)}M TPS (${(elapsedSec * 1000).toFixed(2)} ms for ${activeTicks.toLocaleString()} GT, ${jComp.collapsed_dust} dust collapsed)`);

  // 4. Storage-Tech ImpulseSV Item Sorter + Automated Trials in WASM
  const sorter = eng.call('get_template', { name: 'impulsesv_item_sorter' });
  const trialRes = eng.call('run_trials', {
    circuit: sorter,
    max_threads: 1,
    trials: [
      {
        name: 'matching_diamonds_sorted',
        total_ticks: 80,
        actions: [
          { gt: 2, type: 'spawn_item', pos: [1.5, 4.2, 0.5], item: 'diamond', count: 4 },
        ],
        assertions: [
          { at_gt: 80, type: 'container_has_item', pos: [0, 2, 0], item: 'diamond', min_count: 3 },
          { at_gt: 80, type: 'container_total', pos: [1, 3, 0], min_count: 45, max_count: 45 },
          { type: 'no_item_loss' },
        ],
      },
      {
        name: 'non_matching_cobblestone_rejected',
        total_ticks: 40,
        actions: [
          { gt: 2, type: 'spawn_item', pos: [1.5, 4.2, 0.5], item: 'cobblestone', count: 5 },
        ],
        assertions: [
          { at_gt: 40, type: 'container_total', pos: [0, 2, 0], min_count: 0, max_count: 0 },
        ],
      },
    ],
  });
  assert.equal(trialRes.failed, 0, `Trials failed: ${JSON.stringify(trialRes)}`);
  console.log(`[PASS] Storage-Tech ImpulseSV Sorter + Trials (${trialRes.passed}/${trialRes.total} passed) in WASM`);

  // 5. Formal Verification (SAT) & Cross-Version & Hill-Climbing in WASM
  const sat = eng.call('verify_symbolic_sat', { circuit: xor, spec: 'Y = A ^ B' });
  assert.equal(sat.verified, true);
  const cv = eng.call('verify_cross_version', { circuit: xor, spec: 'Y = A ^ B' });
  assert.equal(cv.entries.length, 12);
  const bulky = eng.call('get_template', { name: 'xor_bulky' });
  const hc = eng.call('hill_climb', {
    circuit: bulky,
    spec: 'Y = A ^ B',
    steps: 400,
    restarts: 1,
    seed: 7,
  });
  assert.equal(hc.best_metrics.verified, true);
  assert.ok(hc.best_metrics.volume < hc.initial_metrics.volume);
  console.log(`[PASS] WASM SAT Proof + 12-Version Matrix + Hill-Climb (${hc.initial_metrics.volume} -> ${hc.best_metrics.volume} vol)`);

  // 6. Browser .litematic & .schem round-trip with inventories preserved AND live-simulated in WASM!
  const litematicBytes = await exportLitematicBytes(sorter);
  const reloadedLite = await parseLitematic(litematicBytes, 'impulsesv_roundtrip');
  assert.equal(reloadedLite.blocks.length, sorter.blocks.length, 'Litematic block count mismatch');
  assert.ok(reloadedLite.inventories && reloadedLite.inventories.length >= 1, 'Litematic must preserve TileEntity inventories');
  const liteSim = eng.call('run_trials', {
    circuit: reloadedLite,
    max_threads: 1,
    trials: [
      {
        name: 'reloaded_litematic_sorts_diamonds',
        total_ticks: 80,
        actions: [{ gt: 2, type: 'spawn_item', pos: [1.5, 4.2, 0.5], item: 'diamond', count: 4 }],
        assertions: [
          { at_gt: 80, type: 'container_has_item', pos: [0, 2, 0], item: 'diamond', min_count: 3 },
          { at_gt: 80, type: 'container_total', pos: [1, 3, 0], min_count: 45, max_count: 45 },
          { type: 'no_item_loss' },
        ],
      },
    ],
  });
  assert.equal(liteSim.failed, 0, `Reloaded .litematic simulation failed: ${JSON.stringify(liteSim)}`);

  const schemBytes = await exportSchemBytes(xor);
  const reloadedSchem = await parseSchem(schemBytes, 'xor_roundtrip');
  assert.equal(reloadedSchem.blocks.length, xor.blocks.length, 'Schem block count mismatch');
  const reloadedVerify = eng.call('verify_truth_table', { circuit: reloadedSchem, spec: 'Y = A ^ B' });
  assert.equal(reloadedVerify.verified, true, 'Reloaded .schem XOR must still verify 100%!');

  const mcf = exportMcfunctionText(xor);
  assert.ok(mcf.includes('minecraft:redstone_wire') && mcf.includes('minecraft:redstone_lamp'));
  console.log(`[PASS] Browser .litematic (${litematicBytes.length}B), .schem (${schemBytes.length}B), & .mcfunction round-trip verified!`);

  // 7. Full 1,087-Block Minecraft Catalog + Lossless Multi-Format Round-Trip + Merge + 2x2 Piston Gatehouse!
  const catalog = JSON.parse(fs.readFileSync(path.join(__dirname, 'mc_catalog.json'), 'utf-8'));
  assert.ok(catalog.count >= 1080, `Expected >=1080 Minecraft 1.21.4 blocks, got ${catalog.count}`);

  const door = eng.call('get_template', { name: 'minecraft_piston_door' });
  const doorTypes = new Set(door.blocks.map((b) => b.type));
  for (const expectedType of ['grass_block', 'stone_bricks', 'oak_log', 'oak_stairs', 'stone_brick_slab', 'cyan_stained_glass', 'lantern', 'poppy', 'bookshelf', 'crafting_table']) {
    assert.ok(doorTypes.has(expectedType), `Gatehouse missing ${expectedType}`);
  }
  const doorLite = await parseLitematic(await exportLitematicBytes(door), 'door_lite');
  assert.equal(doorLite.blocks.length, door.blocks.length, 'Litematic must losslessly preserve all Minecraft block types');
  assert.ok(doorLite.blocks.some((b) => b.type === 'oak_stairs' && b.props?.facing), 'oak_stairs props preserved in .litematic');
  assert.ok(doorLite.blocks.some((b) => b.type === 'cyan_stained_glass'), 'cyan_stained_glass preserved in .litematic');

  const doorNbt = await parseStructureNbt(await exportStructureNbtBytes(door), 'door_nbt');
  assert.equal(doorNbt.blocks.length, door.blocks.length, 'Vanilla Structure .nbt round-trip mismatch');

  const doorMcf = parseMcfunctionText(exportMcfunctionText(door), 'door_mcf');
  assert.equal(doorMcf.blocks.length, door.blocks.length, '.mcfunction round-trip mismatch');

  const merged = mergeCircuits(door, xor);
  assert.equal(merged.blocks.length, door.blocks.length + xor.blocks.length, 'mergeCircuits block count mismatch');

  const doorTrial = eng.call('run_trials', {
    circuit: doorLite,
    max_threads: 1,
    trials: [
      {
        name: 'gatehouse_closes_and_opens',
        total_ticks: 36,
        actions: [
          { gt: 0, type: 'set_input', port: doorLite.inputs[0].name, value: 1 },
          { gt: 14, type: 'set_input', port: doorLite.inputs[0].name, value: 0 },
        ],
        assertions: [
          { at_gt: 12, type: 'output_equals', port: doorLite.outputs[0].name, expected: 1 },
          { at_gt: 32, type: 'output_equals', port: doorLite.outputs[0].name, expected: 0 },
          { type: 'no_burnout' },
        ],
      },
    ],
  });
  assert.equal(doorTrial.failed, 0, `Reloaded gatehouse .litematic trial failed: ${JSON.stringify(doorTrial)}`);
  console.log(`[PASS] ${catalog.count} Minecraft 1.21.4 blocks + .litematic/.nbt/.mcfunction/merge + 2x2 Piston Gatehouse verified!`);

  // 8. Build-to-Code Decompiler in WASM (verify generated JS actually executes and matches Minecraft!)
  const decXor = eng.call('decompile_circuit', { circuit: xor, version: 'java_1_21' });
  assert.equal(decXor.kind, 'combinational');
  assert.ok(decXor.code.pseudocode.includes('XOR'), 'Pseudocode must identify XOR');
  assert.ok(decXor.code.verilog.includes('assign Y = A ^ B;'), 'Verilog must emit exact assign Y = A ^ B');
  assert.ok(decXor.code.dsl.includes('CircuitBuilder'), 'DSL must emit CircuitBuilder script');
  const jsBody = decXor.code.javascript.replace(/export\s+/g, '') + '\nreturn xor_gate;';
  const xorFn = new Function(jsBody)();
  for (const [a, b] of [[0, 0], [1, 0], [0, 1], [1, 1]]) {
    assert.equal(xorFn({ A: a, B: b }).Y, a ^ b, `Generated JS xor_gate({A:${a},B:${b}}) mismatch`);
  }
  const decDoor = eng.call('decompile_circuit', { circuit: door, version: 'java_1_21' });
  assert.equal(decDoor.kind, 'mechanical');
  assert.ok(decDoor.code.pseudocode.includes('chiseled stone bricks'));
  const decSort = eng.call('decompile_circuit', { circuit: sorter, version: 'java_1_21' });
  assert.equal(decSort.kind, 'storage');
  assert.ok(decSort.code.pseudocode.includes('diamond'));
  console.log(`[PASS] Build-to-Code WASM decompiler verified across logic (live JS exec 4/4), gatehouse & storage-tech!`);

  // 9. Farms, Living Mobs, Minecarts, Armor Stands, Dispensers & 1.21 Auto-Crafter in WASM!
  const farmSpecs = [
    ['auto_wool_farm', 95, [], [
      { at_gt: 95, type: 'container_has_item', pos: [0, 1, 1], item: 'white_wool', min_count: 2 },
      { at_gt: 95, type: 'entity_count', kind: 'sheep', min_count: 1, max_count: 1 },
      { type: 'no_item_loss' },
    ]],
    ['minecart_unloader_station', 120, [], [
      { at_gt: 120, type: 'container_has_item', pos: [0, 1, 1], item: 'iron_ingot', min_count: 6 },
      { at_gt: 120, type: 'entity_count', kind: 'chest_minecart', min_count: 1, max_count: 1 },
      { type: 'no_item_loss' },
    ]],
    ['iron_golem_farm_killchamber', 380, [], [
      { at_gt: 380, type: 'container_has_item', pos: [0, 1, 1], item: 'iron_ingot', min_count: 4 },
      { at_gt: 380, type: 'container_has_item', pos: [0, 1, 1], item: 'poppy', min_count: 1 },
      { at_gt: 380, type: 'entity_count', kind: 'iron_golem', min_count: 0, max_count: 0 },
      { type: 'no_item_loss' },
    ]],
    ['bonemeal_bamboo_farm', 95, [
      { gt: 1, type: 'set_input', port: 'BONEMEAL', value: 1 },
      { gt: 12, type: 'set_input', port: 'BONEMEAL', value: 0 },
    ], [
      { at_gt: 95, type: 'container_has_item', pos: [0, 1, 1], item: 'bamboo', min_count: 2 },
      { type: 'no_item_loss' },
    ]],
    ['dropper_item_elevator', 220, [], [
      { at_gt: 220, type: 'container_has_item', pos: [6, 4, 1], item: 'diamond', min_count: 8 },
      { type: 'no_item_loss' },
      { type: 'no_water_flood' },
    ]],
    ['auto_crafter_iron_blocks', 280, [], [
      { at_gt: 280, type: 'container_has_item', pos: [2, 1, 0], item: 'iron_block', min_count: 3 },
      { type: 'no_item_loss' },
    ]],
  ];
  for (const [fname, ticks, actions, assertions] of farmSpecs) {
    const fc = eng.call('get_template', { name: fname });
    const fr = eng.call('run_trials', {
      circuit: fc,
      max_threads: 1,
      trials: [{ name: `${fname}_wasm`, total_ticks: ticks, actions, assertions }],
    });
    assert.equal(fr.failed, 0, `Farm WASM trial '${fname}' failed: ${JSON.stringify(fr)}`);
  }
  console.log(`[PASS] All 6 flagship Farms & Entity templates (Wool, Minecart Unloader, Iron Golem, Bamboo, Bubble Elevator, 1.21 Auto-Crafter) verified in WASM!`);

  // 10. World Logic, 12-Era Physics, Auto Spawn-Proofing & 6 New Flagship Templates in WASM!
  // 10a. Creeper-only trapdoor & carpet farm: 21 creeper-only cells, 0 roof leaks, gunpowder harvested
  const creeperFarm = eng.call('get_template', { name: 'creeper_trapdoor_farm' });
  const cfReport = eng.call('analyze_world_logic', {
    circuit: creeperFarm,
    version: 'java_1_21_4',
  });
  assert.equal(cfReport.creeper_only_cells, 21, `Expected 21 creeper-only cells, got ${cfReport.creeper_only_cells}`);
  assert.equal(cfReport.leak_spawn_cells, 0, `Expected 0 roof leak cells, got ${cfReport.leak_spawn_cells}`);
  const cfTrial = eng.call('run_trials', {
    circuit: creeperFarm,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'creeper_trapdoor_gunpowder',
      total_ticks: 300,
      actions: [],
      assertions: [
        { at_gt: 300, type: 'container_has_item', pos: [8, 0, 5], item: 'gunpowder', min_count: 1 },
        { type: 'no_item_loss' },
      ],
    }],
  });
  assert.equal(cfTrial.failed, 0, `creeper_trapdoor_farm trial failed: ${JSON.stringify(cfTrial)}`);

  // 10b. World-Logic Auto Spawn-Proof optimizer (5x5 dark stone room at midnight -> 100% spawn-proof!)
  const darkRoomBlocks = [];
  for (let x = 0; x <= 4; x++) {
    for (let z = 0; z <= 4; z++) {
      darkRoomBlocks.push({ pos: [x, 0, z], type: 'solid' });
      darkRoomBlocks.push({ pos: [x, 4, z], type: 'solid' });
    }
  }
  const spOpt = eng.call('optimize_world_logic', {
    circuit: { name: 'dark_room', blocks: darkRoomBlocks, inputs: [], outputs: [] },
    version: 'java_1_21_4',
    environment: { time_of_day: 18000, weather: 'clear', dimension: 'overworld' },
    objective: 'spawn_proof',
    steps: 120,
    seed: 42,
  });
  assert.ok(spOpt.initial_spawn_proof.spawnable_dark_cells > 0, 'Unlit dark room must initially have dark spawn cells');
  assert.equal(spOpt.best_spawn_proof.is_spawn_proof, true, `spawn_proof optimizer failed to reach 0 dark cells: ${JSON.stringify(spOpt.best_spawn_proof)}`);
  assert.ok(spOpt.blocks_changed <= 6, `Expected <=6 blocks changed to spawn-proof 5x5 room, got ${spOpt.blocks_changed}`);

  // 10c. Ender Pearl Stasis Chamber & Java 1.21.2+ Chunk Loading (9 loaded chunks in 1.21.4, 0 in 1.21.0, teleport on TRIGGER=1)
  const pearlChamber = eng.call('get_template', { name: 'ender_pearl_stasis_chamber' });
  const epOld = eng.call('simulate', { circuit: pearlChamber, version: 'java_1_21', ticks: 20 });
  assert.equal(epOld.loaded_chunks_count, 0, `Java 1.21.0 must not load chunks via Ender Pearl (got ${epOld.loaded_chunks_count})`);
  const epNew = eng.call('simulate', { circuit: pearlChamber, version: 'java_1_21_4', ticks: 30 });
  assert.equal(epNew.loaded_chunks_count, 9, `Java 1.21.4 Ender Pearl must load 9 chunks (got ${epNew.loaded_chunks_count})`);
  assert.equal(epNew.pearl_teleports.length, 0, 'Pearl must stay in stasis while trapdoor is open');
  const epTrig = eng.call('simulate', {
    circuit: pearlChamber,
    version: 'java_1_21_4',
    ticks: 46,
    schedule: [{ gt: 30, port: 'TRIGGER', value: 1 }],
  });
  assert.equal(epTrig.pearl_teleports.length, 1, `Closing trapdoor with TRIGGER=1 must trigger teleport (got ${epTrig.pearl_teleports.length})`);

  // 10d. Java 26.1 Copper Age Wind Charge + Copper Golem & 3-Bit Shelf Sorter
  const copperAge = eng.call('get_template', { name: 'copper_age_wind_shelf_sorter' });
  const caTrial = eng.call('run_trials', {
    circuit: copperAge,
    version: 'java_26_1',
    max_threads: 1,
    trials: [{
      name: 'copper_age_wind_and_shelf',
      total_ticks: 42,
      actions: [{ gt: 5, type: 'set_input', port: 'WIND_FIRE', value: 1 }],
      assertions: [
        { at_gt: 4, type: 'output_equals', port: 'BULB', expected: 0 },
        { at_gt: 4, type: 'output_equals', port: 'SHELF_BIN', expected: 2 },
        { at_gt: 40, type: 'output_equals', port: 'BULB', expected: 1 },
        { at_gt: 40, type: 'output_equals', port: 'SHELF_BIN', expected: 3 },
      ],
    }],
  });
  assert.equal(caTrial.failed, 0, `copper_age_wind_shelf_sorter trial failed: ${JSON.stringify(caTrial)}`);

  // 10e. Cobblestone Generator, Daylight Sensor Lamp & Passive Cactus Auto Farm
  const cobbleGen = eng.call('get_template', { name: 'cobblestone_generator' });
  const cgTrial = eng.call('run_trials', {
    circuit: cobbleGen,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'cobblestone_generator_stack',
      total_ticks: 100,
      actions: [],
      assertions: [
        { at_gt: 100, type: 'output_equals', port: 'COBBLE_1', expected: 1 },
        { at_gt: 100, type: 'output_equals', port: 'COBBLE_2', expected: 1 },
        { type: 'no_water_flood' },
      ],
    }],
  });
  assert.equal(cgTrial.failed, 0, `cobblestone_generator trial failed: ${JSON.stringify(cgTrial)}`);

  const daylightLamp = eng.call('get_template', { name: 'daylight_sensor_lamp' });
  const dlTrial = eng.call('run_trials', {
    circuit: daylightLamp,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [
      {
        name: 'daylight_noon_clear',
        total_ticks: 8,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 6000, weather: 'clear', dimension: 'overworld' } }],
        assertions: [
          { at_gt: 6, type: 'output_equals', port: 'SENSOR_SS', expected: 0 },
          { at_gt: 6, type: 'output_equals', port: 'LAMP', expected: 0 },
        ],
      },
      {
        name: 'daylight_noon_thunder',
        total_ticks: 8,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 6000, weather: 'thunder', dimension: 'overworld' } }],
        assertions: [
          { at_gt: 6, type: 'output_equals', port: 'SENSOR_SS', expected: 5 },
          { at_gt: 6, type: 'output_equals', port: 'LAMP', expected: 1 },
        ],
      },
      {
        name: 'daylight_midnight_clear',
        total_ticks: 8,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 18000, weather: 'clear', dimension: 'overworld' } }],
        assertions: [
          { at_gt: 6, type: 'output_equals', port: 'SENSOR_SS', expected: 11 },
          { at_gt: 6, type: 'output_equals', port: 'LAMP', expected: 1 },
        ],
      },
      {
        name: 'daylight_nether',
        total_ticks: 8,
        actions: [{ gt: 0, type: 'set_environment', environment: { time_of_day: 18000, weather: 'clear', dimension: 'nether' } }],
        assertions: [
          { at_gt: 6, type: 'output_equals', port: 'SENSOR_SS', expected: 0 },
          { at_gt: 6, type: 'output_equals', port: 'LAMP', expected: 0 },
        ],
      },
    ],
  });
  assert.equal(dlTrial.failed, 0, `daylight_sensor_lamp trials failed: ${JSON.stringify(dlTrial)}`);

  const cactusFarm = eng.call('get_template', { name: 'cactus_auto_farm' });
  const cafTrial = eng.call('run_trials', {
    circuit: cactusFarm,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'cactus_auto_farm_harvest',
      total_ticks: 110,
      actions: [],
      assertions: [
        { at_gt: 110, type: 'container_has_item', pos: [7, 1, 3], item: 'cactus', min_count: 4 },
        { type: 'no_item_loss' },
      ],
    }],
  });
  assert.equal(cafTrial.failed, 0, `cactus_auto_farm trial failed: ${JSON.stringify(cafTrial)}`);
  const maceTrap = eng.call('get_template', { name: 'mace_wind_cramming_trap' });
  const maceTrial = eng.call('run_trials', {
    circuit: maceTrap,
    version: 'java_26_1',
    max_threads: 1,
    trials: [{
      name: 'mace_wind_cramming_all',
      total_ticks: 160,
      actions: [
        { gt: 1, type: 'set_input', port: 'WIND_FIRE', value: 1 },
        { gt: 10, type: 'set_input', port: 'DROP_CRUSH', value: 0 },
      ],
      assertions: [
        { at_gt: 160, type: 'container_has_item', pos: [7, 0, 4], item: 'rotten_flesh', min_count: 1 },
        { at_gt: 160, type: 'output_equals', port: 'WIND_BULB', expected: 1 },
        { at_gt: 160, type: 'output_equals', port: 'WOOD_TRAPDOOR', expected: 1 },
        { at_gt: 160, type: 'output_equals', port: 'IRON_CTRL', expected: 0 },
      ],
    }],
  });
  assert.equal(maceTrial.failed, 0, `mace_wind_cramming_trap trial failed: ${JSON.stringify(maceTrial)}`);

  // 11. Wave 3 Flagship Templates (#48 Wallstone/Leafstone, #49 Dripstone/Basalt, #50 Beehive/Froglight/BlastFurnace) in WASM!
  for (const [tname, ticks, actions, assertions] of [
    ['instant_wallstone_leafstone', 38, [
      { gt: 2, type: 'set_input', port: 'WALL_TRIG', value: 1 },
      { gt: 6, type: 'set_input', port: 'LEAF_TRIG', value: 1 },
    ], [
      { at_gt: 35, type: 'output_equals', port: 'WALL_OUT', expected: 1 },
      { at_gt: 35, type: 'output_equals', port: 'LEAF_OUT', expected: 1 },
    ]],
    ['dripstone_lava_basalt_farm', 42, [], [
      { at_gt: 40, type: 'output_equals', port: 'LAVA_CAULDRON_SS', expected: 3 },
      { at_gt: 40, type: 'block_kind_at', pos: [4, 4, 1], expected_kind: 'clay' },
      { at_gt: 40, type: 'block_kind_at', pos: [7, 1, 2], expected_kind: 'basalt' },
    ]],
    ['beehive_froglight_smelter', 130, [
      { gt: 4, type: 'set_input', port: 'HARVEST_HIVE', value: 1 },
    ], [
      { at_gt: 50, type: 'container_has_item', pos: [3, 1, 1], item: 'honeycomb', min_count: 3 },
      { at_gt: 50, type: 'container_has_item', pos: [7, 1, 2], item: 'ochre_froglight', min_count: 1 },
      { at_gt: 125, type: 'container_has_item', pos: [2, 1, 4], item: 'iron_ingot', min_count: 1 },
      { type: 'no_item_loss' },
    ]],
  ]) {
    const tc = eng.call('get_template', { name: tname });
    const tr = eng.call('run_trials', {
      circuit: tc,
      max_threads: 1,
      trials: [{ name: `${tname}_wasm`, total_ticks: ticks, actions, assertions }],
    });
    assert.equal(tr.failed, 0, `${tname} WASM trial failed: ${JSON.stringify(tr)}`);
  }
  console.log(`[PASS] Suite 10+11: World-Logic, SpawnProof (${spOpt.blocks_changed} blk), Pearl Loader, 26.1 Shelf Sorter, Mace Trap, Wallstone/Leafstone, Dripstone/Basalt & Beehive/Froglight/Smelter verified in WASM!`);

  // 12. Phase 1 New Flagship Templates (#51-#56) load & simulate cleanly in WASM!
  for (const newName of [
    'flying_machine_2way',
    'java_tnt_duper',
    'chest_boat_4hopper_unloader',
    'villager_iron_farm',
    'piglin_bartering_farm',
    'portal_chunk_loader_rollercoaster',
  ]) {
    const nc = eng.call('get_template', { name: newName });
    assert.ok(nc.blocks.length > 4, `${newName} must have blocks`);
    const simOut = eng.call('simulate', { circuit: nc, ticks: 24 });
    assert.equal(simOut.gt, 24);
  }
  console.log('[PASS] Suite 12: All 6 new technical templates (2-Way Flying Machine, Java TNT Duper, Chest Boat Unloader, Villager Iron Farm, Piglin Bartering, Portal Chunk Loader) verified in WASM!');

  // 13. Exact Mojang Update Order (0-Tick Generator), Live Sub-Tick Stepping, Carpet MBE, QC Tree Farm & 1-Click Block Spitter in WASM!
  const zt = eng.call('get_template', { name: 'zero_tick_update_order' });
  const ztLeft = eng.call('simulate', { circuit: zt, version: 'java_1_21_4', ticks: 20, schedule: [{ gt: 0, port: 'LEFT_A', value: 1 }] });
  assert.equal(ztLeft.outputs.Y1, 1, 'LEFT_A must 0-tick spit Y1=1');
  assert.equal(ztLeft.outputs.Y2, 1, 'LEFT_A must 0-tick spit Y2=1');
  assert.equal(ztLeft.outputs.Y3, 1, 'LEFT_A must 0-tick spit Y3=1');
  const ztRight = eng.call('simulate', { circuit: zt, version: 'java_1_21_4', ticks: 20, schedule: [{ gt: 0, port: 'RIGHT_B', value: 1 }] });
  assert.equal(ztRight.outputs.Y1, 0, 'RIGHT_B must be blocked by update order -> Y1=0');
  assert.equal(ztRight.outputs.Y2, 0, 'RIGHT_B must be blocked by update order -> Y2=0');
  assert.equal(ztRight.outputs.Y3, 0, 'RIGHT_B must be blocked by update order -> Y3=0');

  // Live micro sub-tick stepping (timeline_step_subtick) on zero_tick_update_order
  const ztTl = eng.call('timeline_open', { circuit: zt, version: 'java_1_21_4', keyframe_interval: 4 });
  eng.call('timeline_edit_at', { timeline_id: ztTl.timeline_id, gt: 0, action: { type: 'set_input', port: 'LEFT_A', value: 1 } });
  let sawPhase1 = false;
  let sawPhase2 = false;
  let sawMidTick = false;
  for (let i = 0; i < 60; i++) {
    const s = eng.call('timeline_step_subtick', { timeline_id: ztTl.timeline_id });
    if (s.subtick_step?.phase === 1) sawPhase1 = true;
    if (s.subtick_step?.phase === 2) sawPhase2 = true;
    if (s.subtick_stage && s.subtick_stage !== 'idle') sawMidTick = true;
    if (s.gt >= 10 && sawPhase1 && sawPhase2 && sawMidTick) break;
  }
  assert.ok(sawPhase1 && sawPhase2 && sawMidTick, 'timeline_step_subtick must pause mid-tick across Phase 1 TileTicks and Phase 2 BlockEvents');
  eng.call('timeline_close', { timeline_id: ztTl.timeline_id });

  // 1-Click Sticky Piston Block Spitter (single Lever click spits immediately on Java, never on Bedrock)
  const spitter = eng.call('get_template', { name: 'sticky_piston_tff' });
  const spJava = eng.call('simulate', { circuit: spitter, version: 'java_1_21_4', ticks: 14, schedule: [{ gt: 0, port: 'PULSE', value: 1 }] });
  assert.equal(spJava.outputs.Q, 1, '1-click Lever must spit RedstoneBlock on Java');
  const spBedrock = eng.call('simulate', { circuit: spitter, version: 'bedrock_1_21', ticks: 14, schedule: [{ gt: 0, port: 'PULSE', value: 1 }] });
  assert.equal(spBedrock.outputs.Q, 0, 'Bedrock must NOT spit RedstoneBlock');

  // Carpet MBE Flying Machine, Dustless QC Tree Farm, Interleaved Slime+Honey Quarry & Auto-Bounce 2-Way Flyer
  const mbe = eng.call('get_template', { name: 'slimestone_mbe_flying_machine' });
  const mbeTrial = eng.call('run_trials', {
    circuit: mbe,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'mbe_wasm',
      total_ticks: 48,
      actions: [{ gt: 0, type: 'set_input', port: 'LAUNCH', value: 1 }],
      assertions: [
        { at_gt: 44, type: 'container_has_item', pos: [8, 4, 1], item: 'diamond', min_count: 64 },
        { at_gt: 44, type: 'output_equals', port: 'FURNACE_ARRIVED', expected: 1 },
      ],
    }],
  });
  assert.equal(mbeTrial.failed, 0, `slimestone_mbe_flying_machine failed: ${JSON.stringify(mbeTrial)}`);

  const utf = eng.call('get_template', { name: 'qc_tree_farm_utf' });
  const utfTrial = eng.call('run_trials', {
    circuit: utf,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'utf_wasm',
      total_ticks: 36,
      actions: [
        { gt: 0, type: 'set_input', port: 'BONEMEAL', value: 1 },
        { gt: 6, type: 'set_input', port: 'BONEMEAL', value: 0 },
        { gt: 12, type: 'set_input', port: 'BONEMEAL', value: 1 },
      ],
      assertions: [
        { at_gt: 32, type: 'output_equals', port: 'LOG_BASE_HARVESTED', expected: 1 },
        { at_gt: 32, type: 'output_equals', port: 'LOG_TOP_HARVESTED', expected: 1 },
      ],
    }],
  });
  assert.equal(utfTrial.failed, 0, `qc_tree_farm_utf failed: ${JSON.stringify(utfTrial)}`);

  const quarry = eng.call('get_template', { name: 'slimestone_interleaved_quarry' });
  const qSim = eng.call('simulate', { circuit: quarry, version: 'java_1_21_4', ticks: 75, schedule: [{ gt: 0, port: 'LAUNCH_SLIME', value: 1 }] });
  assert.equal(qSim.outputs.SLIME_EAST, 1);
  assert.equal(qSim.outputs.HONEY_STAYED_UNGLUED, 1);
  assert.equal(qSim.outputs.GLAZED_STAYED, 1);
  console.log('[PASS] Suite 13: 5-Wide No-Repeater 0-Tick Update Order (Left vs Right), Live Sub-Tick Stepping, 1-Click Spitter, Carpet MBE, QC Tree Farm & Interleaved Quarry verified in WASM!');

  // 14. Double Piston Extender, 3-Stage 0-GT Instant Wire, Rotating Piston Feed Tape & Deterministic world_seed RNG in WASM!
  const dpe = eng.call('get_template', { name: 'double_piston_extender' });
  const dpeTrial = eng.call('run_trials', {
    circuit: dpe,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'dpe_wasm',
      total_ticks: 48,
      actions: [
        { gt: 0, type: 'set_input', port: 'EXTEND', value: 1 },
        { gt: 16, type: 'set_input', port: 'EXTEND', value: 0 },
      ],
      assertions: [
        { at_gt: 15, type: 'output_equals', port: 'EXTENDED', expected: 1 },
        { at_gt: 46, type: 'output_equals', port: 'HOME', expected: 1 },
        { at_gt: 46, type: 'output_equals', port: 'EXTENDED', expected: 0 },
      ],
    }],
  });
  assert.equal(dpeTrial.failed, 0, `double_piston_extender failed: ${JSON.stringify(dpeTrial)}`);

  const iw = eng.call('get_template', { name: 'instant_repeater_wire' });
  const iwSim = eng.call('simulate', { circuit: iw, version: 'java_1_21_4', ticks: 1, schedule: [{ gt: 0, port: 'TRIG', value: 0 }] });
  assert.equal(iwSim.outputs.INSTANT_OUT, 0, '3-stage 0-GT instant wire must drop to 0 in 1 GT');

  const ft = eng.call('get_template', { name: 'piston_feed_tape' });
  const ftSim = eng.call('simulate', { circuit: ft, version: 'java_1_21_4', ticks: 32, schedule: [{ gt: 0, port: 'STEP', value: 1 }] });
  assert.equal(ftSim.outputs.POS_N, 1, 'Piston feed tape must rotate clockwise to POS_N');

  const seedTl = eng.call('timeline_open', { circuit: zt, version: 'java_1_21_4', world_seed: 1337, actions: [{ gt: 0, type: 'set_input', port: 'LEFT_A', value: 1 }] });
  assert.equal(seedTl.state.world_seed, 1337, 'timeline_open must persist world_seed');
  eng.call('timeline_step_subtick', { timeline_id: seedTl.timeline_id });
  const seeked = eng.call('timeline_seek', { timeline_id: seedTl.timeline_id, gt: 10 });
  assert.equal(seeked.gt, 10, 'timeline_seek mid-subtick must land cleanly on target GT 10');
  assert.equal(seeked.outputs.Y1, 1, 'seeked 5-wide 0-tick build must preserve Y1=1');
  eng.call('timeline_close', { timeline_id: seedTl.timeline_id });
  console.log('[PASS] Suite 14: Double Piston Extender, 3-Stage 0-GT Instant Wire, Piston Feed Tape, world_seed RNG & Mid-Subtick Seek verified in WASM!');

  // 15. Wave 3B: Push+Pull Java Coral-Rail TNT Duper, Lossless Decompile DSL + Sub-Tick Notes,
  // 2x2 Giant Trees + Natural Leaf Decay, Narrow Aligner Hitbox, Latched Activator Rail & Zero-Overflow Bitmask Wheel!
  const duper = eng.call('get_template', { name: 'java_tnt_duper' });
  const duperPush = eng.call('simulate', {
    circuit: duper,
    version: 'java_1_21_4',
    ticks: 10,
    schedule: [{ gt: 0, port: 'PULSE', value: 1 }],
  });
  const pushTnt = (duperPush.entities || []).filter((e) => e.type === 'primed_tnt').length;
  assert.ok(pushTnt >= 1, `java_tnt_duper push must dupe >=1 primed TNT in WASM, got ${pushTnt} (entities=${JSON.stringify(duperPush.entities)})`);
  const duperPushPull = eng.call('simulate', {
    circuit: duper,
    version: 'java_1_21_4',
    ticks: 24,
    schedule: [
      { gt: 0, port: 'PULSE', value: 1 },
      { gt: 12, port: 'PULSE', value: 0 },
    ],
  });
  const pullTnt = (duperPushPull.entities || []).filter((e) => e.type === 'primed_tnt').length;
  assert.ok(pullTnt >= 2, `java_tnt_duper push+pull must dupe >=2 primed TNT in WASM, got ${pullTnt}`);

  // Lossless Build-to-Code DSL + Sub-Tick / 0-Tick Timing Notes
  const ztDec = eng.call('decompile_circuit', { circuit: zt, version: 'java_1_21_4' });
  assert.ok(ztDec.code.dsl.includes('b.version = "java_1_21_4"'), 'decompile_circuit must emit lossless b.version');
  assert.ok(ztDec.code.pseudocode.includes('0-tick') || ztDec.code.pseudocode.includes('rail'), 'decompile_circuit must annotate 0-tick / rail update order');

  // 2x2 Giant Spruce + 1x1 Dark Oak rejection + natural leaf decay in WASM
  const giantTree = {
    name: 'wasm_giant_tree_and_leaf',
    blocks: [
      { pos: [0, 0, 0], type: 'dirt' }, { pos: [1, 0, 0], type: 'dirt' },
      { pos: [0, 0, 1], type: 'dirt' }, { pos: [1, 0, 1], type: 'dirt' },
      { pos: [0, 1, 0], type: 'spruce_sapling' }, { pos: [1, 1, 0], type: 'spruce_sapling' },
      { pos: [0, 1, 1], type: 'spruce_sapling' }, { pos: [1, 1, 1], type: 'spruce_sapling' },
      { pos: [5, 0, 0], type: 'dirt' },
      { pos: [5, 1, 0], type: 'dark_oak_sapling' },
      { pos: [8, 2, 0], type: 'oak_leaves', props: { persistent: 'false', distance: '7' } },
    ],
    inputs: [],
    outputs: [],
    environment: { random_tick_speed: 4096 },
  };
  const treeTl = eng.call('timeline_open', { circuit: giantTree, version: 'java_1_21_4', world_seed: 2026 });
  const treeStep = eng.call('timeline_step', { timeline_id: treeTl.timeline_id, ticks: 40 });
  const treeBlocks = treeStep.blocks || treeStep.state?.blocks || [];
  const logs = treeBlocks.filter((b) => b.type === 'spruce_log').length;
  assert.ok(logs >= 40, `2x2 giant spruce must grow >=40 logs in WASM, got ${logs}`);
  const soloDarkOak = treeBlocks.find((b) => b.pos[0] === 5 && b.pos[1] === 1 && b.pos[2] === 0);
  assert.equal(soloDarkOak?.type, 'dark_oak_sapling', '1x1 dark oak sapling must NOT grow into a tree');
  const decayedLeaf = treeBlocks.find((b) => b.pos[0] === 8 && b.pos[1] === 2 && b.pos[2] === 0);
  assert.equal(decayedLeaf, undefined, 'Non-persistent distance=7 oak_leaves must naturally decay in WASM');
  eng.call('timeline_close', { timeline_id: treeTl.timeline_id });

  // Zero-overflow bitmask wheel: 12 parallel repeaters firing at the same tick!
  const wideFanout = {
    name: 'wasm_wide_fanout_12',
    blocks: [
      { pos: [0, 1, 0], type: 'lever', facing: 'north', powered: false },
      { pos: [0, 0, 0], type: 'stone' },
    ],
    inputs: [{ name: 'IN', pos: [0, 1, 0] }],
    outputs: [{ name: 'OUT', pos: [3, 1, 11] }],
  };
  for (let z = 0; z < 12; z++) {
    wideFanout.blocks.push({ pos: [1, 0, z], type: 'stone' });
    wideFanout.blocks.push({ pos: [1, 1, z], type: 'redstone_wire' });
    wideFanout.blocks.push({ pos: [2, 0, z], type: 'stone' });
    wideFanout.blocks.push({ pos: [2, 1, z], type: 'repeater', facing: 'east', delay: 1 });
    wideFanout.blocks.push({ pos: [3, 0, z], type: 'stone' });
    wideFanout.blocks.push({ pos: [3, 1, z], type: 'redstone_lamp' });
  }
  const fanoutVerify = eng.call('verify_truth_table', { circuit: wideFanout, version: 'java_1_21_4', spec: 'OUT = IN', settle_ticks: 10 });
  assert.equal(fanoutVerify.verified, true, `12-repeater simultaneous fanout must pass zero-overflow wheel: ${JSON.stringify(fanoutVerify)}`);
  console.log('[PASS] Suite 15: Push+Pull Java TNT Duper, Lossless Decompile DSL, 2x2 Giant Trees + Leaf Decay & Zero-Overflow Bitmask Wheel verified in WASM!');

  // 16. Wave 5: Flush 2x2 Jeb Door (#64), Chest Lid Obstruction, Piston Back-Face Sturdy Support & Lossless Chest Boat/Cart DSL in WASM!
  const jeb = eng.call('get_template', { name: 'flush_2x2_jeb_door' });
  const jebTrial = eng.call('run_trials', {
    circuit: jeb,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'flush_jeb_door_close_open_wasm',
      total_ticks: 36,
      actions: [
        { gt: 0, type: 'set_input', port: 'CLOSE', value: 1 },
        { gt: 16, type: 'set_input', port: 'CLOSE', value: 0 },
      ],
      assertions: [
        { at_gt: 15, type: 'output_equals', port: 'DOOR_BL', expected: 1 },
        { at_gt: 15, type: 'output_equals', port: 'DOOR_TL', expected: 1 },
        { at_gt: 15, type: 'output_equals', port: 'DOOR_BR', expected: 1 },
        { at_gt: 15, type: 'output_equals', port: 'DOOR_TR', expected: 1 },
        { at_gt: 34, type: 'output_equals', port: 'DOOR_BL', expected: 0 },
        { at_gt: 34, type: 'output_equals', port: 'DOOR_TR', expected: 0 },
      ],
    }],
  });
  assert.equal(jebTrial.failed, 0, `flush_2x2_jeb_door failed in WASM: ${JSON.stringify(jebTrial)}`);

  // Chest Lid Obstruction: Stone above Chest blocks Comparator -> 0; Glass above Chest -> >= 1
  const blockedChest = {
    name: 'wasm_chest_lid_obstruction',
    blocks: [
      { pos: [0, 0, 0], type: 'stone' }, { pos: [1, 0, 0], type: 'stone' },
      { pos: [0, 1, 0], type: 'chest' },
      { pos: [0, 2, 0], type: 'stone' },
      { pos: [1, 1, 0], type: 'comparator', facing: 'east', mode: 'compare' },
    ],
    inventories: [{ pos: [0, 1, 0], size: 27, slots: [{ slot: 0, item: 'diamond', count: 64, max_stack: 64 }] }],
    inputs: [],
    outputs: [{ name: 'CMP', pos: [1, 1, 0], kind: 'analog' }],
  };
  const bcSim = eng.call('simulate', { circuit: blockedChest, version: 'java_1_21_4', ticks: 4 });
  assert.equal(bcSim.outputs.CMP, 0, 'Lid-blocked Chest under Stone must output Comparator=0 in WASM');
  blockedChest.blocks[3] = { pos: [0, 2, 0], type: 'glass' };
  const gcSim = eng.call('simulate', { circuit: blockedChest, version: 'java_1_21_4', ticks: 4 });
  assert.ok(gcSim.outputs.CMP >= 1, 'Chest under Glass must output Comparator>=1 in WASM');
  console.log('[PASS] Suite 16: Flush 2x2 Jeb Door (#64) & Vanilla Chest Lid Obstruction verified in WASM!');

  // 17. Wave 6: Core Waterlogging JSON/DSL/Timeline-Delta, Dropper WorldlyContainer, Normal Rail T-Junction & Dust-Shape Observer in WASM!
  const wlCircuit = {
    name: 'wasm_wave6_core_waterlog',
    blocks: [
      { pos: [0, 0, 0], type: 'stone' },
      { pos: [1, 0, 0], type: 'stone' },
      { pos: [2, 0, 0], type: 'stone' },
      { pos: [0, 1, 0], type: 'lever', attached: 'down', powered: false },
      { pos: [1, 1, 0], type: 'dispenser', facing: 'east', items: 1 },
      { pos: [2, 1, 0], type: 'oak_trapdoor', open: false },
    ],
    inventories: [{ pos: [1, 1, 0], size: 9, slots: [{ slot: 0, item: 'water_bucket', count: 1, max_stack: 1 }] }],
    inputs: [{ name: 'PULSE', pos: [0, 1, 0], kind: 'digital' }],
    outputs: [],
  };
  const wlTl = eng.call('timeline_open', { circuit: wlCircuit, version: 'java_1_21_4' });
  eng.call('timeline_edit_at', { timeline_id: wlTl.timeline_id, gt: 0, action: { type: 'set_input', port: 'PULSE', value: 1 } });
  const wlDelta = eng.call('timeline_step_delta', { timeline_id: wlTl.timeline_id, ticks: 6 });
  const wlTrap = (wlDelta.changed_blocks || []).find((b) => b.pos[0] === 2 && b.pos[1] === 1 && b.pos[2] === 0);
  assert.ok(wlTrap && wlTrap.waterlogged === true, `timeline_step_delta must emit waterlogged=true on core Trapdoor: ${JSON.stringify(wlDelta.changed_blocks)}`);
  eng.call('timeline_close', { timeline_id: wlTl.timeline_id });

  // Normal Rail T-Junction flipping in WASM
  const tjCircuit = {
    name: 'wasm_wave6_t_junction',
    blocks: [
      { pos: [1, 0, 0], type: 'stone' }, { pos: [1, 0, 1], type: 'stone' }, { pos: [1, 0, 2], type: 'stone' },
      { pos: [2, 0, 1], type: 'stone' }, { pos: [0, 0, 1], type: 'stone' },
      { pos: [1, 1, 0], type: 'normal_rail', axis: 'ns' },
      { pos: [1, 1, 2], type: 'normal_rail', axis: 'ns' },
      { pos: [2, 1, 1], type: 'normal_rail', axis: 'ew' },
      { pos: [1, 1, 1], type: 'normal_rail', axis: 'se' },
      { pos: [0, 1, 1], type: 'lever', attached: 'down', powered: false },
    ],
    inputs: [{ name: 'SW', pos: [0, 1, 1], kind: 'digital' }],
    outputs: [],
  };
  const tjSim = eng.call('simulate', { circuit: tjCircuit, version: 'java_1_21_4', ticks: 4, inputs: { SW: 1 } });
  const tjCenter = tjSim.final_circuit.blocks.find((b) => b.pos[0] === 1 && b.pos[1] === 1 && b.pos[2] === 1);
  assert.equal(tjCenter?.axis, 'north_east', `Powered T-junction Normal rail must flip south_east->north_east in WASM, got ${JSON.stringify(tjCenter)}`);

  // O(K) timeline_step_delta on flying_machine_2way
  const fm2 = eng.call('get_template', { name: 'flying_machine_2way' });
  const fmTl = eng.call('timeline_open', { circuit: fm2, version: 'java_1_21_4' });
  eng.call('timeline_edit_at', { timeline_id: fmTl.timeline_id, gt: 0, action: { type: 'set_input', port: 'LAUNCH', value: 1 } });
  let fmMoved = 0;
  for (let i = 0; i < 20; i++) {
    const d = eng.call('timeline_step_delta', { timeline_id: fmTl.timeline_id, ticks: 1 });
    fmMoved += (d.changed_blocks?.length || 0) + (d.removed_positions?.length || 0);
  }
  assert.ok(fmMoved > 10, `flying_machine_2way timeline_step_delta must stream block deltas, got ${fmMoved}`);
  eng.call('timeline_close', { timeline_id: fmTl.timeline_id });
  console.log('[PASS] Suite 17: Wave 6 Core Waterlogging Delta, Normal Rail T-Junction Flip & O(K) Flying Machine Delta verified in WASM!');

  // 18. Wave 7-18: 100 Templates (#65-#100),
  //     Sculk Frequency JSON, Stateful `sim_bench_active` & Native `bench_timeline_delta` in WASM!
  const allTpls = eng.call('list_templates');
  assert.equal(allTpls.length, 109, `Expected 109 templates in WASM, got ${allTpls.length}`);

  const spiralDoor = eng.call('get_template', { name: '3x3_spiral_piston_door' });
  const spiralJava = eng.call('simulate', { circuit: spiralDoor, version: 'java_1_21_4', ticks: 30, schedule: [{ gt: 0, port: 'CLOSE', value: 1 }] });
  assert.equal(spiralJava.outputs.CENTER, 1, '3x3 Spiral Door must close CENTER on Java');
  const spiralBedrock = eng.call('simulate', { circuit: spiralDoor, version: 'bedrock_1_21', ticks: 30, schedule: [{ gt: 0, port: 'CLOSE', value: 1 }] });
  assert.equal(spiralBedrock.outputs.CENTER, 0, '3x3 Spiral Door must fail CENTER spit on Bedrock');

  const shulkUnload = eng.call('get_template', { name: 'shulker_box_unloader_1wide' });
  const shulkTile = eng.call('verify_tileable', { circuit: shulkUnload, stride: [0, 0, 1], settle_ticks: 20 });
  assert.equal(shulkTile.tileable, true, '1-Wide Shulker Unloader must be formally tileable in WASM');
  const shulkTrial = eng.call('run_trials', {
    circuit: shulkUnload,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'shulker_unloader_wasm',
      total_ticks: 90,
      actions: [{ gt: 0, type: 'set_input', port: 'RUN', value: 1 }],
      assertions: [
        { at_gt: 88, type: 'container_has_item', pos: [4, 2, 1], item: 'diamond', min_count: 4 },
        { at_gt: 88, type: 'container_has_item', pos: [4, 1, 1], item: 'shulker_box', min_count: 1 },
        { at_gt: 88, type: 'output_equals', port: 'BOX_PRESENT', expected: 0 },
      ],
    }],
  });
  assert.equal(shulkTrial.failed, 0, `shulker_box_unloader_1wide trial failed in WASM: ${JSON.stringify(shulkTrial)}`);

  const sculkDec = eng.call('get_template', { name: 'calibrated_sculk_freq_decoder' });
  const sculkSim = eng.call('simulate', { circuit: sculkDec, version: 'java_1_21_4', ticks: 12, schedule: [{ gt: 0, port: 'CH_NOTE', value: 1 }] });
  assert.equal(sculkSim.outputs.CH10_FREQ, 10, 'Calibrated Sculk Decoder Ch10 must output frequency 10 in WASM');
  assert.equal(sculkSim.outputs.CH13_FREQ, 0, 'Calibrated Sculk Decoder Ch13 must ignore freq 10 in WASM');
  const ch10Blk = (sculkSim.final_circuit.blocks || []).find((b) => b.pos[0] === 7 && b.pos[1] === 1 && b.pos[2] === 1);
  assert.equal(ch10Blk?.frequency, 10, 'SculkSensor JSON must serialize frequency field');

  // Stateful sim_bench_active & bench_timeline_delta RPCs
  const pipeTpl = eng.call('get_template', { name: 'cpu_pipeline_32' });
  const sOpen = eng.call('sim_open', { circuit: pipeTpl, version: 'java_1_21' });
  const sBench = eng.call('sim_bench_active', { session_id: sOpen.session_id, ticks: 256 });
  assert.equal(sBench.gt, 256, 'sim_bench_active must advance 256 GT');
  eng.call('sim_close', { session_id: sOpen.session_id });

  const tlBench = eng.call('bench_timeline_delta', { template: 'flying_machine_2way', ticks: 64, keyframe_interval: 16 });
  assert.equal(tlBench.ticks, 64);
  assert.ok(tlBench.total_changed > 20, `bench_timeline_delta must record changed blocks, got ${tlBench.total_changed}`);
  console.log('[PASS] Suite 18: Wave 7 (3x3 Spiral Door, 1-Wide Shulker Unloader, Calibrated Sculk Decoder, sim_bench_active & bench_timeline_delta) verified in WASM!');

  // 19. Wave 8: 70 Templates (#68 16-Channel Redcoder, #69 Instant Vertical Droppervator Java QC vs Bedrock, #70 Enderman XP Farm) in WASM!
  const redcoder = eng.call('get_template', { name: 'analog_redcoder_16ch' });
  for (const ch of [0, 1, 7, 15]) {
    const rSim = eng.call('simulate', { circuit: redcoder, version: 'java_1_21_4', ticks: 20, schedule: [{ gt: 0, port: 'A', value: ch }] });
    for (let k = 1; k <= 15; k++) {
      assert.equal(rSim.outputs[`Y${k}`], ch === k ? 1 : 0, `Redcoder A=${ch} Y${k} mismatch in WASM`);
    }
  }

  const dv = eng.call('get_template', { name: 'instant_vertical_droppervator' });
  const dvJava = eng.call('simulate', { circuit: dv, version: 'java_1_21_4', ticks: 8, schedule: [{ gt: 0, port: 'PULSE', value: 1 }] });
  assert.equal(dvJava.outputs.HAS_ITEM, 1, 'Instant Vertical Droppervator must light HAS_ITEM in 1 pulse on Java in WASM');
  const dvBedrock = eng.call('simulate', { circuit: dv, version: 'bedrock_1_21', ticks: 12, schedule: [{ gt: 0, port: 'PULSE', value: 1 }] });
  assert.equal(dvBedrock.outputs.HAS_ITEM, 0, 'Instant Vertical Droppervator must stall on Bedrock (no QC) in WASM');

  const ef = eng.call('get_template', { name: 'enderman_xp_farm_endermite' });
  const efSim = eng.call('simulate', {
    circuit: ef,
    version: 'java_1_21_4',
    ticks: 130,
    world_seed: 42,
    schedule: [{ gt: 90, port: 'AUTO_KILL', value: 1 }],
  });
  assert.ok(efSim.final_circuit.environment?.dimension === 'end', 'Enderman XP Farm must preserve dimension="end" in WASM');
  console.log('[PASS] Suite 19: Wave 8 (16-Channel 1-Hot Redcoder, Instant Vertical Droppervator Java-vs-Bedrock QC & Enderman XP Farm) verified in WASM!');

  // 20. Wave 9: 73 Templates (#71 8-Furnace Hopper Minecart Super-Smelter, #72 Auto-Crafter Honey & Glass Bottle Recycler,
  //     #73 Java-LCG Slime Chunk Farm with exact world_seed=7 vs seed=0) in WASM!
  const smelter = eng.call('get_template', { name: 'hopper_minecart_super_smelter' });
  const smTrial = eng.call('run_trials', {
    circuit: smelter,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'super_smelter_wasm',
      total_ticks: 320,
      actions: [],
      assertions: [
        { at_gt: 318, type: 'container_has_item', pos: [1, 1, 1], item: 'iron_ingot', min_count: 1 },
      ],
    }],
  });
  assert.equal(smTrial.failed, 0, `hopper_minecart_super_smelter trial failed in WASM: ${JSON.stringify(smTrial)}`);

  const honeyRec = eng.call('get_template', { name: 'auto_crafter_honey_recycler' });
  const hrTrial = eng.call('run_trials', {
    circuit: honeyRec,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'honey_recycler_wasm',
      total_ticks: 120,
      actions: [],
      assertions: [
        { at_gt: 118, type: 'container_has_item', pos: [2, 1, 0], item: 'honey_block', min_count: 1 },
        { at_gt: 118, type: 'container_has_item', pos: [2, 1, 0], item: 'glass_bottle', min_count: 4 },
      ],
    }],
  });
  assert.equal(hrTrial.failed, 0, `auto_crafter_honey_recycler trial failed in WASM: ${JSON.stringify(hrTrial)}`);

  const slimeFarm = eng.call('get_template', { name: 'slime_chunk_farm_lcg' });
  const slRep7 = eng.call('analyze_world_logic', { circuit: slimeFarm, version: 'java_1_21_4' });
  const slCells7 = (slRep7.spawn_cells || []).filter((c) => (c.spawn_classes || []).includes('slime')).length;
  assert.ok(slCells7 > 0, `Slime Chunk Farm with seed=7 must have slime cells > 0, got ${slCells7}`);
  const slRep0 = eng.call('analyze_world_logic', {
    circuit: slimeFarm,
    version: 'java_1_21_4',
    environment: { ...slimeFarm.environment, world_seed: 0 },
  });
  const slCells0 = (slRep0.spawn_cells || []).filter((c) => (c.spawn_classes || []).includes('slime')).length;
  assert.equal(slCells0, 0, `Slime Chunk Farm with seed=0 must have slime cells == 0, got ${slCells0}`);
  console.log('[PASS] Suite 20: Wave 9 (Super-Smelter, Honey Crafter + Bottle Remainders & Java-LCG Slime Chunk Farm) verified in WASM!');

  // 21. Wave 10: 76 Templates (#74 Auto Brewing Station, #75 Diagonal Piston Bolt, #76 3-Slice 1-Wide Multi-Item Sorter) in WASM!
  const brewer = eng.call('get_template', { name: 'auto_brewing_station' });
  const brewTrial = eng.call('run_trials', {
    circuit: brewer,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'auto_brewer_2stage_wasm',
      total_ticks: 860,
      actions: [{ gt: 825, type: 'set_input', port: 'DRAIN', value: 1 }],
      assertions: [
        { at_gt: 858, type: 'container_has_item', pos: [4, 1, 2], item: 'swiftness_potion', min_count: 3 },
      ],
    }],
  });
  assert.equal(brewTrial.failed, 0, `auto_brewing_station trial failed in WASM: ${JSON.stringify(brewTrial)}`);

  const pbolt = eng.call('get_template', { name: 'diagonal_piston_bolt_segment' });
  const boltSim = eng.call('simulate', {
    circuit: pbolt,
    version: 'java_1_21_4',
    ticks: 40,
    schedule: [{ gt: 0, port: 'LAUNCH', value: 1 }],
  });
  assert.equal(boltSim.outputs.ARRIVED, 1, `diagonal_piston_bolt_segment must latch ARRIVED=1 in WASM, got ${JSON.stringify(boltSim.outputs)}`);

  const mis = eng.call('get_template', { name: 'multi_item_sorter_mis_1wide' });
  const misTrial = eng.call('run_trials', {
    circuit: mis,
    version: 'java_1_21_4',
    max_threads: 1,
    trials: [{
      name: 'mis_3slice_wasm',
      total_ticks: 160,
      actions: [],
      assertions: [
        { at_gt: 158, type: 'container_has_item', pos: [0, 2, 2], item: 'diamond', min_count: 1 },
        { at_gt: 158, type: 'container_has_item', pos: [0, 2, 3], item: 'iron_ingot', min_count: 1 },
        { at_gt: 158, type: 'container_has_item', pos: [0, 2, 4], item: 'redstone', min_count: 1 },
        { at_gt: 158, type: 'container_has_item', pos: [0, 3, 6], item: 'cobblestone', min_count: 1 },
      ],
    }],
  });
  assert.equal(misTrial.failed, 0, `multi_item_sorter_mis_1wide trial failed in WASM: ${JSON.stringify(misTrial)}`);
  console.log('[PASS] Suite 21: Wave 10 (76 Templates, 2-Stage Auto Brewing Station, Diagonal Piston Bolt & 3-Slice 1-Wide Multi-Item Sorter) verified in WASM!');

  // 22. Wave 11: 79 Templates (#77 Sculk Catalyst XP Farm, #78 Big Dripleaf Tilt Trap & Head-Lock,
  //     #79 Level-4 Beacon Pyramid & 4-Instrument Note Block Chime Sequencer) in WASM!
  const catFarm = eng.call('get_template', { name: 'sculk_catalyst_xp_farm' });
  const catSim8 = eng.call('simulate', {
    circuit: catFarm,
    version: 'java_1_21_4',
    ticks: 8,
    schedule: [{ gt: 0, port: 'TRIGGER', value: 1 }],
  });
  assert.equal(catSim8.outputs.BLOOM_SEEN, 1, `sculk_catalyst_xp_farm must set BLOOM_SEEN=1 at GT 8 during bloom in WASM, got ${JSON.stringify(catSim8.outputs)}`);
  const catSim24 = eng.call('simulate', {
    circuit: catFarm,
    version: 'java_1_21_4',
    ticks: 24,
    schedule: [{ gt: 0, port: 'TRIGGER', value: 1 }],
  });
  assert.equal(catSim24.outputs.BLOOM_SEEN, 0, `sculk_catalyst_xp_farm must toggle BLOOM_SEEN=0 after 8-GT bloom reset in WASM, got ${JSON.stringify(catSim24.outputs)}`);

  const dlTrap = eng.call('get_template', { name: 'dripleaf_redstone_trap_timer' });
  const dlSim = eng.call('simulate', { circuit: dlTrap, version: 'java_1_21_4', ticks: 25 });
  assert.equal(dlSim.outputs.TILT_SEEN, 1, `dripleaf unlocked lane must set TILT_SEEN=1 in WASM`);
  assert.equal(dlSim.outputs.LOCKED_TILT, 0, `dripleaf head-locked lane must stay LOCKED_TILT=0 in WASM`);

  const beaconTpl = eng.call('get_template', { name: 'beacon_pyramid_chime_sequencer' });
  const beaconWl = eng.call('analyze_world_logic', { circuit: beaconTpl, version: 'java_1_21_4' });
  assert.equal(beaconWl.beacons?.length, 1, `analyze_world_logic must report 1 beacon in WASM`);
  assert.equal(beaconWl.beacons[0].level, 4, `Beacon pyramid must be level 4 in WASM`);
  assert.equal(beaconWl.beacons[0].tint, 'light_blue', `Beacon tint must be light_blue in WASM`);
  const beaconSim = eng.call('simulate', {
    circuit: beaconTpl,
    version: 'java_1_21_4',
    ticks: 80,
    schedule: [{ gt: 0, port: 'CHIME', value: 1 }],
  });
  assert.equal(beaconSim.outputs.DONE, 1, `beacon_pyramid_chime_sequencer must reach DONE=1 in WASM`);
  console.log('[PASS] Suite 22: Wave 11 (Sculk Catalyst Farm, Big Dripleaf Head-Lock & Level-4 Beacon Chime Sequencer) verified in WASM!');

  // 23. Wave 12: 82 Templates (#80 Allay Non-Stackable Item Sorter, #81 Lightning Rod Storm Redirector & 4-Mob Converter,
  //     #82 Sponge 65-Block Drain / Kelp Bubble Elevator / Redstone-Ore BUD / Campfire Lab) in WASM!
  {
    const sorter = eng.call('get_template', { name: 'allay_nonstackable_sorter' });
    const tl80 = eng.call('timeline_open', { circuit: sorter, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl80.timeline_id, gt: 0, action: { type: 'set_input', port: 'CHIME', value: 1 } });
    const st80 = eng.call('timeline_step', { timeline_id: tl80.timeline_id, ticks: 120 });
    assert.ok((st80.outputs?.SORTED_SWORD ?? 0) > 0, `WASM #80 SORTED_SWORD must be > 0, got ${st80.outputs?.SORTED_SWORD}`);
    assert.ok((st80.outputs?.OVERFLOW_OUT ?? 0) > 0, `WASM #80 OVERFLOW_OUT must be > 0, got ${st80.outputs?.OVERFLOW_OUT}`);
    const allayEnt = (st80.entities || []).find(e => e.mob === 'allay');
    assert.ok(allayEnt && allayEnt.held_item === 'iron_sword', `WASM #80 Allay must expose held_item='iron_sword', got ${JSON.stringify(allayEnt)}`);
    eng.call('timeline_close', { timeline_id: tl80.timeline_id });

    const storm = eng.call('get_template', { name: 'lightning_rod_storm_lab' });
    const tl81 = eng.call('timeline_open', { circuit: storm, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl81.timeline_id, gt: 0, action: { type: 'set_input', port: 'STRIKE_TRIG', value: 1 } });
    const st81 = eng.call('timeline_step', { timeline_id: tl81.timeline_id, ticks: 20 });
    assert.equal(st81.outputs?.STRIKE_LATCH, 1, 'WASM #81 Channeling Trident strike must latch STRIKE_LATCH=1');
    assert.ok((st81.entities || []).some(e => e.mob === 'creeper' && e.charged === true), 'WASM #81 Creeper must become charged');
    assert.ok((st81.entities || []).some(e => e.mob === 'witch'), 'WASM #81 Villager must convert to Witch');
    assert.ok((st81.entities || []).some(e => e.mob === 'mooshroom' && e.mooshroom_brown === true), 'WASM #81 Mooshroom must convert to brown');
    eng.call('timeline_close', { timeline_id: tl81.timeline_id });

    const lab = eng.call('get_template', { name: 'sponge_kelp_bud_lab' });
    const tl82 = eng.call('timeline_open', { circuit: lab, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl82.timeline_id, gt: 0, action: { type: 'set_input', port: 'PUSH_SPONGE', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl82.timeline_id, gt: 0, action: { type: 'set_input', port: 'EXTINGUISH', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl82.timeline_id, gt: 0, action: { type: 'set_input', port: 'GROW_KELP', value: 1 } });
    eng.call('timeline_step', { timeline_id: tl82.timeline_id, ticks: 6 });
    eng.call('timeline_edit_at', { timeline_id: tl82.timeline_id, gt: 6, action: { type: 'set_input', port: 'GROW_KELP', value: 0 } });
    eng.call('timeline_step', { timeline_id: tl82.timeline_id, ticks: 2 });
    eng.call('timeline_edit_at', { timeline_id: tl82.timeline_id, gt: 8, action: { type: 'set_input', port: 'GROW_KELP', value: 1 } });
    eng.call('timeline_step', { timeline_id: tl82.timeline_id, ticks: 6 });
    eng.call('timeline_edit_at', { timeline_id: tl82.timeline_id, gt: 14, action: { type: 'set_input', port: 'HARVEST_KELP', value: 1 } });
    eng.call('timeline_step', { timeline_id: tl82.timeline_id, ticks: 4 });
    eng.call('timeline_edit_at', { timeline_id: tl82.timeline_id, gt: 18, action: { type: 'set_input', port: 'HARVEST_KELP', value: 0 } });
    const st82 = eng.call('timeline_step', { timeline_id: tl82.timeline_id, ticks: 16 });
    assert.equal(st82.outputs?.ORE_BUD, 1, 'WASM #82 Zombie stepping on deepslate_redstone_ore must latch ORE_BUD=1');
    assert.equal(st82.outputs?.SPONGE_WET, 1, 'WASM #82 Sponge BFS drain must latch SPONGE_WET=1');
    assert.equal(st82.outputs?.CAMPFIRE_OUT, 1, 'WASM #82 Splash water bottle must latch CAMPFIRE_OUT=1');
    assert.ok(
      (st82.blocks || []).some(b => b.type === 'bubble_column' && b.pos?.[0] === 7 && b.pos?.[2] === 2),
      'WASM #82 Harvested kelp shaft must form upward BubbleColumn!'
    );
    eng.call('timeline_close', { timeline_id: tl82.timeline_id });
    console.log('[PASS] Suite 23: Wave 12 (82 Templates, Allay Non-Stackable Sorter, Lightning Rod 4-Mob Storm Lab & Sponge/Kelp/Ore/Campfire Lab) verified in WASM!');
  }

  // 24. Wave 13: 85 Templates (#83 Nether Blast Chamber, #84 Trial Potions / Breeze / Copper Golem Lab,
  //     #85 Villager Rail / Blue-Ice 2-Seat Boat / Cauldron / Dragon Egg Lab) + 4 Wave 13 RPCs in WASM!
  {
    const blast = eng.call('get_template', { name: 'nether_blast_chamber_lab' });
    const tl83 = eng.call('timeline_open', { circuit: blast, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl83.timeline_id, gt: 0, action: { type: 'set_input', port: 'CHARGE_ANCHOR', value: 1 } });
    eng.call('timeline_step', { timeline_id: tl83.timeline_id, ticks: 8 });
    const bedRes = eng.call('timeline_interact_bed', { timeline_id: tl83.timeline_id, pos: [6, 1, 2] });
    assert.equal(bedRes.exploded, true, 'WASM #83 Nether bed interaction must explode!');
    const ancRes = eng.call('timeline_interact_respawn_anchor', { timeline_id: tl83.timeline_id, pos: [2, 1, 2] });
    assert.equal(ancRes.exploded, false, 'WASM #83 Nether respawn_anchor interaction must NOT explode!');
    const st83 = eng.call('timeline_step', { timeline_id: tl83.timeline_id, ticks: 12 });
    assert.equal(st83.outputs?.ANCHOR_SIGNAL, 3, 'WASM #83 Anchor signal must be 3');
    assert.equal(st83.outputs?.BLAST_LATCH, 1, 'WASM #83 BLAST_LATCH must latch to 1');
    assert.equal(st83.outputs?.BED_DETONATED, 1, 'WASM #83 BED_DETONATED must latch to 1');
    eng.call('timeline_close', { timeline_id: tl83.timeline_id });

    const trial = eng.call('get_template', { name: 'trial_potion_breeze_golem_lab' });
    const tl84 = eng.call('timeline_open', { circuit: trial, version: 'java_26_1' });
    eng.call('timeline_edit_at', { timeline_id: tl84.timeline_id, gt: 0, action: { type: 'set_input', port: 'SPLASH_POTION', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl84.timeline_id, gt: 0, action: { type: 'set_input', port: 'BUILD_GOLEM', value: 1 } });
    eng.call('timeline_step', { timeline_id: tl84.timeline_id, ticks: 6 });
    eng.call('timeline_edit_at', { timeline_id: tl84.timeline_id, gt: 6, action: { type: 'set_input', port: 'KILL_PULSE', value: 1 } });
    const st84 = eng.call('timeline_step', { timeline_id: tl84.timeline_id, ticks: 10 });
    assert.equal(st84.outputs?.STATUE_POSE, 4, 'WASM #84 STATUE_POSE must be 4');
    assert.equal(st84.outputs?.WIND_DEATH_LATCH, 1, 'WASM #84 WIND_DEATH_LATCH must latch to 1');
    assert.equal(st84.outputs?.BREEZE_BULB, 1, 'WASM #84 BREEZE_BULB must latch to 1');
    assert.ok((st84.entities || []).some(e => e.mob === 'copper_golem'), 'WASM #84 must spawn CopperGolem');
    eng.call('timeline_close', { timeline_id: tl84.timeline_id });

    const railLab = eng.call('get_template', { name: 'villager_rail_iceboat_cauldron_lab' });
    const tl85 = eng.call('timeline_open', { circuit: railLab, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl85.timeline_id, gt: 0, action: { type: 'set_input', port: 'LAUNCH_VILLAGER', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl85.timeline_id, gt: 0, action: { type: 'set_input', port: 'LAUNCH_SORT', value: 1 } });
    const init85 = eng.call('timeline_step', { timeline_id: tl85.timeline_id, ticks: 2 });
    const blueBoat = (init85.entities || []).find(e => e.type === 'boat' && e.pos[2] < 7.0);
    assert.ok(blueBoat, 'WASM #85 must have Blue-Ice Boat');
    eng.call('timeline_set_boat_input', { timeline_id: tl85.timeline_id, entity_id: blueBoat.id, thrust: [1.0, 0.0] });
    const eggRes = eng.call('timeline_interact_dragon_egg', { timeline_id: tl85.timeline_id, pos: [14, 2, 3] });
    assert.equal(eggRes.ok, true, 'WASM #85 timeline_interact_dragon_egg must teleport Dragon Egg!');
    const st85 = eng.call('timeline_step', { timeline_id: tl85.timeline_id, ticks: 45 });
    assert.equal(st85.outputs?.BAY_OCCUPIED, 1, 'WASM #85 BAY_OCCUPIED must be 1');
    assert.equal(st85.outputs?.LONG_COAST, 1, 'WASM #85 LONG_COAST must be 1');
    assert.equal(st85.outputs?.EGG_MOVED, 1, 'WASM #85 EGG_MOVED must be 1');
    assert.equal(st85.outputs?.CAULDRON_LVL, 3, 'WASM #85 CAULDRON_LVL must be 3');
    eng.call('timeline_close', { timeline_id: tl85.timeline_id });
    console.log('[PASS] Suite 24: Wave 13 (85 Templates, Nether Blast Chamber, Trial Potions/Breeze/Copper Golem & Villager Rail/Ice Boat/Cauldron/Dragon Egg Labs + 4 RPCs) verified in WASM!');
  }

  // 25. Wave 14: 88 Templates (#86 Pale Garden / Warden / Chorus / Bobber Lab, #87 Wither / 100%-Drop TNT / Dispenser Parity Lab,
  //     #88 Villager Curing / Raid Bell / Scaling Trial Spawner / Vault Lab) + 6 Wave 14 RPCs in WASM!
  {
    assert.equal(tpls.length, 109, `Expected 109 templates in Wave 20 WASM, got ${tpls.length}`);

    // #86 Pale Garden, 3D DDA Wool Corner-Baffle, Warden Sonic Boom, Chorus Harvester & Fishing Bobber
    const pg = eng.call('get_template', { name: 'pale_garden_warden_chorus_lab' });
    const tl86 = eng.call('timeline_open', { circuit: pg, version: 'java_1_21_4' });
    const st86a = eng.call('timeline_step', { timeline_id: tl86.timeline_id, ticks: 6 });
    assert.ok((st86a.outputs?.HEART_SIGNAL ?? 0) >= 12, `WASM #86 HEART_SIGNAL must be >=12, got ${st86a.outputs?.HEART_SIGNAL}`);
    assert.equal(st86a.outputs?.EYEBLOSSOM_OPEN, 1, 'WASM #86 Eyeblossom must open at Overworld night');
    assert.equal(st86a.outputs?.BOBBER_PLATE, 1, 'WASM #86 FishingBobber must depress wooden pressure plate');
    eng.call('timeline_edit_at', { timeline_id: tl86.timeline_id, gt: 6, action: { type: 'set_input', port: 'WOOL_TEST', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl86.timeline_id, gt: 6, action: { type: 'set_input', port: 'POKE_CREAKING', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl86.timeline_id, gt: 6, action: { type: 'set_input', port: 'HARVEST_CHORUS', value: 1 } });
    const st86b = eng.call('timeline_step', { timeline_id: tl86.timeline_id, ticks: 36 });
    assert.equal(st86b.outputs?.WOOL_LEAK, 0, 'WASM #86 1-thick Wool corner-baffle must block Sculk vibration');
    assert.equal(st86b.outputs?.RESIN_FARMED, 1, 'WASM #86 Creaking arrow poke must farm resin_clump');
    assert.ok((st86b.outputs?.CHORUS_COLLECTED ?? 0) > 0, 'WASM #86 Chorus flower must be harvested & collected');
    const crEnt = (st86b.entities || []).find(e => e.mob === 'creaking');
    assert.ok(crEnt, 'WASM #86 Creaking must stay alive after arrow hit');
    const crDmg = eng.call('timeline_damage_mob', { timeline_id: tl86.timeline_id, entity_id: crEnt.id, amount: 20 });
    assert.equal(crDmg.damage_dealt, 0, 'WASM #86 timeline_damage_mob on Creaking must deal 0 HP');
    const bobEnt = (st86b.entities || []).find(e => e.type === 'fishing_bobber' || e.projectile === 'fishing_bobber');
    assert.ok(bobEnt, 'WASM #86 FishingBobber must exist before reel');
    const reelRes = eng.call('timeline_reel_fishing_bobber', { timeline_id: tl86.timeline_id, entity_id: bobEnt.id });
    assert.equal(reelRes.ok, true, 'WASM #86 timeline_reel_fishing_bobber must succeed');
    eng.call('timeline_close', { timeline_id: tl86.timeline_id });

    // #87 Wither Boss Constructor, 100%-Drop TNT Blast Chamber & Dispenser Parity
    const wt = eng.call('get_template', { name: 'wither_tnt_blast_chamber_lab' });
    const tl87 = eng.call('timeline_open', { circuit: wt, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl87.timeline_id, gt: 0, action: { type: 'set_input', port: 'SUMMON_WITHER', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl87.timeline_id, gt: 0, action: { type: 'set_input', port: 'WAX_COPPER', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl87.timeline_id, gt: 0, action: { type: 'set_input', port: 'LAUNCH_FIREWORK', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl87.timeline_id, gt: 0, action: { type: 'set_input', port: 'THROW_XP', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl87.timeline_id, gt: 0, action: { type: 'set_input', port: 'FIRE_TNT', value: 1 } });
    const st87a = eng.call('timeline_step', { timeline_id: tl87.timeline_id, ticks: 12 });
    const witherEnt = (st87a.entities || []).find(e => e.mob === 'wither');
    assert.ok(witherEnt, 'WASM #87 Dispenser must construct Wither boss');
    const wDmg = eng.call('timeline_damage_mob', { timeline_id: tl87.timeline_id, entity_id: witherEnt.id, amount: 40 });
    assert.equal(wDmg.damage_dealt, 0, 'WASM #87 Charging Wither must be invulnerable');
    assert.equal(st87a.outputs?.COPPER_WAXED, 1, 'WASM #87 Honeycomb dispenser must wax copper_block');
    assert.equal(st87a.outputs?.FIREWORK_BURST, 1, 'WASM #87 Firework dispenser must latch FIREWORK_BURST=1');
    const st87b = eng.call('timeline_step', { timeline_id: tl87.timeline_id, ticks: 110 });
    assert.ok((st87b.outputs?.BLAST_DROPS ?? 0) > 0, 'WASM #87 Java 1.21.4 100%-drop TNT must collect cobblestone drops');
    eng.call('timeline_close', { timeline_id: tl87.timeline_id });

    // #88 Villager Curing, Bell Raider Glow, Ominous Bottle Trial Omen & Vault State Machine
    const vr = eng.call('get_template', { name: 'villager_trading_raid_trial_lab' });
    const tl88 = eng.call('timeline_open', { circuit: vr, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl88.timeline_id, gt: 0, action: { type: 'set_input', port: 'SPLASH_WEAKNESS', value: 1 } });
    const st88a = eng.call('timeline_step', { timeline_id: tl88.timeline_id, ticks: 8 });
    assert.equal(st88a.outputs?.VAULT_PULSE, 1, 'WASM #88 Vault proximity activation must latch VAULT_PULSE=1');
    const zvEnt = (st88a.entities || []).find(e => e.mob === 'zombie_villager');
    assert.ok(zvEnt, 'WASM #88 must have ZombieVillager');
    const cureRes = eng.call('timeline_cure_villager', { timeline_id: tl88.timeline_id, entity_id: zvEnt.id, fast_ticks: 20 });
    assert.equal(cureRes.ok, true, 'WASM #88 timeline_cure_villager must succeed after Splash Weakness');
    const bellRes = eng.call('timeline_ring_bell', { timeline_id: tl88.timeline_id, pos: [7, 1, 2] });
    assert.equal(bellRes.glowing_raiders, 4, `WASM #88 timeline_ring_bell must glow 4 raiders, got ${bellRes.glowing_raiders}`);
    const omRes = eng.call('timeline_apply_ominous_bottle', { timeline_id: tl88.timeline_id, amplifier: 1 });
    assert.equal(omRes.effect, 'trial_omen', `WASM #88 Ominous Bottle near Trial Spawner must yield trial_omen, got ${omRes.effect}`);
    const vRes = eng.call('timeline_interact_vault', { timeline_id: tl88.timeline_id, pos: [12, 1, 4], player: 'alex', key_item: 'trial_key' });
    assert.equal(vRes.ok, true, 'WASM #88 timeline_interact_vault must unlock vault');
    assert.equal(vRes.loot?.length, 4, 'WASM #88 vault must schedule 4 loot items');
    const st88b = eng.call('timeline_step', { timeline_id: tl88.timeline_id, ticks: 25 });
    assert.ok((st88b.entities || []).some(e => e.id === zvEnt.id && e.mob === 'villager'), 'WASM #88 Cured ZombieVillager must become Villager');
    const st88c = eng.call('timeline_step', { timeline_id: tl88.timeline_id, ticks: 85 });
    assert.ok((st88c.entities || []).length > 0, 'WASM #88 timeline remains active through Vault loot ejection');
    eng.call('timeline_close', { timeline_id: tl88.timeline_id });
    console.log('[PASS] Suite 25: Wave 14 (88 Templates, Pale Garden/Warden/Chorus/Bobber, Wither/100%-TNT/Dispenser Parity & Villager Curing/Raids/Trial/Vault + 6 RPCs) verified in WASM!');
  }

  // 26. Wave 15: 91 Templates (#89-#91) + 5 New RPCs + Enchanting Table Analysis + Fire/Portal/Anvil/Slime/Turtle/Enderman/Guardian/Crystal in WASM!
  {
    // #89 Nether Portal, Fire/Soul-Fire, Custom Anvil, Undead Helmet/Drowned & Scaffolding Collapse Lab
    const npLab = eng.call('get_template', { name: 'nether_portal_fire_anvil_lab' });
    const tl89 = eng.call('timeline_open', { circuit: npLab, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl89.timeline_id, gt: 0, action: { type: 'set_input', port: 'IGNITE_PORTAL', value: 1 } });
    const st89a = eng.call('timeline_step', { timeline_id: tl89.timeline_id, ticks: 10 });
    assert.equal(st89a.outputs?.PORTAL_STATE, 1, `WASM #89 PORTAL_STATE must be 1 after Fire Charge ignition, got ${st89a.outputs?.PORTAL_STATE}`);
    const ignRes = eng.call('timeline_ignite_block', { timeline_id: tl89.timeline_id, pos: [1, 2, 5] });
    assert.equal(ignRes.ok, true, 'WASM #89 timeline_ignite_block on soul_sand must succeed');
    assert.equal(ignRes.result_kind, 'soul_fire', `WASM #89 timeline_ignite_block on soul_sand must yield soul_fire, got ${ignRes.result_kind}`);
    const piglin = (st89a.entities || []).find(e => e.mob === 'piglin' && !e.is_immune_to_zombification);
    assert.ok(piglin, 'WASM #89 must have a mortal Piglin');
    const immRes = eng.call('timeline_set_mob_immunity', { timeline_id: tl89.timeline_id, entity_id: piglin.id, immune_to_zombification: true });
    assert.equal(immRes.ok, true, 'WASM #89 timeline_set_mob_immunity must succeed');
    eng.call('timeline_edit_at', { timeline_id: tl89.timeline_id, gt: 10, action: { type: 'set_input', port: 'EXTINGUISH_PORTAL', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl89.timeline_id, gt: 10, action: { type: 'set_input', port: 'COLLAPSE_SCAFFOLD', value: 1 } });
    const st89b = eng.call('timeline_step', { timeline_id: tl89.timeline_id, ticks: 24 });
    assert.equal(st89b.outputs?.PORTAL_STATE, 0, 'WASM #89 Portal cascade extinguish must clear PORTAL_STATE to 0');
    eng.call('timeline_close', { timeline_id: tl89.timeline_id });

    // #90 Enchanting Table 15-Shelf Analyzer, Turtle Egg Hatch/Stomp & Enderman Dodge Lab
    const etLab = eng.call('get_template', { name: 'enchanting_turtle_enderman_lab' });
    const wl90 = eng.call('analyze_world_logic', { circuit: etLab, version: 'java_1_21_4' });
    assert.ok(Array.isArray(wl90.enchanting_tables) && wl90.enchanting_tables.length >= 1, 'WASM #90 analyze_world_logic must report enchanting_tables');
    assert.equal(wl90.enchanting_tables[0].valid_bookshelves, 15, `WASM #90 enchanting table must count 15 valid shelves, got ${wl90.enchanting_tables[0].valid_bookshelves}`);
    assert.equal(wl90.enchanting_tables[0].slot_max_levels?.[2], 30, 'WASM #90 15 shelves must yield slot 3 max level 30');
    const tl90 = eng.call('timeline_open', { circuit: etLab, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl90.timeline_id, gt: 0, action: { type: 'set_input', port: 'FIRE_ARROW', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl90.timeline_id, gt: 0, action: { type: 'set_input', port: 'SPLASH_WATER', value: 1 } });
    const st90 = eng.call('timeline_step', { timeline_id: tl90.timeline_id, ticks: 24 });
    assert.equal(st90.outputs?.ENDERMAN_TP, 1, 'WASM #90 Enderman must dodge arrow & trigger ENDERMAN_TP=1');
    const blaze = (st90.entities || []).find(e => e.mob === 'blaze');
    assert.ok(blaze && blaze.health < 20.0, 'WASM #90 Splash Water Bottle must damage Blaze');
    const potRes = eng.call('timeline_throw_potion', { timeline_id: tl90.timeline_id, pos: [14.5, 2.0, 6.5], vel: [0, -0.3, 0], potion: 'water', lingering: false });
    assert.equal(potRes.ok, true, 'WASM #90 timeline_throw_potion must succeed');
    eng.call('timeline_close', { timeline_id: tl90.timeline_id });

    // #91 Fox Berry Harvester, Wolf Skeleton-Flee, Iron Golem Repair, Guardian/Elder Guardian, Slime/Magma Split & End Crystal Lab
    const sfgLab = eng.call('get_template', { name: 'slime_fox_guardian_crystal_lab' });
    const tl91 = eng.call('timeline_open', { circuit: sfgLab, version: 'java_1_21_4' });
    const st91_0 = eng.call('timeline_state', { timeline_id: tl91.timeline_id });
    const golem = (st91_0.entities || []).find(e => e.mob === 'iron_golem');
    assert.ok(golem && golem.crackiness === 'medium', `WASM #91 IronGolem at 40 HP must have crackiness=medium, got ${golem?.crackiness}`);
    const repG1 = eng.call('timeline_repair_iron_golem', { timeline_id: tl91.timeline_id, entity_id: golem.id });
    assert.equal(repG1.ok, true, 'WASM #91 timeline_repair_iron_golem #1 must succeed');
    assert.equal(repG1.crackiness, 'low', `WASM #91 1 iron ingot (40->65 HP) must yield crackiness=low, got ${repG1.crackiness}`);
    const repG2 = eng.call('timeline_repair_iron_golem', { timeline_id: tl91.timeline_id, entity_id: golem.id });
    assert.equal(repG2.ok, true, 'WASM #91 timeline_repair_iron_golem #2 must succeed');
    assert.equal(repG2.crackiness, 'none', `WASM #91 2 iron ingots (40->90 HP) must yield crackiness=none, got ${repG2.crackiness}`);
    const skel = (st91_0.entities || []).find(e => e.mob === 'skeleton');
    const eqRes = eng.call('timeline_equip_mob', { timeline_id: tl91.timeline_id, entity_id: skel.id, item: 'diamond_helmet' });
    assert.equal(eqRes.ok, true, 'WASM #91 timeline_equip_mob must succeed');
    const slime = (st91_0.entities || []).find(e => e.mob === 'slime');
    assert.ok(slime, 'WASM #91 must have size-4 Slime');
    const slDmg = eng.call('timeline_damage_mob', { timeline_id: tl91.timeline_id, entity_id: slime.id, amount: 25 });
    const medSlimes = (slDmg.state?.entities || []).filter(e => e.alive && e.mob === 'slime' && (e.slime_size === 2 || e.max_health === 4));
    assert.ok(medSlimes.length >= 2 && medSlimes.length <= 4, `WASM #91 size-4 Slime kill must split into 2..4 size-2 Slimes, got ${medSlimes.length}`);
    const st91a = eng.call('timeline_step', { timeline_id: tl91.timeline_id, ticks: 105 });
    assert.ok((st91a.outputs?.BERRY_HARVESTED ?? 0) > 0, 'WASM #91 Fox must harvest sweet berries into barrel');
    assert.equal(st91a.outputs?.SKELE_FLED, 1, 'WASM #91 Skeleton must flee Wolf onto pressure plate');
    eng.call('timeline_close', { timeline_id: tl91.timeline_id });
    console.log('[PASS] Suite 26: Wave 15 (91 Templates, Portal/Fire/Anvil/Scaffolding, Enchanting 15-Shelf/Turtle/Enderman, Fox/Wolf/Golem/Slime/Guardian/Crystal + 5 RPCs) verified in WASM!');
  }

  // 27. Wave 16: 94 Templates (#92-#94) + 5 New RPCs + Extended timeline_equip_mob (boots/leather) in WASM!
  {
    // #92 Auto Melon Harvester, 7x5x7 Moss Bonemeal & Hay-Bale Signal Campfire Kitchen
    const mmc = eng.call('get_template', { name: 'auto_melon_moss_campfire_farm' });
    const tl92 = eng.call('timeline_open', { circuit: mmc, version: 'java_1_21_4' });
    const cfAdd = eng.call('timeline_campfire_add_item', { timeline_id: tl92.timeline_id, pos: [12, 2, 2], item: 'beef' });
    assert.equal(cfAdd.ok, true, 'WASM #92 timeline_campfire_add_item must succeed');
    assert.equal(cfAdd.smoke_height, 24, `WASM #92 hay-bale signal campfire smoke_height must be 24, got ${cfAdd.smoke_height}`);
    const cfExt = eng.call('timeline_extinguish_campfire', { timeline_id: tl92.timeline_id, pos: [12, 2, 2] });
    assert.equal(cfExt.ok, true, 'WASM #92 timeline_extinguish_campfire must succeed');
    assert.equal(cfExt.was_lit, true, 'WASM #92 campfire was_lit must be true');
    assert.equal(cfExt.smoke_height, 0, 'WASM #92 extinguished campfire smoke_height must be 0');
    eng.call('timeline_edit_at', { timeline_id: tl92.timeline_id, gt: 0, action: { type: 'set_input', port: 'BONEMEAL_MOSS', value: 1 } });
    const st92 = eng.call('timeline_step', { timeline_id: tl92.timeline_id, ticks: 80 });
    assert.equal(st92.outputs?.CAMPFIRE_TOGGLED, 1, 'WASM #92 CAMPFIRE_TOGGLED must latch to 1');
    assert.ok((st92.outputs?.MELON_HARVESTED ?? 0) > 0, `WASM #92 MELON_HARVESTED must be > 0, got ${st92.outputs?.MELON_HARVESTED}`);
    eng.call('timeline_close', { timeline_id: tl92.timeline_id });

    // #93 Stronghold 12-Frame End Portal, Cured Villager Trading Hall & 4-Crystal Dragon Respawn
    const epLab = eng.call('get_template', { name: 'end_portal_stronghold_trading_hall' });
    const tl93 = eng.call('timeline_open', { circuit: epLab, version: 'java_1_21_4' });
    const st93_0 = eng.call('timeline_step', { timeline_id: tl93.timeline_id, ticks: 4 });
    assert.equal(st93_0.outputs?.FRAME_SIGNAL, 0, 'WASM #93 open frame must read 0');
    const eyeRes = eng.call('timeline_insert_ender_eye', { timeline_id: tl93.timeline_id, pos: [3, 2, 5] });
    assert.equal(eyeRes.ok, true, 'WASM #93 timeline_insert_ender_eye must succeed');
    assert.equal(eyeRes.portal_activated, true, 'WASM #93 12th eye must activate End Portal');
    assert.equal(eyeRes.portal_blocks_created, 9, 'WASM #93 End Portal must create 9 end_portal blocks');
    const vil = (st93_0.entities || []).find(e => e.mob === 'villager' && e.pos[0] < 8.0);
    assert.ok(vil, 'WASM #93 must have Librarian Villager');
    const tr21 = eng.call('timeline_villager_trade', { timeline_id: tl93.timeline_id, entity_id: vil.id, base_price: 32, price_multiplier: 0.05, execute: true });
    assert.equal(tr21.ok, true, 'WASM #93 timeline_villager_trade must succeed');
    assert.equal(tr21.profession, 'librarian', `WASM #93 villager profession must be librarian, got ${tr21.profession}`);
    assert.equal(tr21.effective_price, 26, `WASM #93 Java 1.21.4 price must cap at 1 cure (26), got ${tr21.effective_price}`);
    eng.call('timeline_edit_at', { timeline_id: tl93.timeline_id, gt: 4, action: { type: 'set_input', port: 'DROP_INTO_PORTAL', value: 1 } });
    const st93_end = eng.call('timeline_step', { timeline_id: tl93.timeline_id, ticks: 205 });
    assert.equal(st93_end.outputs?.FRAME_SIGNAL, 15, 'WASM #93 eyed frame must read 15');
    assert.ok((st93_end.end_portal_transfers || []).length >= 1, `WASM #93 end_portal_transfers must be >= 1, got ${JSON.stringify(st93_end.end_portal_transfers)}`);
    assert.equal(st93_end.dragon_respawns, 1, `WASM #93 4-crystal ritual must yield dragon_respawns=1, got ${st93_end.dragon_respawns}`);
    eng.call('timeline_close', { timeline_id: tl93.timeline_id });

    // #94 Powder Snow Leather Boots, Light-12 Snow Melt, Honey Slide, Bed Bounce, Flaming Arrow & Tripwire Disarm
    const fhLab = eng.call('get_template', { name: 'frost_honey_flaming_tripwire_lab' });
    const tl94 = eng.call('timeline_open', { circuit: fhLab, version: 'java_1_21_4' });
    const st94_0 = eng.call('timeline_state', { timeline_id: tl94.timeline_id });
    const bareZ = (st94_0.entities || []).find(e => e.mob === 'zombie' && e.pos[0] < 3.0);
    assert.ok(bareZ, 'WASM #94 must have bare Zombie');
    const eqBoots = eng.call('timeline_equip_mob', { timeline_id: tl94.timeline_id, entity_id: bareZ.id, item: 'leather_boots' });
    assert.equal(eqBoots.ok, true, 'WASM #94 timeline_equip_mob leather_boots must succeed');
    assert.equal(eqBoots.boots, 'leather_boots', `WASM #94 boots must be leather_boots, got ${eqBoots.boots}`);
    assert.equal(eqBoots.leather_armor_pieces, 1, 'WASM #94 leather_armor_pieces must be 1');
    const twBreak = eng.call('timeline_break_tripwire', { timeline_id: tl94.timeline_id, pos: [13, 1, 7], with_shears: false });
    assert.equal(twBreak.ok, true, 'WASM #94 timeline_break_tripwire must succeed');
    assert.equal(twBreak.disarmed, false, 'WASM #94 non-shears break must not be disarmed');
    eng.call('timeline_edit_at', { timeline_id: tl94.timeline_id, gt: 0, action: { type: 'set_input', port: 'MELT_SNOW', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl94.timeline_id, gt: 0, action: { type: 'set_input', port: 'FIRE_TNT_ARROW', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl94.timeline_id, gt: 0, action: { type: 'set_input', port: 'FIRE_CAMPFIRE_ARROW', value: 1 } });
    const st94 = eng.call('timeline_step', { timeline_id: tl94.timeline_id, ticks: 30 });
    assert.equal(st94.outputs?.SNOW_MELTED, 1, 'WASM #94 SNOW_MELTED must latch to 1');
    assert.equal(st94.outputs?.CAMPFIRE_LIT, 1, 'WASM #94 CAMPFIRE_LIT must latch to 1');
    assert.equal(st94.outputs?.TRIPWIRE_TRIPPED, 1, 'WASM #94 TRIPWIRE_TRIPPED must latch to 1');
    eng.call('timeline_close', { timeline_id: tl94.timeline_id });
    console.log('[PASS] Suite 27: Wave 16 (94 Templates, Melon/Moss/Campfire, End Portal/Villager Curing/Dragon Respawn, Powder Snow/Snow Melt/Honey/Bed/Flaming Arrow/Tripwire Disarm + 5 RPCs) verified in WASM!');
  }

  // 28. Wave 17: 97 Templates (#95 Spawner/Disc/Silverfish, #96 Frost Walker/Dripstone/Copper/Jukebox, #97 Nether/Piglin/Armadillo/Ghast/Phantom) + 5 Wave 17 RPCs in WASM!
  {
    assert.equal(tpls.length, 109, `Expected 109 templates in Wave 20 WASM, got ${tpls.length}`);

    // #95 Spawner Cage, Skeleton Music Disc Drop, Charged Creeper Head Parity & Silverfish Swarm
    const spLab = eng.call('get_template', { name: 'spawner_disc_silverfish_arena' });
    const tl95 = eng.call('timeline_open', { circuit: spLab, version: 'java_1_21_4' });
    const spRes = eng.call('timeline_set_spawner_mob', { timeline_id: tl95.timeline_id, pos: [2, 2, 2], mob: 'zombie', delay: 2 });
    assert.equal(spRes.ok, true, 'WASM #95 timeline_set_spawner_mob must succeed');
    assert.equal(spRes.mob, 'zombie', `WASM #95 spawner mob must be zombie, got ${spRes.mob}`);
    eng.call('timeline_edit_at', { timeline_id: tl95.timeline_id, gt: 0, action: { type: 'set_input', port: 'POKE_SILVERFISH', value: 1 } });
    const st95 = eng.call('timeline_step', { timeline_id: tl95.timeline_id, ticks: 32 });
    assert.ok((st95.outputs?.DISC_COLLECTED ?? 0) >= 1, `WASM #95 Skeleton-killed Creeper must drop music disc into Barrel (DISC_COLLECTED>=1), got ${st95.outputs?.DISC_COLLECTED}`);
    assert.equal(st95.outputs?.SWARM_TRIGGERED, 1, 'WASM #95 Damaged Silverfish must shatter infested stone (SWARM_TRIGGERED=1)');
    eng.call('timeline_close', { timeline_id: tl95.timeline_id });

    // #96 Frost Walker Frosted-Ice Melt, Dripstone Growth + Mud->Clay, Copper Oxidation/Scrape, Jukebox Song Timer & Lock
    const fdcLab = eng.call('get_template', { name: 'frost_dripstone_copper_jukebox_lab' });
    const tl96 = eng.call('timeline_open', { circuit: fdcLab, version: 'java_1_21_4' });
    eng.call('timeline_step', { timeline_id: tl96.timeline_id, ticks: 1 });
    eng.call('timeline_edit_at', { timeline_id: tl96.timeline_id, gt: 1, action: { type: 'set_input', port: 'MAKE_MUD', value: 1 } });
    const st96a = eng.call('timeline_step', { timeline_id: tl96.timeline_id, ticks: 11 });
    assert.equal(st96a.outputs?.DRIPSTONE_GREW, 1, 'WASM #96 Dripstone stalactite must grow (DRIPSTONE_GREW=1)');
    assert.equal(st96a.outputs?.MUD_CLAY_UPDATED, 1, 'WASM #96 Water bottle must convert dirt->mud->clay (MUD_CLAY_UPDATED=1)');
    assert.equal(st96a.outputs?.JUKEBOX_PLAYING, 1, 'WASM #96 Playing Jukebox must power lamp (JUKEBOX_PLAYING=1)');
    assert.equal(st96a.outputs?.DISC_SIGNAL, 1, 'WASM #96 music_disc_13 must output comparator 1');
    const sc1 = eng.call('timeline_scrape_copper', { timeline_id: tl96.timeline_id, pos: [12, 1, 7] });
    assert.equal(sc1.ok, true, 'WASM #96 timeline_scrape_copper unwax must succeed');
    assert.equal(sc1.action, 'unwaxed', `WASM #96 1st scrape must unwax, got ${sc1.action}`);
    const sc2 = eng.call('timeline_scrape_copper', { timeline_id: tl96.timeline_id, pos: [12, 1, 7] });
    assert.equal(sc2.action, 'scraped', `WASM #96 2nd scrape must step oxidation down, got ${sc2.action}`);
    const st96b = eng.call('timeline_step', { timeline_id: tl96.timeline_id, ticks: 54 });
    assert.equal(st96b.outputs?.JUKEBOX_PLAYING, 0, 'WASM #96 Jukebox lamp must turn OFF when song ends');
    assert.equal(st96b.outputs?.DISC_SIGNAL, 0, 'WASM #96 Hopper must extract disc after song ends');
    const st96c = eng.call('timeline_step', { timeline_id: tl96.timeline_id, ticks: 174 });
    assert.equal(st96c.outputs?.FROST_MELTED, 1, 'WASM #96 Sunlit frosted_ice must melt back to Water (FROST_MELTED=1)');
    eng.call('timeline_close', { timeline_id: tl96.timeline_id });

    // #97 Nether Hoglin Repel, Piglin vs PiglinBrute, Armadillo Roll-Up & Brush Parity, Ghast Fireball Reflect, Phantom Cat-Flee
    const npLab = eng.call('get_template', { name: 'nether_piglin_armadillo_ghast_arena' });
    const tl97j = eng.call('timeline_open', { circuit: npLab, version: 'java_1_21_4' });
    const tl97b = eng.call('timeline_open', { circuit: npLab, version: 'bedrock_1_21' });
    const st97_0 = eng.call('timeline_state', { timeline_id: tl97j.timeline_id });
    const st97b_0 = eng.call('timeline_state', { timeline_id: tl97b.timeline_id });
    const pig = (st97_0.entities || []).find(e => e.mob === 'piglin');
    const armCalm = (st97_0.entities || []).find(e => e.mob === 'armadillo' && e.pos[0] < 8.5);
    const armCalmBed = (st97b_0.entities || []).find(e => e.mob === 'armadillo' && e.pos[0] < 8.5);
    assert.ok(pig && armCalm && armCalmBed, 'WASM #97 must contain Piglin and calm Armadillo');
    const eqGold = eng.call('timeline_equip_mob', { timeline_id: tl97j.timeline_id, entity_id: pig.id, item: 'golden_boots' });
    assert.equal(eqGold.ok, true, 'WASM #97 timeline_equip_mob golden_boots must succeed');
    assert.equal(eqGold.gold_armor_pieces, 1, `WASM #97 gold_armor_pieces must be 1, got ${eqGold.gold_armor_pieces}`);
    const prov = eng.call('timeline_interact_piglin_trigger', { timeline_id: tl97j.timeline_id, pos: [2, 1, 6], action: 'open_container' });
    assert.equal(prov.ok, true, 'WASM #97 timeline_interact_piglin_trigger must succeed');
    assert.ok((prov.angered_ids || []).includes(pig.id), 'WASM #97 container provocation must anger gold-booted Piglin');
    const brJ = eng.call('timeline_brush_armadillo', { timeline_id: tl97j.timeline_id, entity_id: armCalm.id, brush_durability: 64 });
    const brB = eng.call('timeline_brush_armadillo', { timeline_id: tl97b.timeline_id, entity_id: armCalmBed.id, brush_durability: 64 });
    assert.equal(brJ.durability_cost, 16, `WASM #97 Java brush cost must be 16, got ${brJ.durability_cost}`);
    assert.equal(brB.durability_cost, 13, `WASM #97 Bedrock brush cost must be 13, got ${brB.durability_cost}`);
    const st97a = eng.call('timeline_step', { timeline_id: tl97j.timeline_id, ticks: 30 });
    assert.equal(st97a.outputs?.HOGLIN_REPELLED, 1, 'WASM #97 Hoglin must flee uncharged respawn_anchor (HOGLIN_REPELLED=1)');
    assert.ok((st97a.outputs?.SCUTE_COLLECTED ?? 0) >= 1, 'WASM #97 Brushed scute must enter Barrel');
    assert.equal(st97a.outputs?.PHANTOM_FLED, 1, 'WASM #97 Phantom must flee Cat through Tripwire (PHANTOM_FLED=1)');
    let fb = (st97a.entities || []).find(e => e.projectile === 'large_fireball' || e.type === 'large_fireball');
    for (let k = 0; k < 60 && !fb; k++) {
      const s = eng.call('timeline_step', { timeline_id: tl97j.timeline_id, ticks: 1 });
      fb = (s.entities || []).find(e => e.projectile === 'large_fireball' || e.type === 'large_fireball');
    }
    assert.ok(fb, 'WASM #97 Ghast must fire a LargeFireball');
    const refRes = eng.call('timeline_reflect_fireball', { timeline_id: tl97j.timeline_id, entity_id: fb.id });
    assert.equal(refRes.ok, true, 'WASM #97 timeline_reflect_fireball must succeed');
    assert.equal(refRes.reflected, true, 'WASM #97 fireball must be marked reflected');
    const st97b = eng.call('timeline_step', { timeline_id: tl97j.timeline_id, ticks: 30 });
    const ghastAlive = (st97b.entities || []).some(e => e.mob === 'ghast');
    assert.equal(ghastAlive, false, 'WASM #97 Reflected LargeFireball must kill Ghast');
    eng.call('timeline_close', { timeline_id: tl97j.timeline_id });
    eng.call('timeline_close', { timeline_id: tl97b.timeline_id });
    console.log('[PASS] Suite 28: Wave 17 (97 Templates, Spawner/Disc/Silverfish, Frost Walker/Dripstone/Copper/Jukebox, Nether/Piglin/Armadillo/Ghast/Phantom + 5 RPCs) verified in WASM!');
  }

  // 29. Wave 18: 100-TEMPLATE MILESTONE (#98 Witch/Shulker/Spider/Cake, #99 Nether ZombifiedPiglin/Blaze/Strider, #100 Aquatic/Sniffer/Composter/Enderman/Underwater TNT) + 5 Wave 18 RPCs in WASM!
  {
    assert.equal(tpls.length, 109, `Expected 109 templates in Wave 20 WASM, got ${tpls.length}`);

    // #98 Witch 85% Magic Res + Fire-Res Drink, Shulker Deflection/Peek/Levitation Bullet, Spider Cobweb/Climb & Candle-Cake RPC
    const lab98 = eng.call('get_template', { name: 'witch_shulker_spider_combat_lab' });
    const tl98 = eng.call('timeline_open', { circuit: lab98, version: 'java_1_21_4' });
    const st98_0 = eng.call('timeline_state', { timeline_id: tl98.timeline_id });
    const sh1 = (st98_0.entities || []).find(e => e.mob === 'shulker' && e.pos[0] < 8.5);
    assert.ok(sh1, 'WASM #98 must have closed Shulker');
    eng.call('timeline_edit_at', { timeline_id: tl98.timeline_id, gt: 0, action: { type: 'set_input', port: 'SPLASH_WITCH', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl98.timeline_id, gt: 0, action: { type: 'set_input', port: 'FIRE_SHULKER', value: 1 } });
    const st98a = eng.call('timeline_step', { timeline_id: tl98.timeline_id, ticks: 75 });
    assert.equal(st98a.outputs?.LEVITATION_HIT, 1, 'WASM #98 Open Shulker bullet must levitate Villager into Tripwire');
    const pkRes = eng.call('timeline_set_shulker_peek', { timeline_id: tl98.timeline_id, entity_id: sh1.id, peek: 100 });
    assert.equal(pkRes.ok, true, 'WASM #98 timeline_set_shulker_peek must succeed');
    assert.equal(pkRes.peek, 100);
    assert.equal(pkRes.armor_bonus, 0);
    const cake1 = eng.call('timeline_eat_cake', { timeline_id: tl98.timeline_id, pos: [12, 1, 7] });
    assert.equal(cake1.ok, true, 'WASM #98 timeline_eat_cake must succeed');
    assert.equal(cake1.popped_candle, 'red_candle', `WASM #98 candle_cake must pop red_candle, got ${cake1.popped_candle}`);
    assert.equal(cake1.comparator_signal, 12, `WASM #98 cake signal after 1st bite must be 12, got ${cake1.comparator_signal}`);
    eng.call('timeline_close', { timeline_id: tl98.timeline_id });

    // #99 ZombifiedPiglin 35x10x35 Anger Cascade, Blaze Volley & Snowball, Strider Lava-Walk vs Shivering
    const lab99 = eng.call('get_template', { name: 'nether_gold_blaze_strider_farm' });
    const tl99 = eng.call('timeline_open', { circuit: lab99, version: 'java_1_21_4' });
    const st99_0 = eng.call('timeline_state', { timeline_id: tl99.timeline_id });
    const zp0 = (st99_0.entities || []).find(e => e.mob === 'zombified_piglin');
    assert.ok(zp0, 'WASM #99 must have ZombifiedPiglin');
    const provRes = eng.call('timeline_provoke_zombified_piglins', { timeline_id: tl99.timeline_id, entity_id: zp0.id, anger_ticks: 600 });
    assert.equal(provRes.ok, true, 'WASM #99 timeline_provoke_zombified_piglins must succeed');
    assert.equal(provRes.angered_count, 3, `WASM #99 35x10x35 cascade must anger all 3 Zombified Piglins, got ${provRes.angered_count}`);
    eng.call('timeline_edit_at', { timeline_id: tl99.timeline_id, gt: 0, action: { type: 'set_input', port: 'FIRE_SNOWBALL', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl99.timeline_id, gt: 0, action: { type: 'set_input', port: 'SPLASH_STRIDER', value: 1 } });
    const st99a = eng.call('timeline_step', { timeline_id: tl99.timeline_id, ticks: 85 });
    assert.equal(st99a.outputs?.STRIDER_WALK, 1, 'WASM #99 Lava Strider must walk over lava into Tripwire');
    const blazeEnt = (st99a.entities || []).find(e => e.mob === 'blaze');
    assert.ok(blazeEnt && blazeEnt.health <= 17.01, `WASM #99 Snowball must deal 3 HP to Blaze, got ${blazeEnt?.health}`);
    eng.call('timeline_close', { timeline_id: tl99.timeline_id });

    // #100 Milestone 100: Dolphin, Sniffer, Composter 1.21 Table, Enderman Block Pickup, Sand-Capped Underwater TNT
    const lab100 = eng.call('get_template', { name: 'milestone_100_aquatic_sniffer_tnt_park' });
    const tl100 = eng.call('timeline_open', { circuit: lab100, version: 'java_1_21_4' });
    const st100_0 = eng.call('timeline_state', { timeline_id: tl100.timeline_id });
    const emEnt = (st100_0.entities || []).find(e => e.mob === 'enderman');
    assert.ok(emEnt, 'WASM #100 must have Enderman');
    const emRes = eng.call('timeline_enderman_block', { timeline_id: tl100.timeline_id, entity_id: emEnt.id, action: 'pickup', pos: [6, 1, 6] });
    assert.equal(emRes.ok, true, 'WASM #100 timeline_enderman_block pickup must succeed');
    assert.equal(emRes.held_block, 'grass_block', `WASM #100 Enderman held_block must be grass_block, got ${emRes.held_block}`);
    const compRes = eng.call('timeline_compost_item', { timeline_id: tl100.timeline_id, pos: [9, 1, 5], item: 'pumpkin_pie' });
    assert.equal(compRes.ok, true, 'WASM #100 timeline_compost_item must succeed');
    assert.equal(compRes.chance_pct, 100);
    assert.ok(compRes.level >= 1, `WASM #100 pumpkin_pie must fill composter >= 1, got ${compRes.level}`);
    eng.call('timeline_edit_at', { timeline_id: tl100.timeline_id, gt: 0, action: { type: 'set_input', port: 'BONEMEAL_REEF', value: 1 } });
    eng.call('timeline_edit_at', { timeline_id: tl100.timeline_id, gt: 0, action: { type: 'set_input', port: 'IGNITE_UW_TNT', value: 1 } });
    const st100a = eng.call('timeline_step', { timeline_id: tl100.timeline_id, ticks: 105 });
    assert.ok((st100a.outputs?.COMPOST_LEVEL ?? 0) >= 1, 'WASM #100 COMPOST_LEVEL must be >= 1');
    const stoneLeft = (st100a.blocks || []).some(b => b.pos?.[0] === 14 && b.pos?.[1] === 1 && b.pos?.[2] === 2 && b.type === 'solid');
    assert.equal(stoneLeft, false, 'WASM #100 Sand-capped underwater TNT must break Stone at (14,1,2)');
    eng.call('timeline_close', { timeline_id: tl100.timeline_id });
    console.log('[PASS] Suite 29: Wave 18 100-TEMPLATE MILESTONE (#98 Witch/Shulker/Spider/Cake, #99 ZombifiedPiglin/Blaze/Strider, #100 Aquatic/Sniffer/Composter/Enderman/Underwater TNT + 5 RPCs) verified in WASM!');
  }

  // 30. Wave 19: 103+ Templates (#101 Lingering/Creeper/Evoker/Totem, #102 Bee/Goat/Ravager/Village, #103 Bedrock Cauldron/Bookshelf/Lectern/Pufferfish) + 5 Wave 19 RPCs in WASM!
  {
    assert.ok(tpls.length >= 103, `Expected >= 103 templates in Wave 19 WASM, got ${tpls.length}`);

    // #101 Lingering / DragonFireball / Bottle Breath / Evoker / Totem
    const lab101 = eng.call('get_template', { name: 'lingering_creeper_evoker_arena' });
    const tl101 = eng.call('timeline_open', { circuit: lab101, version: 'java_1_21_4' });
    const st101_0 = eng.call('timeline_state', { timeline_id: tl101.timeline_id });
    const evoker = (st101_0.entities || []).find(e => e.mob === 'evoker');
    const villager = (st101_0.entities || []).find(e => e.mob === 'villager');
    assert.ok(evoker && villager, 'WASM #101 must have Evoker and Villager');
    const dfRes = eng.call('timeline_launch_lingering', { timeline_id: tl101.timeline_id, action: 'throw', kind: 'dragon_fireball', pos: [2.5, 2.5, 4.5], vel: [0, -0.5, 0] });
    assert.equal(dfRes.ok, true);
    eng.call('timeline_step', { timeline_id: tl101.timeline_id, ticks: 6 });
    const botRes = eng.call('timeline_launch_lingering', { timeline_id: tl101.timeline_id, action: 'bottle_breath', pos: [2.5, 1.5, 4.5] });
    assert.equal(botRes.harvested_item, 'dragon_breath', 'WASM #101 bottle_breath must harvest dragon_breath');
    const fangRes = eng.call('timeline_trigger_mob_combat', { timeline_id: tl101.timeline_id, entity_id: evoker.id, action: 'cast_evoker_spell', spell: 'fangs_line', target_pos: [14.5, 1.0, 5.5] });
    assert.equal(fangRes.spawned_ids.length, 16, 'WASM #101 Evoker fangs_line must spawn 16 fangs');
    const totRes = eng.call('timeline_trigger_mob_combat', { timeline_id: tl101.timeline_id, entity_id: villager.id, action: 'equip_totem' });
    assert.equal(totRes.offhand_item, 'totem_of_undying');
    eng.call('timeline_close', { timeline_id: tl101.timeline_id });

    // #102 Beehive Pacification + Goat Ram + Ravager Stun
    const lab102 = eng.call('get_template', { name: 'bee_goat_ravager_village_ranch' });
    const tl102 = eng.call('timeline_open', { circuit: lab102, version: 'java_1_21_4' });
    const hPac = eng.call('timeline_harvest_beehive', { timeline_id: tl102.timeline_id, pos: [1, 2, 5], tool: 'shears', source: 'player' });
    assert.equal(hPac.pacified, true);
    assert.equal(hPac.angered_bees, 0);
    const hDisp = eng.call('timeline_harvest_beehive', { timeline_id: tl102.timeline_id, pos: [4, 2, 5], tool: 'glass_bottle', source: 'dispenser' });
    assert.equal(hDisp.pacified, false);
    assert.equal(hDisp.angered_bees, 0);
    const st102_0 = eng.call('timeline_state', { timeline_id: tl102.timeline_id });
    const rav = (st102_0.entities || []).find(e => e.mob === 'ravager');
    assert.ok(rav, 'WASM #102 must have Ravager');
    const stunRes = eng.call('timeline_trigger_mob_combat', { timeline_id: tl102.timeline_id, entity_id: rav.id, action: 'shield_block_ravager', deterministic_stun: true });
    assert.equal(stunRes.stun_ticks, 40);
    eng.call('timeline_close', { timeline_id: tl102.timeline_id });

    // #103 Bedrock Potion Cauldron vs Java + Chiseled Bookshelf + Lectern
    const lab103 = eng.call('get_template', { name: 'bedrock_cauldron_bookshelf_pufferfish_lab' });
    const tl103b = eng.call('timeline_open', { circuit: lab103, version: 'bedrock_1_21' });
    eng.call('timeline_interact_cauldron', { timeline_id: tl103b.timeline_id, pos: [1, 1, 3], action: 'pour_potion', potion: 'swiftness' });
    eng.call('timeline_interact_cauldron', { timeline_id: tl103b.timeline_id, pos: [1, 1, 3], action: 'pour_potion', potion: 'swiftness' });
    const p3 = eng.call('timeline_interact_cauldron', { timeline_id: tl103b.timeline_id, pos: [1, 1, 3], action: 'pour_potion', potion: 'swiftness' });
    assert.equal(p3.allowed_in_version, true);
    assert.equal(p3.level, 3);
    const dip = eng.call('timeline_interact_cauldron', { timeline_id: tl103b.timeline_id, pos: [1, 1, 3], action: 'dip_arrows', arrow_count: 64 });
    assert.equal(dip.returned_item, 'tipped_arrow_swiftness');
    assert.equal(dip.returned_count, 64);
    eng.call('timeline_close', { timeline_id: tl103b.timeline_id });

    const tl103j = eng.call('timeline_open', { circuit: lab103, version: 'java_1_21_4' });
    const pj = eng.call('timeline_interact_cauldron', { timeline_id: tl103j.timeline_id, pos: [1, 1, 3], action: 'pour_potion', potion: 'swiftness' });
    assert.equal(pj.allowed_in_version, false, 'WASM Java 1.21.4 must reject potion cauldron');
    const bsIn = eng.call('timeline_interact_bookshelf', { timeline_id: tl103j.timeline_id, pos: [6, 1, 2], slot: 4, book: 'book' });
    assert.equal(bsIn.comparator_signal, 5);
    const bsEx = eng.call('timeline_interact_bookshelf', { timeline_id: tl103j.timeline_id, pos: [6, 1, 2], slot: 4 });
    assert.equal(bsEx.comparator_signal, 5, 'WASM Chiseled Bookshelf slot 5 signal must persist on extract');
    eng.call('timeline_interact_bookshelf', { timeline_id: tl103j.timeline_id, pos: [6, 1, 6], lectern_action: 'place_book', page: 1, total_pages: 15 });
    const lecTurn = eng.call('timeline_interact_bookshelf', { timeline_id: tl103j.timeline_id, pos: [6, 1, 6], lectern_action: 'turn_page', page: 8, total_pages: 15 });
    assert.equal(lecTurn.comparator_signal, 8);
    assert.equal(lecTurn.pulsed_2gt, true);
    eng.call('timeline_close', { timeline_id: tl103j.timeline_id });
    console.log('[PASS] Suite 30: Wave 19 (103 Templates, Lingering/DragonBreath/Creeper/Evoker/Totem, Bee/Goat/Ravager/Village, Bedrock Cauldron/Bookshelf/Lectern/Pufferfish + 5 RPCs) verified in WASM!');
  }

  // 31. Wave 20: 106 Templates (#104 Jukebox/Allay/Parrot/Rabbit/Coral, #105 Axolotl/Guardian/Crossbow/Shield/Trident, #106 Swamp/Cocoa/Husk/SnowGolem/Mending) + 5 Wave 20 RPCs in WASM!
  {
    assert.equal(tpls.length, 109, `Expected 109 templates in Wave 20 WASM, got ${tpls.length}`);

    // #104 Jukebox Idle-Torch Fix + Allay Amethyst Duplication + Parrot Mimicry & Cookie (Java vs Bedrock) + Rabbit Raid + Coral Dry
    const lab104 = eng.call('get_template', { name: 'jukebox_allay_parrot_duplicator' });
    const tl104 = eng.call('timeline_open', { circuit: lab104, version: 'java_1_21_4' });
    eng.call('timeline_edit_at', { timeline_id: tl104.timeline_id, gt: 0, action: { type: 'set_input', port: 'PLAY_DISC', value: 1 } });
    const st104_a = eng.call('timeline_step', { timeline_id: tl104.timeline_id, ticks: 6 });
    assert.equal(st104_a.outputs?.JUKEBOX_IDLE_TORCH, 0, 'WASM #104 Playing jukebox must turn idle torch OFF');
    const allay = (st104_a.entities || []).find(e => e.mob === 'allay');
    const parrot = (st104_a.entities || []).find(e => e.mob === 'parrot');
    assert.ok(allay && parrot, 'WASM #104 must have Allay and Parrot');
    assert.equal(allay.allay_dancing, true, 'WASM #104 Allay must dance near playing Jukebox');
    assert.equal(parrot.parrot_dancing, true, 'WASM #104 Parrot must dance near playing Jukebox');
    const dupRes = eng.call('timeline_feed_mob', { timeline_id: tl104.timeline_id, entity_id: allay.id, item: 'amethyst_shard' });
    assert.equal(dupRes.duplicated, true, 'WASM #104 Allay fed amethyst_shard while dancing must duplicate');
    const cookieJ = eng.call('timeline_feed_mob', { timeline_id: tl104.timeline_id, entity_id: parrot.id, item: 'cookie' });
    assert.equal(cookieJ.action, 'killed_by_cookie');
    assert.equal(cookieJ.alive, false, 'WASM #104 Java Parrot fed cookie must die immediately');
    const st104_b = eng.call('timeline_step', { timeline_id: tl104.timeline_id, ticks: 110 });
    assert.equal(st104_b.outputs?.JUKEBOX_IDLE_TORCH, 1, 'WASM #104 Finished jukebox must re-light idle torch');
    assert.equal(st104_b.outputs?.RABBIT_RAID_DETECTED, 1, 'WASM #104 Rabbit must raid carrots');
    assert.equal(st104_b.outputs?.CORAL_DRIED, 1, 'WASM #104 Dry coral must die and trip CORAL_DRIED');
    eng.call('timeline_close', { timeline_id: tl104.timeline_id });

    // #105 Axolotl Bucket + Shield Axe Disable + Crossbow Piercing/Spectral + Impaling/Loyalty Trident
    const lab105 = eng.call('get_template', { name: 'axolotl_guardian_trident_arena' });
    const tl105 = eng.call('timeline_open', { circuit: lab105, version: 'java_1_21_4' });
    const st105_0 = eng.call('timeline_state', { timeline_id: tl105.timeline_id });
    const ax0 = (st105_0.entities || []).find(e => e.mob === 'axolotl');
    const z0 = (st105_0.entities || []).find(e => e.mob === 'zombie');
    assert.ok(ax0 && z0, 'WASM #105 must have Axolotl and Zombie');
    const scRes = eng.call('timeline_bucket_mob', { timeline_id: tl105.timeline_id, action: 'scoop', entity_id: ax0.id });
    assert.equal(scRes.bucket_item, 'axolotl_bucket');
    assert.equal(scRes.variant, 4);
    const relRes = eng.call('timeline_bucket_mob', { timeline_id: tl105.timeline_id, action: 'release', pos: [3.5, 1.1, 6.5], mob_type: 'axolotl', variant: 4 });
    assert.equal(relRes.ok, true);
    const shEq = eng.call('timeline_equip_mob', { timeline_id: tl105.timeline_id, entity_id: z0.id, item: 'shield', shield_raised: true });
    assert.equal(shEq.offhand_item, 'shield');
    const blkHit = eng.call('timeline_damage_mob', { timeline_id: tl105.timeline_id, entity_id: z0.id, amount: 8.0, is_axe: false });
    assert.equal(blkHit.shield_blocked, true);
    assert.equal(blkHit.damage_dealt, 0);
    const axeHit = eng.call('timeline_damage_mob', { timeline_id: tl105.timeline_id, entity_id: z0.id, amount: 8.0, is_axe: true });
    assert.equal(axeHit.shield_disabled_ticks, 100);
    const cbRes = eng.call('timeline_shoot_crossbow', { timeline_id: tl105.timeline_id, pos: [9.5, 1.5, 3.5], vel: [1.0, 0, 0], piercing: 4, spectral: true });
    assert.equal(cbRes.ok, true);
    const trRes = eng.call('timeline_launch_trident', { timeline_id: tl105.timeline_id, pos: [11.5, 1.5, 3.5], vel: [1.0, 0, 0], impaling: 5, loyalty: 3, owner_pos: [11.0, 1.5, 3.5] });
    assert.equal(trRes.ok, true);
    eng.call('timeline_close', { timeline_id: tl105.timeline_id });

    // #106 Cocoa 3x Harvest + XP Mending + Live Biome Switch (Swamp -> Desert melts Snow Golem)
    const lab106 = eng.call('get_template', { name: 'swamp_husk_snowgolem_biome_lab' });
    const tl106 = eng.call('timeline_open', { circuit: lab106, version: 'java_1_21_4' });
    const envRes = eng.call('timeline_set_environment', { timeline_id: tl106.timeline_id, biome: 'swamp', moon_phase: 0, player_pos: [12.6, 1.0, 6.0], player_mending_damage: 10 });
    assert.equal(envRes.ok, true);
    assert.equal(envRes.biome, 'swamp');
    eng.call('timeline_edit_at', { timeline_id: tl106.timeline_id, gt: 0, action: { type: 'set_input', port: 'HARVEST_COCOA', value: 1 } });
    const st106_a = eng.call('timeline_step', { timeline_id: tl106.timeline_id, ticks: 36 });
    assert.equal(st106_a.player_mending_damage, 0, 'WASM #106 7 XP must repair 10 Mending damage');
    assert.equal(st106_a.player_xp_collected, 2, 'WASM #106 Remaining 2 XP must go to player_xp_collected');
    assert.ok((st106_a.outputs?.COCOA_BARREL ?? 0) >= 1, 'WASM #106 Cocoa Barrel must receive 3x cocoa_beans');
    eng.call('timeline_set_environment', { timeline_id: tl106.timeline_id, biome: 'desert' });
    const st106_b = eng.call('timeline_step', { timeline_id: tl106.timeline_id, ticks: 90 });
    const sgAlive = (st106_b.entities || []).some(e => e.alive !== false && e.mob === 'snow_golem');
    assert.equal(sgAlive, false, 'WASM #106 Snow Golem must melt in Desert biome');
    eng.call('timeline_close', { timeline_id: tl106.timeline_id });
    console.log('[PASS] Suite 31: Wave 20 (106 Templates, Jukebox/Allay/Parrot/Rabbit/Coral, Axolotl/Guardian/Crossbow/Shield/Trident, Swamp/Cocoa/Husk/SnowGolem/Mending + 5 RPCs) verified in WASM!');
  }

  // 32. Wave 21: templates #107-#109 and the five new RPCs
  {
    const open = (name) => eng.call('timeline_open', { circuit: eng.call('get_template', { name }), version: 'java_1_21_4' }).timeline_id;
    const step = (timeline_id, ticks) => eng.call('timeline_step', { timeline_id, ticks });
    const mob = (st, kind) => st.entities.find((e) => e.mob === kind && e.alive !== false);

    const t107 = open('equid_camel_tadpole_trader_lab');
    let st = step(t107, 5);
    assert.equal(st.outputs.OUT_DAY_LAMP, 1);
    assert.equal(st.outputs.OUT_NIGHT_LAMP, 0);
    const mount = (kind, action, extra) => eng.call('timeline_mount_action', { timeline_id: t107, entity_id: mob(st, kind).id, action, ...extra });
    assert.equal(mount('horse', 'jump', { power: 1, yaw_deg: -90 }).ok, true);
    assert.equal(mount('camel', 'dash', { power: 1, yaw_deg: -90 }).dash_cooldown, 55);
    const again = mount('camel', 'dash', { power: 1, yaw_deg: -90 });
    assert.equal(again.ok, false);
    assert.ok(again.reason, 'a refused mount action says why');
    assert.equal(mob(st, 'donkey').mob_inventory.slots.length, 2, 'both of the donkey\'s stacks');
    st = step(t107, 60);
    assert.equal(st.outputs.OUT_HORSE_LANDED, 1, 'the horse clears its hurdle');
    assert.equal(st.outputs.OUT_CAMEL_DASHED, 1, 'the camel clears the fence');
    assert.equal(mob(st, 'frog').frog_variant, 0);
    assert.ok(!mob(st, 'tadpole'));
    eng.call('timeline_close', { timeline_id: t107 });

    const t108 = open('open_water_fishing_conduit_bell_rig');
    st = step(t108, 1);
    assert.equal(st.raid_active, true);
    const named = eng.call('timeline_name_mob', { timeline_id: t108, entity_id: mob(st, 'sheep').id, name: 'jeb_' });
    assert.equal(named.easter_egg, 'jeb_');
    const ring = eng.call('timeline_ring_bell', { timeline_id: t108, pos: [9, 1, 9] });
    assert.equal(ring.glowing_raiders, 2);
    assert.equal(ring.reveal_in_gt, 45);
    assert.equal(ring.state.active_bells.length, 1);
    st = step(t108, 46);
    assert.ok(mob(st, 'pillager').glowing_ticks > 0);
    const cast = eng.call('timeline_cast_fishing_rod', { timeline_id: t108, pos: [3.5, 4, 3.5], lure: 3, luck_of_the_sea: 3 });
    let bite = 0;
    for (let i = 0; i < 1500 && !bite; i++) bite = step(t108, 1).entities.find((e) => e.id === cast.entity_id)?.fishing_bite_ticks ?? 0;
    const reel = eng.call('timeline_reel_fishing_bobber', { timeline_id: t108, entity_id: cast.entity_id });
    assert.equal(reel.biting, true);
    assert.equal(reel.in_open_water, true, 'the pond is open water');
    assert.ok(['fish', 'junk', 'treasure'].includes(reel.caught_category) && reel.caught_item);
    assert.ok(!reel.state.entities.some((e) => e.id === cast.entity_id), 'the bobber is gone at once');
    eng.call('timeline_close', { timeline_id: t108 });

    const t109 = open('anvil_grindstone_composter_cauldron_workshop');
    st = step(t109, 20);
    assert.equal(st.outputs.OUT_RAIN_CAULDRON_SS, 3);
    assert.equal(st.outputs.OUT_ROOFED_CAULDRON_SS, 0);
    const book = { item: 'enchanted_book', enchants: [{ id: 'sharpness', level: 5 }] };
    const anvil = eng.call('timeline_use_anvil', { timeline_id: t109, pos: [1, 1, 1], left: { item: 'diamond_sword' }, right: book, creative: true });
    assert.equal(anvil.xp_level_cost, 5);
    assert.deepEqual(anvil.result_enchants, [{ id: 'sharpness', level: 5 }]);
    assert.equal(anvil.anvil_chipped, false, 'creative use never wears the anvil');
    const ground = eng.call('timeline_use_grindstone', { timeline_id: t109, pos: [1, 1, 5], left: { item: 'bow', enchants: [{ id: 'power', level: 2 }, { id: 'vanishing_curse', level: 1 }] } });
    assert.deepEqual(ground.stripped_enchants, [{ id: 'power', level: 2 }]);
    assert.deepEqual(ground.preserved_curses, [{ id: 'vanishing_curse', level: 1 }]);
    assert.ok(step(t109, 400).outputs.OUT_BONEMEAL_CHEST > 0);
    eng.call('timeline_close', { timeline_id: t109 });
    console.log('[PASS] Suite 32: Wave 21 (109 templates, mounts, tadpoles, fishing, bells, name tags, anvil and grindstone RPCs) verified in WASM!');
  }

  // 33. Wave 22: breeding, mules and wandering trader offers
  {
    const blocks = [];
    for (let x = 0; x < 12; x++) for (let z = 0; z < 12; z++) blocks.push({ type: 'stone', pos: [x, 0, z] });
    const open = (entities, version = 'java_1_21_4') => eng.call('timeline_open', { circuit: { name: 'pen', blocks, entities }, version }).timeline_id;
    const mob = (id, kind, x, extra = {}) => ({ type: 'mob', mob: kind, id, pos: [x, 1, 5.5], ...extra });
    const pen = open([mob(1, 'horse', 5.5, { tamed: true }), mob(2, 'donkey', 7.2, { tamed: true })]);
    for (const entity_id of [1, 2]) assert.equal(eng.call('timeline_feed_mob', { timeline_id: pen, entity_id, item: 'golden_carrot' }).action, 'in_love');
    const born = eng.call('timeline_step', { timeline_id: pen, ticks: 70 }).entities;
    assert.ok(born.some((e) => e.mob === 'mule' && e.baby), 'a horse and a donkey have a mule foal');
    assert.ok(born.filter((e) => e.id <= 2).every((e) => e.breed_cooldown > 5900 && !e.in_love_ticks));
    eng.call('timeline_close', { timeline_id: pen });
    for (const [version, count] of [['java_1_21_4', 6], ['java_26_1', 9]]) {
      const camp = open([mob(1, 'wandering_trader', 5.5)], version);
      const { offers } = eng.call('timeline_trader_offers', { timeline_id: camp, entity_id: 1 });
      assert.equal(offers.length, count, version);
      const sale = eng.call('timeline_trader_trade', { timeline_id: camp, entity_id: 1, offer: 0, times: 64 });
      assert.equal(sale.times, offers[0].max_uses);
      assert.equal(sale.state.entities.find((e) => e.id === 1).trader_offers[0].sold_out, true);
      assert.equal(eng.call('timeline_trader_trade', { timeline_id: camp, entity_id: 1, offer: 0 }).ok, false);
      eng.call('timeline_close', { timeline_id: camp });
    }
    console.log('[PASS] Suite 33: Wave 22 (breeding, mules, wandering trader offers) verified in WASM!');
  }

  // 34. Wave 23: llamas, bats, every animal's young, leads, enchanting offers and bulb variants
  {
    const blocks = [];
    for (let x = 0; x < 16; x++) for (let z = 0; z < 12; z++) blocks.push({ type: 'stone', pos: [x, 0, z] });
    const open = (entities, extra = []) => eng.call('timeline_open', { circuit: { name: 'pen', blocks: [...blocks, ...extra], entities }, version: 'java_1_21_4' }).timeline_id;
    const mob = (id, kind, x, extra = {}) => ({ type: 'mob', mob: kind, id, pos: [x, 1, 5.5], ...extra });
    const step = (timeline_id, ticks) => eng.call('timeline_step', { timeline_id, ticks }).entities;
    for (const [kind, food, extra] of [['sheep', 'wheat', {}], ['pig', 'carrot', {}], ['wolf', 'beef', { tamed: true }], ['llama', 'hay_block', { tamed: true }]]) {
      const pen = open([mob(1, kind, 5.5, extra), mob(2, kind, 7.5, extra)]);
      for (const entity_id of [1, 2]) assert.equal(eng.call('timeline_feed_mob', { timeline_id: pen, entity_id, item: food }).action, 'in_love', kind);
      assert.ok(step(pen, 70).some((e) => e.mob === kind && e.baby), kind);
      eng.call('timeline_close', { timeline_id: pen });
    }
    const yard = open([mob(1, 'iron_golem', 4.5, { no_ai: true }), mob(2, 'llama', 7.5, { tamed: true }), mob(3, 'llama', 11, { tamed: true })]);
    assert.equal(eng.call('timeline_leash_mob', { timeline_id: yard, entity_id: 2, holder_id: 1 }).leash_holder, 1);
    assert.equal(step(yard, 6).find((e) => e.id === 3).caravan_head, 2, 'the second llama joins the led one');
    eng.call('timeline_close', { timeline_id: yard });
    const cave = open([mob(1, 'bat', 5.5, { pos: [5.5, 3.1, 5.5] })], [{ type: 'stone', pos: [5, 4, 5] }]);
    assert.ok(!step(cave, 20)[0].bat_flying);
    eng.call('timeline_close', { timeline_id: cave });
    // Recorded from a 1.21.4 client: XpSeed 842320682, no shelves, a diamond sword.
    const { offers } = eng.call('enchanting_offers', { item: 'diamond_sword', xp_seed: 842320682, bookshelves: 0, version: 'java_1_21_4' });
    assert.deepEqual(offers.map((o) => [o.level, o.clue.id, o.clue.level]), [[1, 'sharpness', 1], [2, 'sharpness', 1], [4, 'unbreaking', 1]]);
    console.log('[PASS] Suite 34: Wave 23 (llamas, caravans, bats, breeding, enchanting offers) verified in WASM!');
  }

  // 35. Wave 24: pets and their owner and traders that come by themselves
  {
    const blocks = [];
    for (let x = 0; x < 30; x++) for (let z = 0; z < 30; z++) blocks.push({ type: 'stone', pos: [x, 0, z] });
    const entities = [{ type: 'mob', mob: 'wolf', id: 1, pos: [14.5, 1, 15.5], tamed: true, owner: 'a' }];
    const environment = { player_pos: [3.5, 1, 15.5], trader_spawning: true };
    const { timeline_id } = eng.call('timeline_open', { circuit: { name: 'lawn', blocks, entities, environment }, version: 'java_1_21_4' });
    const pet = (action) => eng.call('timeline_pet_action', { timeline_id, entity_id: 1, action });
    const wolfX = (ticks) => eng.call('timeline_step', { timeline_id, ticks }).entities.find((e) => e.id === 1).pos[0];
    assert.ok(wolfX(200) < 6.6, 'it follows its owner');
    assert.equal(pet('sit').pet_sitting, true);
    eng.call('timeline_set_environment', { timeline_id, player_pos: [13.5, 1, 15.5] });
    assert.ok(wolfX(60) < 6.6, 'told to sit, it stays');
    assert.equal(pet('owner_leaves').owner_offline, true);
    assert.equal(pet('stand').ok, false);
    assert.equal(pet('owner_returns').owner_offline, false);
    let came;
    for (let i = 0; i < 20 && !came?.ok; i++) came = eng.call('timeline_spawn_trader', { timeline_id });
    assert.equal(came.llama_ids.length, 2);
    assert.ok(came.llama_ids.every((id) => came.state.entities.find((e) => e.id === id).leash_holder === came.trader_id));
    assert.equal(came.state.trader_spawning, true);
    eng.call('timeline_close', { timeline_id });
    console.log('[PASS] Suite 35: Wave 24 (pets and their owner, wandering traders) verified in WASM!');
  }

  // Exported dust carries its sides, as the real game shapes it (checked against a 1.21.4 server): a cross, a line, a climb
  {
    const stone = (x, y, z) => ({ type: 'stone', pos: [x, y, z] });
    const dust = (x, y, z) => ({ type: 'dust', pos: [x, y, z] });
    const shape = (b, all) => toMinecraftBlockstate(b, null, (x, y, z) => all.find((q) => q.pos.join() === `${x},${y},${z}`));
    const lone = [stone(0, 0, 0), dust(0, 1, 0)];
    assert.equal(shape(lone[1], lone), 'minecraft:redstone_wire[east=side,north=side,south=side,west=side,power=0]');
    const line = [...lone, stone(1, 0, 0), dust(1, 1, 0)];
    assert.equal(shape(line[1], line), 'minecraft:redstone_wire[east=side,north=none,south=none,west=side,power=0]');
    const climb = [...lone, stone(1, 1, 0), dust(1, 2, 0)];
    assert.equal(shape(climb[1], climb), 'minecraft:redstone_wire[east=up,north=none,south=none,west=side,power=0]');
    const slab = [...lone, { type: 'top_slab', pos: [1, 1, 0] }, dust(1, 2, 0)];
    assert.equal(shape(slab[1], slab), 'minecraft:redstone_wire[east=side,north=none,south=none,west=side,power=0]');
    for (const { name } of eng.call('list_templates').templates ?? eng.call('list_templates')) {
      const c = eng.call('get_template', { name });
      for (const m of exportMcfunctionText(c.circuit ?? c).matchAll(/redstone_wire\[([^\]]*)\]/g)) assert.match(m[1], /^east=\w+,north=\w+,south=\w+,west=\w+,power=\d+$/, name);
    }
    console.log('[PASS] Exported redstone dust points the way it does in the real game');
  }

  // Suite 36: every entity field the engine serialises survives export and import
  {
    const circuit = sampleCircuit();
    const state = engineEntities(eng, circuit);
    const used = new Set(state.flatMap((e) => Object.keys(e)));
    assert.deepEqual([...contractKeys()].filter((k) => !used.has(k)), [], 'add a sample for these fields to python/tests/entity_samples.json');
    for (const c of [circuit, { ...circuit, entities: state }]) {
      for (const [fmt, loaded] of await throughEveryFormat(nbt, c)) assert.deepEqual(differences(eng, c, loaded), {}, fmt);
    }
    assert.deepEqual(gameTagProblems(nbt), []);

    const floor = [0, 1, 2, 3].flatMap((x) => [0, 1, 2, 3].map((z) => ({ pos: [x, 0, z], type: 'solid' })));
    const hunt = () => ({
      blocks: floor,
      entities: [
        { id: 5, type: 'mob', mob: 'squid', pos: [1.5, 1, 1.5] },
        { id: 9, type: 'mob', mob: 'guardian', pos: [2.5, 1, 1.5], guardian_target: 5 },
        { id: 12, type: 'mob', mob: 'villager', pos: [3.5, 1, 0.5], workstation_pos: [3, 0, 2] },
      ],
    });
    const trip = async (c) => (await nbt.parseAnySchematicFile('c.nbt', await exportStructureNbtBytes(c))).entities;
    const alone = hunt();
    alone.entities.shift();
    assert.ok(!('guardian_target' in (await trip(alone))[0]), 'a reference to an entity that is not in the file is dropped');
    const pasted = await trip(mergeCircuits(hunt(), hunt(), 7));
    assert.equal(new Set(pasted.map((e) => e.id)).size, 6);
    for (const hunter of pasted.filter((e) => e.mob === 'guardian')) {
      const prey = pasted.find((e) => e.id === hunter.guardian_target);
      assert.deepEqual([prey.mob, hunter.pos[0] - prey.pos[0]], ['squid', 1], 'each copy keeps its own links');
    }
    assert.deepEqual(pasted.filter((e) => e.workstation_pos).map((e) => e.workstation_pos), [[3, 0, 2], [13, 0, 2]]);
    console.log(`[PASS] Suite 36: all ${used.size} entity fields survive every schematic format in both directions`);
  }

  // Suite 37: water around a fence, a crafter's direction, silent levers and a parrot that follows its owner
  {
    const floor = (n) => Array.from({ length: (2 * n + 1) ** 2 }, (_, i) => ({ type: 'solid', pos: [(i % (2 * n + 1)) - n, 0, Math.floor(i / (2 * n + 1)) - n] }));
    const play = (blocks, ticks, more = {}) => {
      const { circuit = {}, ...rest } = more;
      const r = eng.call('simulate', { circuit: { name: 'wave25', version: 'java_1_21_4', blocks: [...floor(8), ...blocks], inputs: [], outputs: [], ...circuit }, ticks, ...rest });
      const at = (x, y, z) => r.final_circuit.blocks.find((b) => b.pos.join() === `${x},${y},${z}`);
      return { r, at };
    };
    const river = play([{ type: 'water', level: 0, pos: [0, 1, 0] }, { type: 'oak_fence', pos: [1, 1, 0] }], 60);
    assert.ok(!river.at(1, 1, 0).waterlogged && river.at(2, 1, 0).level === 4, 'flowing water goes around a fence');

    const lever = { type: 'lever', attached: 'down', pos: [0, 1, 0] };
    const sensor = { type: 'sculk_sensor', pos: [3, 1, 0] };
    const circuit = { inputs: [{ name: 'A', pos: [0, 1, 0], kind: 'digital' }] };
    const schedule = [{ tick: 4, port: 'A', value: 1 }];
    const power = (silent_inputs) => play([lever, sensor], 12, { circuit, schedule, silent_inputs }).at(3, 1, 0).power || 0;
    assert.ok(power(false) > 0 && power(true) === 0, 'a sculk sensor does not hear a silent lever');

    const parrot = { id: 1, type: 'mob', mob: 'parrot', pos: [-4.5, 1, 0.5], vel: [0, 0, 0], parrot_tamed: true, owner: 'a' };
    const flown = play([], 40, { circuit: { entities: [parrot], environment: { player_pos: [4.5, 1, 0.5] } } }).r.final_circuit.entities[0].pos;
    assert.ok(flown[0] > -3 && flown[1] > 1.5, 'a tamed parrot flies to its owner');
    console.log('[PASS] Suite 37: water, silent levers and parrots as recorded in the real game');
  }

  console.log('ALL WASM + BROWSER NBT CHECKS PASSED!');
}

main().catch((err) => {
  console.error('TEST FAILED:', err);
  process.exit(1);
});
