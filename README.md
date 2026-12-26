<h1 align="center">RSEngineMC</h1>

<p align="center">
  <strong>A multi-version Minecraft redstone &amp; 3D physics studio: WebAssembly 3D IDE,<br />
  time-travel &amp; causal debugger, 10.8M TPS compiled JIT, formal verifier, and hill-climber.</strong>
</p>

<p align="center">
  <a href="#project-layout"><img src="https://img.shields.io/badge/Core-Rust%20%2B%20WASM%20(Zero%20Deps)-orange" alt="Rust and WebAssembly core, zero dependencies" /></a>
  <a href="#verified-against-the-real-game"><img src="https://img.shields.io/badge/Minecraft-Java%20Beta%201.7.3%20%E2%86%92%201.21.4%20%2B%20Bedrock-brightgreen" alt="Minecraft Java Beta 1.7.3 to 1.21.4 plus Bedrock" /></a>
  <a href="#benchmarks"><img src="https://img.shields.io/badge/Compiled%20JIT-10.8M%20TPS%20(4%2C421x)-blueviolet" alt="Compiled JIT 10.8 million TPS" /></a>
  <a href="#mcp-server-for-ai-agents"><img src="https://img.shields.io/badge/MCP%20Server-27%20Agent%20Tools-blue" alt="MCP server with 27 agent tools" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="MIT License" /></a>
</p>

<p align="center">
  <a href="#live-demo">Demo</a> ·
  <a href="#rsenginemc-studio">3D Studio</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#verified-against-the-real-game">Verification</a> ·
  <a href="#capabilities">Capabilities</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#mcp-server-for-ai-agents">MCP server</a> ·
  <a href="#project-layout">Layout</a>
</p>

<p align="center">
  <a href="https://github.com/jackulau/rsenginemc/blob/main/media/demo_minecraft_1_21_4.mp4">
    <img src="media/demo_minecraft_1_21_4.gif" alt="Redstone circuits being verified live inside a real Minecraft Java 1.21.4 window" width="640" />
  </a>
</p>

<p align="center">
  <sub>Real footage from a Minecraft Java 1.21.4 client, checked live against the Rust engine.</sub>
</p>

---

## Live demo

**100% real in-game footage**, recorded from an official Minecraft Java 1.21.4 client connected to a live Mojang `server-1.21.4.jar`. It shows real redstone particles, piston animations, lectern comparator math, Copper Bulb toggling, and 2-game-tick sticky-piston block spitting, all verified live against the Rust engine: **12/12 circuits, 51/51 vectors and sequential steps, 100% match**.

<p align="center">
  <a href="https://github.com/jackulau/rsenginemc/blob/main/media/demo_minecraft_1_21_4.mp4"><strong>Watch the full 55 s recording (1280×762 MP4)</strong></a>
  &nbsp;·&nbsp;
  <a href="https://raw.githubusercontent.com/jackulau/rsenginemc/main/media/demo_minecraft_1_21_4.mp4">Direct MP4 download</a>
  &nbsp;·&nbsp;
  <a href="media/demo_minecraft_1_21_4_preview.png">Full-resolution screenshot</a>
</p>

The recording runs through six acts:

| Act | Circuit | What happens on screen |
| :---: | :--- | :--- |
| **1** | `xor_bulky` → compact XOR | **Rust hill-climbing compaction.** Shrinks bounding-box volume by 60% (`180 → 72`) and lowers worst-case latency (`10 → 6 GT`) while preserving formal DPLL SAT equivalence and zero glitches, then exhaustively verifies all 4 input vectors live in Minecraft 1.21.4. |
| **2** | `not_gate` | **Physical in-world actor.** An optional Mineflayer `RedstoneAgent` right-clicks the lever (`bot.activateBlock`) while the headed player watches the torch and lamp invert. |
| **3** | `analog_subtractor` | **0..15 analog comparator subtractor.** Real lectern writable-book pages drive exact `Y = max(0, A - B)` wire signal strengths. |
| **4** | `slime_honey_pusher` | **Slime + honey + obsidian piston contraption.** A sticky piston drags slime and cargo along an obsidian track while the adjacent honey stays put. |
| **5** | `copper_bulb_tff` | **Minecraft 1.21 Copper Bulb T-flip-flop.** A single-block stateful toggle, verified across consecutive rising-edge pulses. |
| **6** | `sticky_piston_tff` | **Exact Java 2-GT sticky-piston block spitting.** A deterministic 1-redstone-tick (2-GT) pulse spits and retrieves a Redstone Block in real time. |

