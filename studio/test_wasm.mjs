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
} from './nbt.js';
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
  assert.ok(ping.features.includes('compiled_jit'));
  assert.ok(ping.features.includes('storage_tech'));
  const tpls = eng.call('list_templates');
  assert.ok(tpls.length >= 40, `Expected >=40 templates, got ${tpls.length}`);
  assert.ok(ping.features.includes('farm_entities'));
  assert.ok(ping.features.includes('auto_crafter'));
  console.log(`[PASS] ping v${ping.version} | ${tpls.length} templates loaded in WASM`);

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

  // 3. Compiled Redstone JIT inside WASM
  const pipe = eng.call('get_template', { name: 'cpu_pipeline_32' });
  const jComp = eng.call('jit_compile', { circuit: pipe });
  assert.equal(jComp.compiled, true);
  assert.ok(jComp.node_count > 10 && jComp.collapsed_dust > 20);
  const t0 = performance.now();
  const jStep = eng.call('jit_step', { jit_id: jComp.jit_id, inputs: { A: 1 }, ticks: 50000 });
  const elapsedMs = Math.max(0.1, performance.now() - t0);
  const wasmJitTps = 50000 / (elapsedMs / 1000);
  assert.equal(jStep.gt, 50000);
  assert.equal(jStep.outputs.OR_OUT, 1);
  eng.call('jit_close', { jit_id: jComp.jit_id });
  console.log(`[PASS] WASM Compiled JIT on cpu_pipeline_32: ${(wasmJitTps / 1e6).toFixed(2)}M TPS (${jComp.collapsed_dust} dust collapsed)`);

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
  assert.equal(cv.entries.length, 8);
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
  console.log(`[PASS] WASM SAT Proof + 8-Version Matrix + Hill-Climb (${hc.initial_metrics.volume} -> ${hc.best_metrics.volume} vol)`);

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
  console.log('ALL WASM + BROWSER NBT CHECKS PASSED!');
}

main().catch((err) => {
  console.error('TEST FAILED:', err);
  process.exit(1);
});
