<h1 align="center">RSEngineMC</h1>

<p align="center">
  <strong>A multi-version Minecraft redstone and 3D physics simulator, formal verifier,<br />
  and hill-climbing optimizer built for AI agents.</strong>
</p>

<p align="center">
  <a href="#project-layout"><img src="https://img.shields.io/badge/Core-Rust%20(Zero%20Deps)-orange" alt="Rust core, zero dependencies" /></a>
  <a href="#verified-against-the-real-game"><img src="https://img.shields.io/badge/Minecraft-Java%20Beta%201.7.3%20%E2%86%92%201.21%20%2B%20Bedrock-brightgreen" alt="Minecraft Java Beta 1.7.3 to 1.21 plus Bedrock" /></a>
  <a href="#mcp-server-for-ai-agents"><img src="https://img.shields.io/badge/MCP%20Server-22%20Agent%20Tools-blue" alt="MCP server with 22 agent tools" /></a>
  <a href="#quick-start"><img src="https://img.shields.io/badge/Python-3.10%2B-3776AB" alt="Python 3.10 or newer" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="MIT License" /></a>
</p>

<p align="center">
  <a href="#live-demo">Demo</a> ·
  <a href="#whats-inside">What's inside</a> ·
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
| **1** | `xor_bulky` → compact XOR | **Rust hill-climbing compaction.** Shrinks bounding-box volume by ~60% and lowers worst-case latency while preserving formal DPLL SAT equivalence and zero glitches, then exhaustively verifies all 4 input vectors live in Minecraft 1.21.4. |
| **2** | `not_gate` | **Physical in-world actor.** An optional Mineflayer `RedstoneAgent` right-clicks the lever (`bot.activateBlock`) while the headed player watches the torch and lamp invert. |
| **3** | `analog_subtractor` | **0..15 analog comparator subtractor.** Real lectern writable-book pages drive exact `Y = max(0, A - B)` wire signal strengths. |
| **4** | `slime_honey_pusher` | **Slime + honey + obsidian piston contraption.** A sticky piston drags slime and cargo along an obsidian track while the adjacent honey stays put. |
| **5** | `copper_bulb_tff` | **Minecraft 1.21 Copper Bulb T-flip-flop.** A single-block stateful toggle, verified across consecutive rising-edge pulses. |
| **6** | `sticky_piston_tff` | **Exact Java 2-GT sticky-piston block spitting.** A deterministic 1-redstone-tick (2-GT) pulse spits and retrieves a Redstone Block in real time. |

> [!IMPORTANT]
> **Headed verification policy.** Every Minecraft ground-truth path (`cli.py mc-verify`, `examples/demo_headed_minecraft.py`, `examples/live_ingame_director.py`, `rs_mc_verify_ground_truth`) **requires** a real rendered Minecraft client player connected to the server, and refuses to run headless.

---

## What's inside

**RSEngineMC** (package `rsforge`) pairs a Rust simulation core with everything an agent needs to build, check, and ship a redstone circuit.

| Component | What it does |
| :--- | :--- |
| **Rust core** | Zero-dependency 4-phase game-tick physics engine, verifiers, and optimizers |
| **Python SDK** | Fluent `CircuitBuilder` DSL and a persistent RPC client (`RedstoneEngine`) |
| **MCP server** | 22-tool Model Context Protocol server for AI agents |
| **Headed Minecraft verifier** | Live ground-truth checks in a real rendered Java 1.21.4 window, with a Spectator camera director and an optional Mineflayer in-world actor |
| **MuJoCo bridge** | MJCF compiler and closed-loop 3D physics co-simulation |
| **Exporters** | Minecraft `.schem` (Sponge Schematic v2) and `.mcfunction` |
| **Visualizer** | Interactive 2.5D HTML viewer with layer slicer and waveforms |

**Coverage**

- **Versions:** all major Minecraft eras as eight profiles, from Java Beta 1.7.3 through Java 1.21 Experimental, plus Bedrock Edition 1.21 (`java_beta_1_7`, `java_1_5`, `java_1_8`, `java_1_11`, `java_1_16`, `java_1_21`, `java_1_21_exp`, `bedrock_1_21`).
- **Blocks:** a catalog of real Minecraft blocks and their properties.
- **3D world physics:** gravity, fluids, TNT explosions, items, minecarts, and wireless Sculk sensors.

---

## Verified against the real game

Every redstone and mechanical rule in the Rust core (`engine/src/`) has been differentially cross-checked against **8 official Mojang server binaries**.