> [!IMPORTANT]
> **Headed verification policy.** Every Minecraft ground-truth path (`cli.py mc-verify`, `examples/demo_headed_minecraft.py`, `examples/live_ingame_director.py`, `rs_mc_verify_ground_truth`, and Studio `/api/mc/verify`) **requires** a real rendered Minecraft client player connected to the server, and refuses to run headless.

---

## RSEngineMC Studio

Launch the interactive 3D browser debugging IDE locally with **`python cli.py studio`** (or host [`studio/`](studio) statically — works in **Chrome, Firefox, and Safari** powered 100% client-side by the `317 KB` gzipped zero-dependency `studio/rsforge.wasm` core).

<table>
  <tr>
    <td width="50%" align="center">
      <a href="media/studio_minecraft_gatehouse.png"><img src="media/studio_minecraft_gatehouse.png" alt="RSEngineMC Studio rendering a working Minecraft 2x2 Sticky Piston Gatehouse with official Minecraft 1.21.4 textures, quick-drop bar, and live passing trials" width="100%" /></a><br />
      <sub><strong>All 1,087 Minecraft 1.21.4 Blocks, Official Textures &amp; Quick-Drop Tests</strong> (Daylight Mode)</sub>
    </td>
    <td width="50%" align="center">
      <a href="media/studio_block_browser.png"><img src="media/studio_block_browser.png" alt="RSEngineMC Studio searchable Creative Block Browser displaying all 1,087 Minecraft 1.21.4 blocks with official Mojang textures and resource pack loader" width="100%" /></a><br />
      <sub><strong>Searchable 1,087-Block Creative Browser &amp; Resource Pack Loader</strong> (<code>B</code>)</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="media/studio_impulsesv_sorter.png"><img src="media/studio_impulsesv_sorter.png" alt="RSEngineMC Studio showing ImpulseSV item sorter with official Minecraft 1.21.4 textures, wall-climbing redstone wire, and hopper lock indicator" width="100%" /></a><br />
      <sub><strong>Storage-Tech ImpulseSV Item Sorter &amp; Wall-Climbing Dust</strong> (Daylight Mode)</sub>
    </td>
    <td width="50%" align="center">
      <a href="media/studio_build_to_code.png"><img src="media/studio_build_to_code.png" alt="RSEngineMC Studio live Build-to-Code tab converting Compact XOR Gate into readable Python, Plain English, JS, Verilog, and Build DSL with clickable Signal Flow" width="100%" /></a><br />
      <sub><strong>Live Build-to-Code Decompiler &amp; Signal Flow</strong> (Plain, Python, JS, Verilog, DSL)</sub>
    </td>
  </tr>
</table>

| Studio Feature | What it gives you |
| :--- | :--- |
| **All 1,087 Minecraft 1.21.4 Blocks & Official Textures** | Universal lossless engine support for every Minecraft 1.21.4 block (`Block::Custom` with exact slab/stair/stained-glass/glazed-terracotta/immovable physics semantics) and authentic 3D shapes (stairs, slabs, fences, walls, glass panes, iron bars, lanterns, cross plants, logs, pistons, diodes, hoppers, lecterns, sculk). Auto-streams official Mojang 1.21.4 textures from your local client jar via `cli.py studio`, accepts drag-and-drop **`.zip` / `.jar` Resource Packs** in the browser, and includes a full 1,087-block procedural fallback when offline. Press **`B`** to open the searchable Creative Block Browser. |
| **Quick-Drop Builds + Instant Simulation & Tests** | Drag-and-drop any **`.litematic`**, **`.schem` (v2/v3)**, legacy MCEdit **`.schematic`**, Vanilla Structure **`.nbt`**, **`.mcfunction`**, or **`.json`** build directly onto the viewport (hold **`Shift`** to merge/paste beside the current world). Auto-detects levers, buttons, lecterns, lamps, copper bulbs, and storage containers, auto-generates a tailored test suite, and puts 1-click **`Drop build`**, **`Simulate`**, and **`Run tests`** right on the HUD. |
| **Build-to-Code Decompiler** | Converts any 3D Minecraft build or redstone circuit into human-readable **Plain English pseudocode**, **executable Python**, **JavaScript**, **synthesizable Verilog HDL**, and grouped 3D-box-merged **CircuitBuilder Python DSL** — live in the Studio **`Code`** tab as you build, via `python cli.py decompile`, or via MCP `rs_decompile_circuit`. Automatically identifies combinational logic (Quine-McCluskey minimized), 0..15 analog formulas, T-Flip-Flops, SR/D-Latches, clocks, piston mechanics, and storage pipelines, with clickable Signal Flow steps that focus each block in 3D. |
| **Time-Travel, Git Branching & Causal Backtrace** | Sparse-keyframe scrubbing forward and backward (`0.24 ms` avg seek across 200 GT), automatic git-style timeline branching when editing the past, a **Phases 0–5 Sub-Tick Micro-Step Drawer**, and **"Why Did This Fire?"** — click any block to illuminate 3D causal arcs back to its root cause. |
| **Compiled Static Signal-Graph JIT** | Compiles static dust & conductor networks into a flat-array 64-slot `u64` bitmask circular timing wheel (`tzcnt` event skipping), verified bit-exact against the 3D voxel simulator at **10.8M+ TPS** native and **51.8M+ TPS** in WebAssembly. |
| **Storage-Tech Fidelity** | Slot-accurate 5/9/27-slot inventories, exact stack-size comparator math (`1`, `16`, `64`, Crafter locked slots), Shulker Box non-nesting & piston-break drop, filter-aware hopper pickup/push/pull, live pixel-art slot inspector, item dropper, and built-in **ImpulseSV Item Sorter**, **Unstackable Sorter**, and **Shulker Loader** templates. |
| **Visual-Block & Code Parallel Trials** | Build test suites with Scratch-style visual action/assertion blocks or JSON, run trials in parallel across CPU cores (or browser Web Workers), and **click any failing trial to teleport Time-Travel straight to its exact `fail_gt`**. |
| **In-Browser AI Verify, Compaction & Live MC** | Run Truth Table, DPLL SAT Proof, Hazard Scan, Tileability Proof, **8-Version Compatibility Diff** (3D block highlights), **In-Browser Hill-Climbing Compaction** with Before/After toggle, and 1-click **Paste / Verify in Real Headed Minecraft 1.21.4**. |
| **X-Ray Cutaway & Camera Spline Video Editor** | Y-layer slicing, independent opacity sliders (Solid / Containers / Redstone), Signal Strength (`0–15`) HUD labels, Catmull-Rom camera keyframes, and deterministic `.webm` cutaway video recording straight from the viewport. |

---

## What's inside

**RSEngineMC** (package `rsforge`) pairs a zero-dependency Rust simulation core (compiled to both native multi-core and WebAssembly) with everything builders and AI agents need to design, debug, prove, compact, and ship a redstone circuit.

| Component | What it does |
| :--- | :--- |
| **Rust + WASM core** | Zero-dependency 4-phase game-tick physics engine, Time-Travel/Causal debugger, Compiled JIT, multi-core parallel trials, Storage-Tech inventories, verifiers, and hill-climbers (`317 KB` gzipped `rsforge.wasm`) |
| **3D Browser Studio** | Zero-build-step Three.js WebGL2 IDE (`studio/`) with drag-and-drop `.litematic`/`.schem`/`.nbt`, Time-Travel dock, Visual-Block Trials, X-Ray Video Editor, and Headed MC bridge |
| **Python SDK** | Fluent `CircuitBuilder` DSL, persistent RPC client (`RedstoneEngine`), and pure-Python `.litematic` / `.schem` / `.nbt` I/O |
| **MCP server** | 26-tool Model Context Protocol server for AI agents (including `.litematic` import/export, JIT benchmark, parallel trials, and causal backtrace) |
| **Headed Minecraft verifier** | Live ground-truth checks in a real rendered Java 1.21.4 window, with a Spectator camera director and an optional Mineflayer in-world actor |
| **MuJoCo bridge** | MJCF compiler and closed-loop 3D physics co-simulation |

**Coverage**