| Suite | Checked against | Result |
| :--- | :--- | :--- |
| **Multi-version & Bedrock quirk matrix**<br />`examples/multi_version_quirk_suite.py` | Java `1.7.10`, `1.8.9`, `1.12.2`, `1.16.5`, `1.20.4`, `1.21.4`, `1.21.4 + redstone_experiments`, and Windows Bedrock Dedicated Server (`bedrock_1_21`) | **367 / 367**<br />100% |
| **Vanilla 1.21.4 quirk torture suite**<br />`examples/vanilla_quirk_suite.py` | Official Mojang `server-1.21.4.jar`: conductivity, strong/weak power, diodes, climb-bending, QC/BUD, comparators, pistons, observers, copper bulbs | **101 / 101**<br />100% |
| **Randomized 3D differential fuzzer**<br />`examples/differential_fuzzer.py` | 210 randomized multi-layer 3D static, dynamic, and chaos circuits vs. live Mojang 1.21.4 | **210 / 210**<br />13,754 voxels, 0 mismatches |
| **Rust core unit tests**<br />`cargo test --release` | 4-phase tick physics, SAT, FSM, LTL-B, tileability, hill-climbing, TNT cannon, cross-version and Bedrock quirks | **16 / 16** pass |
| **Python SDK, MCP, MuJoCo & headed-guard suite**<br />`python/tests/test_suite.py` | DSL, exporters, MCP JSON-RPC, MuJoCo CartPole redstone brain, headed verification enforcement | **12 / 12** pass |

---

## Capabilities

### Faithful multi-version mechanics

The complete technical specification is in [MECHANICS.md](MECHANICS.md).

| Area | Modeled behavior |
| :--- | :--- |
| **Tick engine** | Exact 4-phase 20 Hz game tick: scheduled tile ticks with vanilla Java priority (`-3`, `-2`, `-1`, `0`) → block events (pistons) → block entities (`MovingPiston` B36, hoppers) → world physics |
| **Power** | Strong vs. weak vs. wire power (`0..15`); dust auto-connection, dot, and cross; Target Block redirection; solid wire cutting; Glass / Top Slab / Glowstone / Copper Bulb upward-only diodes and climb-bending rules across versions |
| **Pistons** | Sticky-piston 1-RT (2-GT) block spitting and pull-back; quasi-connectivity (QC) and BUD; 12-block push limit; slime and honey non-sticking structures; obsidian immovability; glazed terracotta push-only non-stick; Java vs. Bedrock movable tile entities and soft inversion |
| **Comparators** | Compare and subtract modes; version-accurate side-input rules; container and Copper Bulb reading directly or through solid blocks, with Java signal-15 override vs. Bedrock container priority |
| **Components** | Copper Bulbs (1.21); repeater locking and pulse lengthening; torch burnout (8 toggles in 60 GT); lamp 4-GT turn-off lag; observers (BlockState-only detection, silent clear on piston pull); hoppers; droppers; instant 9-block powered/activator rails |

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
| Engine | Rust toolchain (`cargo`) |
| SDK, CLI, MCP server | Python 3.10+ (no required Python dependencies) |
| MuJoCo demos *(optional)* | `mujoco` Python package |
| Headed Minecraft verification *(optional)* | Java, and a Minecraft Java 1.21.4 client |
| Recording with `--record` *(optional)* | `ffmpeg` |
| Mineflayer in-world actor *(optional)* | Node.js |

### 1. Build and test the Rust core and Python SDK

```bash
# Build and test the zero-dependency Rust engine
cd engine
cargo test --release
cargo build --release
./target/release/rsforge bench
cd ..

# Run the Python SDK, MCP, MuJoCo, and headed-guard test suite
python python/tests/test_suite.py
```

### 2. Offline formal verification, hill-climbing, and exports

```bash
python examples/demo_verify_and_climb.py
python examples/demo_physics_and_versions.py
python examples/demo_mujoco_redstone.py
```

CLI helpers:

```bash
python cli.py templates
python cli.py versions
python cli.py verify half_adder --spec "S = A ^ B; C = A & B" --sat --hazards
python cli.py cross-verify xor_gate --spec "Y = A ^ B"
python cli.py climb xor_bulky --spec "Y = A ^ B" --out-schem outputs/xor.schem --out-html outputs/xor.html
```

### 3. Headed live Minecraft Java 1.21.4 verification

1. Download the official Mojang `server-1.21.4.jar` (SHA-1 verified) and configure the flat lab world:

   ```bash
   python minecraft_bridge/setup_server.py 1.21.4
   ```

2. Start a headed verification run (or pass `--launch-client` to open your installed official Minecraft Launcher), then join `127.0.0.1:25565` (or your LAN IP) in **Minecraft Java 1.21.4 → Multiplayer → Direct Connection**:

   ```bash
   # Verify any single template or circuit JSON live inside your Minecraft 1.21.4 window
   python cli.py mc-verify xor_gate --spec "Y = A ^ B" --player YourMinecraftName

   # Run the full 12-circuit headed verification suite (optionally record the real window via ffmpeg)
   python examples/demo_headed_minecraft.py --player YourMinecraftName --record outputs/headed_demo.mp4

   # Or host the interactive lab server and join freely
   python cli.py mc-server --deploy half_adder --launch-client
   ```