- **Versions:** all major Minecraft eras as eight profiles, from Java Beta 1.7.3 through Java 1.21 Experimental, plus Bedrock Edition 1.21 (`java_beta_1_7`, `java_1_5`, `java_1_8`, `java_1_11`, `java_1_16`, `java_1_21`, `java_1_21_exp`, `bedrock_1_21`).
- **Blocks & Storage:** full catalog of real Minecraft blocks, 5/9/27-slot container inventories, Shulker Boxes, and 33 built-in verified templates.
- **3D world physics:** gravity, fluids, TNT explosions, items, minecarts, and wireless Sculk sensors.

---

## Benchmarks

Measured on Windows 11 (32 CPU cores, `rustc 1.99.0 --release`, `node v24.20.0`, `Python 3.14`):

| Benchmark | Workload | Measured Result |
| :--- | :--- | :--- |
| **Native Compiled Redstone JIT** (`cli.py jit-bench`) | `cpu_pipeline_32` (39 nodes, 36 dust collapsed, active 8-GT input switching, 100K GT) | **10.81M TPS** (`4,421×` vs voxel sim, `540,300×` real-time MC, **Bit-Exact 5/5**) |
| **WebAssembly Compiled JIT** (`node studio/test_wasm.mjs`) | `cpu_pipeline_32` inside `studio/rsforge.wasm` (50K GT burst) | **15M–72M TPS** (`961 KB` raw / `317 KB` gzipped zero-dep WASM) |
| **Multi-Core Parallel Logic Trials** (`run_trials`, 32 threads) | 128 parallel `xor_gate` trials × 40 GT | **128 / 128 PASS in 147.6 ms** (`34,680` effective voxel TPS) |
| **Multi-Core Storage-Tech Trials** (`run_trials`, 32 threads) | 64 parallel `impulsesv_item_sorter` trials × 80 GT (falling items + 5-slot hopper filters) | **64 / 64 PASS in 238.5 ms** (`21,471` effective physics TPS) |
| **Deterministic Time-Travel Seek** (`timeline_seek`) | Random backward/forward seeks across 200 GT (incl. full JSON-RPC snapshot) | **0.24 ms avg** (`4,000+` seeks/sec) |
| **Formal Hill-Climb Compaction** (`rsforge bench`) | `xor_bulky` → SAT-verified compact XOR (`486` evals) | **1.21 s** (`180 → 72` vol, `10 → 6 GT`, `87 → 35` blocks) |
| **Exhaustive Verification Throughput** (`rsforge bench`) | 2,000 full 4-vector XOR truth-table + DRC verifications | **877 full verifications / sec** (`2.28 s`) |

---

## Verified against the real game

Every redstone and mechanical rule in the Rust core (`engine/src/`) has been differentially cross-checked against **8 official Mojang server binaries**.

| Suite | Checked against | Result |
| :--- | :--- | :--- |
| **Multi-version & Bedrock quirk matrix**<br />`examples/multi_version_quirk_suite.py` | Java `1.7.10`, `1.8.9`, `1.12.2`, `1.16.5`, `1.20.4`, `1.21.4`, `1.21.4 + redstone_experiments`, and Windows Bedrock Dedicated Server (`bedrock_1_21`) | **367 / 367**<br />100% |
| **Vanilla 1.21.4 quirk torture suite**<br />`examples/vanilla_quirk_suite.py` | Official Mojang `server-1.21.4.jar`: conductivity, strong/weak power, diodes, climb-bending, QC/BUD, comparators, pistons, observers, copper bulbs | **101 / 101**<br />100% |
| **Randomized 3D differential fuzzer**<br />`examples/differential_fuzzer.py` | 210 randomized multi-layer 3D static, dynamic, and chaos circuits vs. live Mojang 1.21.4 | **210 / 210**<br />13,754 voxels, 0 mismatches |
| **Rust core release unit tests**<br />`cargo test --release` | 4-phase tick physics, Time-Travel/Branching/Causal, Compiled JIT, Parallel Trials, Storage-Tech, SAT, FSM, LTL-B, tileability, hill-climbing, TNT cannon, cross-version and Bedrock quirks | **20 / 20** pass (`0.74 s`) |
| **WebAssembly + Browser `.litematic`/`.schem` suite**<br />`node studio/test_wasm.mjs` | WASM Time-Travel, Branching, Causal, JIT, Storage-Tech Trials, SAT, Hill-Climb, `.litematic` inventory round-trip + live simulation | **6 / 6** pass |
| **Python SDK, `.litematic`, Studio, MCP, MuJoCo & headed-guard suite**<br />`python/tests/test_suite.py` | DSL, `.litematic`/`.schem` I/O, Studio HTTP/WASM bridge, 26-tool MCP JSON-RPC, MuJoCo CartPole redstone brain, headed verification enforcement | **17 / 17** pass (`5.54 s`) |

---

## Capabilities

### Faithful multi-version mechanics

The complete technical specification is in [MECHANICS.md](MECHANICS.md).

| Area | Modeled behavior |
| :--- | :--- |
| **Tick engine** | Exact 4-phase 20 Hz game tick with Phase 0–5 sub-tick event logging & causal parent attribution: scheduled tile ticks (`-3`, `-2`, `-1`, `0`) → block events (pistons) → block entities (`MovingPiston` B36, hoppers) → world physics |
| **Power** | Strong vs. weak vs. wire power (`0..15`); dust auto-connection, dot, and cross; Target Block redirection; solid wire cutting; Glass / Top Slab / Glowstone / Copper Bulb upward-only diodes and climb-bending rules across versions |
| **Pistons** | Sticky-piston 1-RT (2-GT) block spitting and pull-back; quasi-connectivity (QC) and BUD; 12-block push limit; slime and honey non-sticking structures; obsidian immovability; glazed terracotta push-only non-stick; Java vs. Bedrock movable tile entities and soft inversion |
| **Storage-Tech** | Slot-accurate 5/9/27-slot inventories (Hoppers, Droppers, Barrels, Chests, Furnaces, Crafters, Shulker Boxes); exact `1`/`16`/`64` stack-size comparator math & Crafter disabled slots; Shulker Box non-nesting & piston-break item drop; filter-aware hopper entity pickup |
| **Comparators & Components** | Compare & subtract modes; version-accurate side-input rules; Copper Bulbs (1.21); repeater locking & pulse lengthening; torch burnout (8 toggles in 60 GT); lamp 4-GT turn-off lag; observers (BlockState-only detection, silent clear on piston pull); instant 9-block powered/activator rails |

### Formal verification engines

| # | Engine | Entry point | What it proves |
| :---: | :--- | :--- | :--- |
| 1 | **Exhaustive combinational & analog (`0..15`) verifier** | `verify_truth_table` | Checks every input vector against expressions like `S = A ^ B; C = A & B` or `Y = sub(A, B)` (all 256 pairs), enforcing steady-state convergence, zero torch burnout, and DRC |
| 2 | **Symbolic static netlist + DPLL SAT prover** | `verify_symbolic_sat` | Builds a Tseitin CNF miter to mathematically prove equivalence across all 2<sup>N</sup> inputs |
| 3 | **Sequential FSM reachability model checker** | `verify_fsm` | Explicit-state BFS over canonical state hashes for T-flip-flops, latches, and counters |
| 4 | **Bounded temporal logic (LTL-B) & physics verifier** | `verify_temporal`<br />`verify_physics` | `Always`, `NeverBoth`, `Eventually`, `StableAfter`, `NoBurnout`, `ClockPeriod`, and 3D coordinate/entity assertions |
| 5 | **Glitch & transition hazard analyzer** | `verify_hazards` | Exhaustively checks input transitions for static-0, static-1, and dynamic glitches |
| 6 | **Tileability formal crosstalk verifier** | `verify_tileable` | Instantiates 3 adjacent slices at any stride `(dx, dy, dz)` and proves zero collision and zero signal/QC leakage |
| 7 | **Cross-version & Bedrock race verifier** | `verify_cross_version`<br />`verify_bedrock_determinism` | Verifies compatibility across all 8 eras and randomized Bedrock piston update orders |

### Hill-climbing & automated compaction

- **Compaction:** smooth continuous fitness shaping that transitions onto a **verified manifold** (`score >= 10,000`) to minimize bounding-box volume, worst-case latency (GT), component count, and glitch count, with optional tileability enforcement and Pareto frontier tracking.
- **TNT cannon optimizer** (`optimize_tnt_cannon`): tunes repeater delays and propellant charges to hit target `(X, Y, Z)` coordinates with zero self-damage.

### MuJoCo 3D physics co-simulation

RSEngineMC compiles Minecraft redstone contraptions directly into **MuJoCo MJCF `.xml`** scenes, and supports closed-loop co-simulation where a **Minecraft redstone circuit** is the real-time controller balancing a MuJoCo CartPole.