---

## MCP server for AI agents

RSEngineMC includes a zero-dependency stdio JSON-RPC 2.0 MCP server with **22 tools**. Add it to your MCP client configuration:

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
<summary><strong>All 22 tools</strong></summary>

<br />

| Group | Tools |
| :--- | :--- |
| **Discover** | `rs_list_templates`, `rs_list_versions`, `rs_load_template` |
| **Build** | `rs_create_circuit`, `rs_edit_blocks`, `rs_render_ascii`, `rs_drc` |
| **Simulate** | `rs_simulate` |
| **Verify** | `rs_verify_truth_table`, `rs_verify_symbolic_sat`, `rs_verify_fsm`, `rs_verify_temporal`, `rs_verify_hazards`, `rs_verify_tileable`, `rs_verify_cross_version`, `rs_verify_bedrock_determinism`, `rs_verify_physics` |
| **Optimize** | `rs_hill_climb`, `rs_optimize_tnt_cannon` |
| **Export** | `rs_export` |
| **Live Minecraft** | `rs_mc_verify_ground_truth`, `rs_mc_deploy` |

</details>

---

## Project layout

| Path | Contents |
| :--- | :--- |
| [`engine/`](engine) | Zero-dependency Rust core (`cargo build --release`) |
| [`python/`](python) | `rsforge` Python SDK, MCP server, and test suite |
| [`minecraft_bridge/`](minecraft_bridge) | Local Mojang server setup and the optional Mineflayer in-world actor |
| [`examples/`](examples) | Demos, headed verification suites, fuzzer, and benchmarks |
| [`media/`](media) | Real headed Minecraft 1.21.4 demo GIF/MP4/PNG and MuJoCo renders |
| [`cli.py`](cli.py) | Unified CLI: `templates`, `versions`, `show`, `verify`, `cross-verify`, `climb`, `cannon`, `mujoco-export`, `mc-verify`, `mc-server`, `mcp` |
| [`MECHANICS.md`](MECHANICS.md) | Full multi-version redstone and 3D physics specification |

<details>
<summary><strong>Full file tree</strong></summary>

<br />

```text
rsenginemc/
├── README.md
├── MECHANICS.md              # Full multi-version redstone & 3D physics specification
├── LICENSE                   # MIT License
├── cli.py                    # Unified CLI
├── media/                    # Headed Minecraft 1.21.4 demo GIF/MP4/PNG & MuJoCo renders
├── engine/                   # Zero-dependency Rust core
│   ├── Cargo.toml
│   └── src/
│       ├── versions.rs       # 8 Minecraft editions/eras (Java Beta 1.7.3 -> Java 1.21 Exp + Bedrock 1.21)
│       ├── types.rs          # 3D voxel grid, real block catalog & properties, 3D entities, ports
│       ├── mechanics.rs      # Version-aware power, dust geometry, glass diodes, target redirect, QC, pistons
│       ├── physics.rs        # Gravity, fluids, TNT raycast explosions, items/minecarts/arrows, Sculk + wool occlusion
│       ├── sim.rs            # Exact 4-phase game-tick engine
│       ├── drc.rs            # Version-aware design rule checker
│       ├── verify.rs         # Truth-table/analog, SAT, FSM, LTL-B, hazards, tileability, cross-version, physics
│       ├── optimize.rs       # Hill-climbing, annealing, pruning, delay equalization, Pareto front, TNT cannon
│       ├── library.rs        # 29 verified redstone, cross-version & physics templates
│       └── main.rs           # CLI + persistent stdio JSON-RPC engine (sim_open/sim_step/sim_close)
├── python/
│   ├── pyproject.toml
│   ├── rsforge/
│   │   ├── dsl.py            # Fluent `CircuitBuilder` 3D redstone & real-block DSL
│   │   ├── client.py         # Persistent Python RPC wrapper (`RedstoneEngine`)
│   │   ├── mc_server.py      # Headed server manager, RCON, camera/HUD director, recorder, verifier
│   │   ├── mujoco_bridge.py  # MJCF 3D compiler, OpenGL renderer, closed-loop co-simulator
│   │   ├── mcp_server.py     # 22-tool MCP stdio JSON-RPC 2.0 server
│   │   ├── export.py         # `.mcfunction` & Sponge Schematic v2 `.schem` (gzipped NBT)
│   │   ├── visualizer.py     # 2.5D isometric + layer slicer + waveform/hill-climb HTML viewer
│   │   └── agent_loop.py     # Autonomous CEGIS verification + hill-climbing synthesis loop
│   └── tests/
│       └── test_suite.py     # End-to-end Rust + Python + MCP + MuJoCo + headed-verification tests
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