| Compiled Minecraft XOR gate in MuJoCo | Live redstone brain balancing a MuJoCo CartPole |
| :---: | :---: |
| ![Minecraft XOR gate rendered in MuJoCo](media/mujoco_minecraft_xor.png) | ![Redstone circuit balancing a MuJoCo CartPole](media/mujoco_cartpole.png) |

---

## Quick start

**Requirements**

| Needed for | Requirement |
| :--- | :--- |
| 3D Browser Studio | Python 3.10+ (serves `studio/` + `rsforge.wasm`; works in Chrome, Firefox, and Safari) |
| Native Rust & WASM rebuild | Rust toolchain (`cargo` + `rustup target add wasm32-unknown-unknown`) |
| MuJoCo demos *(optional)* | `mujoco` Python package |
| Headed Minecraft verification *(optional)* | Java, and a Minecraft Java 1.21.4 client |
| Recording with `--record` *(optional)* | `ffmpeg` |
| WASM CLI test / Mineflayer actor *(optional)* | Node.js |

### 1. Launch RSEngineMC 3D Studio

```bash
python cli.py studio
```

Opens `http://127.0.0.1:8765/` with `studio/rsforge.wasm` + local 32-core native acceleration and Headed Minecraft 1.21.4 bridge. Drag and drop any `.litematic`, `.schem`, `.nbt`, or `.json` file straight onto the canvas.

### 2. Build and test the Rust core, WebAssembly & Python SDK

```bash
# Build and test the zero-dependency Rust engine (native + WASM)
cd engine
cargo test --release
cargo build --release --bin rsforge
cargo build --release --target wasm32-unknown-unknown --lib
cp target/wasm32-unknown-unknown/release/rsforge.wasm ../studio/rsforge.wasm
./target/release/rsforge bench
cd ..

# Verify WebAssembly + Browser .litematic/.schem round-trips in Node.js
node studio/test_wasm.mjs

# Run all 17 Python SDK, .litematic, Studio, MCP, MuJoCo, and headed-guard tests
python python/tests/test_suite.py
```

### 3. Offline verification, JIT benchmarks, hill-climbing & exports

```bash
python cli.py templates
python cli.py versions
python cli.py jit-bench cpu_pipeline_32 --ticks 100000
python cli.py verify half_adder --spec "S = A ^ B; C = A & B" --sat --hazards
python cli.py cross-verify xor_gate --spec "Y = A ^ B"
python cli.py climb xor_bulky --spec "Y = A ^ B" --out-litematic outputs/xor.litematic --out-schem outputs/xor.schem
```

### 4. Headed live Minecraft Java 1.21.4 verification

1. Download the official Mojang `server-1.21.4.jar` (SHA-1 verified) and configure the flat lab world:

   ```bash
   python minecraft_bridge/setup_server.py 1.21.4
   ```

2. Start a headed verification run (or pass `--launch-client` to open your installed official Minecraft Launcher), then join `127.0.0.1:25565` in **Minecraft Java 1.21.4 → Multiplayer → Direct Connection**:

   ```bash
   # Verify any template, .litematic, .schem, or .json live inside your Minecraft 1.21.4 window
   python cli.py mc-verify xor_gate --spec "Y = A ^ B" --player YourMinecraftName

   # Run the full 12-circuit headed verification suite (optionally record the real window via ffmpeg)
   python examples/demo_headed_minecraft.py --player YourMinecraftName --record outputs/headed_demo.mp4

   # Or host the interactive lab server and paste/verify straight from RSEngineMC Studio
   python cli.py mc-server --deploy impulsesv_item_sorter --launch-client
   ```

---

## MCP server for AI agents

RSEngineMC includes a zero-dependency stdio JSON-RPC 2.0 MCP server with **26 tools**. Add it to your MCP client configuration:

```json
{
  "mcpServers": {
    "rsenginemc": {
      "command": "python",
      "args": ["-m", "rsforge.mcp_server"],
      "env": {
        "PYTHONPATH": "/path/to/rsenginemc/python"
      }
    }
  }
}
```

<details>
<summary><strong>All 27 tools</strong></summary>

<br />

| Group | Tools |
| :--- | :--- |
| **Discover & Import** | `rs_list_templates`, `rs_list_versions`, `rs_load_template`, `rs_load_schematic` |
| **Build & Decompile** | `rs_create_circuit`, `rs_edit_blocks`, `rs_render_ascii`, `rs_drc`, `rs_decompile_circuit` |
| **Simulate & Debug** | `rs_simulate`, `rs_causal_backtrace`, `rs_jit_benchmark`, `rs_run_trials` |
| **Verify** | `rs_verify_truth_table`, `rs_verify_symbolic_sat`, `rs_verify_fsm`, `rs_verify_temporal`, `rs_verify_hazards`, `rs_verify_tileable`, `rs_verify_cross_version`, `rs_verify_bedrock_determinism`, `rs_verify_physics` |
| **Optimize** | `rs_hill_climb`, `rs_optimize_tnt_cannon` |
| **Export** | `rs_export` (`.litematic`, `.schem`, `.mcfunction`, `.html`, `.json`) |
| **Live Minecraft** | `rs_mc_verify_ground_truth`, `rs_mc_deploy` |

</details>

---

## Project layout

| Path | Contents |
| :--- | :--- |
| [`studio/`](studio) | Interactive 3D Browser Studio (Three.js + `rsforge.wasm` + `.litematic` I/O + X-Ray Video Editor) |
| [`engine/`](engine) | Zero-dependency Rust core (`cargo build --release` + `wasm32-unknown-unknown`) |
| [`python/`](python) | `rsforge` Python SDK, `.litematic`/`.schem` I/O, Studio server, 27-tool MCP server, and 19-test suite |
| [`minecraft_bridge/`](minecraft_bridge) | Local Mojang server setup and the optional Mineflayer in-world actor |
| [`examples/`](examples) | Demos, headed verification suites, fuzzer, and benchmarks |
| [`media/`](media) | Real headed Minecraft 1.21.4 demo GIF/MP4/PNG, Studio screenshots, and MuJoCo renders |
| [`cli.py`](cli.py) | Unified CLI: `studio`, `decompile`, `jit-bench`, `templates`, `versions`, `show`, `verify`, `cross-verify`, `climb`, `cannon`, `mujoco-export`, `mc-verify`, `mc-server`, `mcp` |
| [`MECHANICS.md`](MECHANICS.md) | Full multi-version redstone and 3D physics specification |

<details>
<summary><strong>Full file tree</strong></summary>

<br />

```text
rsenginemc/
├── README.md
├── MECHANICS.md              # Full multi-version redstone & 3D physics specification
├── LICENSE                   # MIT License
├── cli.py                    # Unified CLI (studio, jit-bench, verify, climb, mc-verify, mcp, ...)
├── media/                    # Headed Minecraft 1.21.4 demo GIF/MP4/PNG & MuJoCo renders
├── studio/                   # Zero-build-step 3D Browser IDE (Chrome, Firefox, Safari)
│   ├── index.html            # IDE layout (3D viewport, Time-Travel/Sub-Tick dock, 5-tab sidebar)
│   ├── style.css             # Dark engineering UI theme
│   ├── app.js                # Studio controller (Time-Travel, JIT, Visual/Code Trials, AI, Live MC)
│   ├── renderer3d.js         # Three.js redstone geometry, Causal Beams, X-Ray Cutaway & .webm Recorder
│   ├── textures.js           # Procedural 16x16 nearest-neighbor Minecraft block textures
│   ├── wasm_bridge.js        # Zero-dep WASM loader + Web Worker / native parallel trial dispatcher
│   ├── trial_worker.js       # Browser Web Worker for multi-threaded WASM trials
│   ├── nbt.js                # Zero-dep browser Gzip + Binary NBT + .litematic/.schem/.nbt I/O
│   ├── rsforge.wasm          # Compiled zero-dependency Rust core (317 KB gzipped)
│   └── test_wasm.mjs         # Node.js ESM verification suite for WASM + browser NBT round-trips
├── engine/                   # Zero-dependency Rust core
│   ├── Cargo.toml
│   └── src/
│       ├── versions.rs       # 8 Minecraft editions/eras (Java Beta 1.7.3 -> Java 1.21 Exp + Bedrock 1.21)
│       ├── types.rs          # 3D voxel grid, real block catalog, ShulkerBox, 3D entities, ports
│       ├── storage.rs        # Slot-accurate 5/9/27-slot inventories, stack-size comparator math, ImpulseSV filter
│       ├── mechanics.rs      # Version-aware power, dust geometry, glass diodes, target redirect, QC, pistons
│       ├── physics.rs        # Gravity, fluids, TNT explosions, items/minecarts/arrows, Sculk + wool occlusion
│       ├── sim.rs            # Exact 4-phase game-tick engine + Phase 0–5 sub-tick causal event logger
│       ├── timeline.rs       # Sparse-keyframe Time-Travel, git-style timeline branching & Causal Backtrace
│       ├── compiler.rs       # Compiled static signal-graph JIT (64-slot u64 bitmask wheel, 10.8M+ TPS)
│       ├── trials.rs         # Multi-core `std::thread::scope` parallel trial runner with exact failure ticks
│       ├── drc.rs            # Version-aware design rule checker
│       ├── verify.rs         # Truth-table/analog, SAT, FSM, LTL-B, hazards, tileability, cross-version, physics
│       ├── optimize.rs       # Hill-climbing, annealing, pruning, delay equalization, Pareto front, TNT cannon
│       ├── library.rs        # 33 verified redstone, Storage-Tech, cross-version, physics & JIT templates
│       ├── rpc.rs            # Shared JSON-RPC dispatcher for native stdio CLI & browser WebAssembly
│       ├── wasm_api.rs       # Zero-dep `extern "C"` WebAssembly ABI (`alloc`, `dealloc`, `rpc_call`, `rpc_result_len`)
│       └── main.rs           # Native CLI + persistent stdio JSON-RPC + `bench`
├── python/
│   ├── pyproject.toml
│   ├── rsforge/
│   │   ├── dsl.py            # Fluent `CircuitBuilder` 3D redstone & real-block DSL
│   │   ├── client.py         # Persistent Python RPC wrapper (`RedstoneEngine`)
│   │   ├── schematics.py     # Pure-Python `.litematic`, `.schem` v2/v3, `.nbt` reader/writer + inventories
│   │   ├── studio_server.py  # Local Studio HTTP server + `/api/rpc` native accelerator + Headed MC bridge
│   │   ├── mc_server.py      # Headed server manager, RCON, camera/HUD director, recorder, verifier
│   │   ├── mujoco_bridge.py  # MJCF 3D compiler, OpenGL renderer, closed-loop co-simulator
│   │   ├── mcp_server.py     # 26-tool MCP stdio JSON-RPC 2.0 server
│   │   ├── export.py         # `.mcfunction` & Sponge Schematic v2 `.schem` (gzipped NBT)
│   │   ├── visualizer.py     # 2.5D isometric + layer slicer + waveform/hill-climb HTML viewer
│   │   └── agent_loop.py     # Autonomous CEGIS verification + hill-climbing synthesis loop
│   └── tests/
│       └── test_suite.py     # 17 end-to-end Rust + Python + WASM/Studio + .litematic + MCP + MuJoCo tests
├── minecraft_bridge/
│   ├── setup_server.py       # Downloads official Mojang server-1.21.4.jar (SHA-1 verified), writes lab config
│   ├── bot.js                # Optional Mineflayer stdio JSON-RPC actor (`activate_block`, `block_at`, `entities`)
│   └── package.json
└── examples/
    ├── demo_verify_and_climb.py       # SAT + FSM + LTL-B + tileability + hill-climbing + exports
    ├── demo_physics_and_versions.py   # 8-version compatibility matrix + 3D physics + TNT cannon
    ├── demo_mujoco_redstone.py        # MJCF compilation & redstone-brain MuJoCo CartPole
    ├── demo_headed_minecraft.py       # Headed 12-circuit live verification suite (optional `--record`)
    ├── live_ingame_director.py        # Cinematic 6-act Spectator camera director
    ├── vanilla_quirk_suite.py         # Headed 101-probe vanilla 1.21.4 quirk torture suite
    ├── multi_version_quirk_suite.py   # Headed multi-version & Bedrock differential suite
    ├── differential_fuzzer.py         # Headed randomized 3D redstone fuzzer (static / dynamic / chaos)
    └── benchmarks.py                  # Rust engine throughput benchmarks
```

</details>

---

## License

MIT License. See [LICENSE](LICENSE).

Mojang server jars are downloaded directly by the user via `minecraft_bridge/setup_server.py` under Mojang's EULA, and are never bundled in this repository.
