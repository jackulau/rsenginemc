# RSEngineMC

**A Multi-Version Minecraft Redstone & 3D Physics Simulation, Formal Verification, and Hill-Climbing Engine built for AI Agents.**

[![Rust Core](https://img.shields.io/badge/Core-Rust%20(Zero%20Deps)-orange)](#architecture)
[![Minecraft Versions](https://img.shields.io/badge/Minecraft-Java%20Beta%201.7.3%20%E2%86%92%201.21%20%2B%20Bedrock-brightgreen)](#verified-ground-truth-parity)
[![MCP Tools](https://img.shields.io/badge/MCP%20Server-22%20Agent%20Tools-blue)](#mcp-server-for-ai-agents)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

**RSEngineMC** (package `rsforge`) combines a zero-dependency **Rust** 4-phase game-tick physics core with a **Python SDK**, **22-tool Model Context Protocol (MCP) server**, **headed Minecraft Java 1.21.4 live ground-truth verifier** (real rendered game window + Spectator camera director + optional Mineflayer in-world actor), **MuJoCo 3D physics co-simulation & MJCF compiler**, **Minecraft `.schem` / `.mcfunction` exporters**, and an **interactive 2.5D HTML visualizer** — covering **all major Minecraft eras (Java Beta 1.7.3 through Java 1.21 Experimental + Bedrock Edition 1.21)**, **real Minecraft blocks**, and **3D world physics (gravity, fluids, TNT explosions, items, minecarts, and wireless Sculk sensors)**.

---

## Live Headed Minecraft Java 1.21.4 Verification Demo

> **100% real in-game footage** recorded directly from an official Minecraft Java 1.21.4 client connected to a live Mojang `server-1.21.4.jar` — showing real redstone particles, piston animations, lectern comparator math, Copper Bulb toggling, and 2-game-tick sticky-piston block spitting verified live against the Rust engine (**12/12 circuits, 51/51 vectors & sequential steps, 100% match**).

<p align="center">
  <a href="https://github.com/jackulau/rsenginemc/blob/main/media/demo_minecraft_1_21_4.mp4">
    <img src="media/demo_minecraft_1_21_4.gif" alt="RSEngineMC Live Headed Minecraft 1.21.4 Verification Demo" width="760" />
  </a>
</p>

<p align="center">
  <a href="https://github.com/jackulau/rsenginemc/blob/main/media/demo_minecraft_1_21_4.mp4"><strong>Watch Full 55s HD Video (1280x762 MP4)</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://raw.githubusercontent.com/jackulau/rsenginemc/main/media/demo_minecraft_1_21_4.mp4">Direct MP4 Download</a>
  &nbsp;&middot;&nbsp;
  <a href="media/demo_minecraft_1_21_4_preview.png">Full-Res Screenshot</a>
</p>

**What happens live in the recording (6 Acts):**
1. **Act 1 — Rust Hill-Climbing Compaction (`xor_bulky` → Compact XOR):** Automatically shrinks bounding-box volume by ~60% and lowers worst-case latency while preserving formal DPLL SAT equivalence and zero glitches, then exhaustively verifies all 4 input vectors live in Minecraft 1.21.4.
2. **Act 2 — Physical In-World Actor (`not_gate`):** Optional Mineflayer `RedstoneAgent` physically right-clicks the lever (`bot.activateBlock`) while the headed player watches the torch & lamp invert live.
3. **Act 3 — 0..15 Analog Comparator Subtractor (`analog_subtractor`):** Real Minecraft 1.21.4 Lectern writable-book pages driving exact `Y = max(0, A - B)` wire signal strengths.
4. **Act 4 — Slime + Honey + Obsidian Piston Contraption (`slime_honey_pusher`):** Sticky piston drags slime + cargo cleanly along an obsidian track while adjacent honey stays stationary.
5. **Act 5 — Minecraft 1.21 Copper Bulb T-Flip-Flop (`copper_bulb_tff`):** Single-block stateful toggle verified across consecutive rising-edge pulses.
6. **Act 6 — Exact Java 2-GT Sticky Piston Block Spitting (`sticky_piston_tff`):** Deterministic 1-redstone-tick (2-GT) pulse spits and retrieves a Redstone Block cleanly in real time.

> **Headed Verification Policy:** All Minecraft ground-truth verification paths (`cli.py mc-verify`, `examples/demo_headed_minecraft.py`, `examples/live_ingame_director.py`, `rs_mc_verify_ground_truth`) **require** a real rendered Minecraft client player connected to the server and refuse to run headless.

---

## Verified Ground-Truth Parity

Every redstone & mechanical rule in the Rust core (`engine/src/`) has been differentially cross-checked against **8 official Mojang server binaries**:

| Verification Suite | Target | Result |
| :--- | :--- | :--- |
| **Multi-Version & Bedrock Quirk Matrix** (`examples/multi_version_quirk_suite.py`) | Java `1.7.10`, `1.8.9`, `1.12.2`, `1.16.5`, `1.20.4`, `1.21.4`, `1.21.4 + redstone_experiments`, Windows Bedrock Dedicated Server (`bedrock_1_21`) | **367 / 367 (100%)** |
| **Vanilla 1.21.4 Quirk Torture Suite** (`examples/vanilla_quirk_suite.py`) | Official Mojang `server-1.21.4.jar` (conductivity, strong/weak power, diodes, climb-bending, QC/BUD, comparators, pistons, observers, copper bulbs) | **101 / 101 (100%)** |
| **Randomized 3D Differential Fuzzer** (`examples/differential_fuzzer.py`) | 210 randomized multi-layer 3D static, dynamic & chaos circuits vs. live Mojang 1.21.4 | **210 / 210 circuits (13,754 voxels, 0 mismatches)** |
| **Rust Core Unit Tests** (`cargo test --release`) | 4-phase tick physics, SAT, FSM, LTL-B, tileability, hill-climbing, TNT cannon, cross-version & Bedrock quirks | **16 / 16 PASS** |
| **Python SDK, MCP, MuJoCo & Headed Guard Suite** (`python/tests/test_suite.py`) | DSL, exporters, MCP JSON-RPC, MuJoCo CartPole redstone brain, headed verification enforcement | **12 / 12 PASS** |

---

## MuJoCo 3D Physics Co-Simulation

RSEngineMC compiles Minecraft redstone contraptions directly into **MuJoCo MJCF `.xml`** scenes and supports closed-loop co-simulation where a **Minecraft Redstone circuit** acts as the real-time controller balancing a MuJoCo CartPole!

| Compiled Minecraft XOR Gate in MuJoCo | Live Redstone Brain Balancing MuJoCo CartPole |
| :---: | :---: |
| ![Minecraft XOR in MuJoCo](media/mujoco_minecraft_xor.png) | ![Redstone Brain CartPole](media/mujoco_cartpole.png) |

---

## Architecture

```text
rsenginemc/
├── README.md
├── MECHANICS.md                        # Full multi-version redstone & 3D physics specification
├── LICENSE                             # MIT License
├── cli.py                              # Unified CLI (templates, versions, verify, cross-verify, climb, cannon, mujoco-export, mc-verify, mc-server, mcp)
├── media/                              # Real headed Minecraft 1.21.4 demo GIF/MP4/PNG & MuJoCo renders
├── engine/                             # Zero-dependency Rust core (`cargo build --release`)
│   ├── Cargo.toml
│   └── src/
│       ├── versions.rs                 # 8 Minecraft editions/eras (Java Beta 1.7.3 -> Java 1.21 Exp + Bedrock 1.21)
│       ├── types.rs                    # 3D voxel grid, real Minecraft block catalog & properties, 3D entities, ports
│       ├── mechanics.rs                # Version-aware strong/weak power, dust geometry, glass diodes, target redirect, QC, pistons
│       ├── physics.rs                  # Gravity/FallingBlocks, Water/Lava/BubbleColumns, TNT raycast explosions, Items/Minecarts/Arrows, Sculk + Wool occlusion
│       ├── sim.rs                      # Exact 4-phase Game-Tick engine (TileTicks -> BlockEvents -> BlockEntities B36 -> World Physics)
│       ├── drc.rs                      # Version-aware Design Rule Checker (buildability, version blocks, QC & water hazards)
│       ├── verify.rs                   # Truth-Table/Analog + DPLL SAT + FSM + LTL-B + Hazards + Tileability + Cross-Version + Bedrock Race + Physics Verifiers
│       ├── optimize.rs                 # Single/Multi-version hill-climbing, annealing, pruning, delay equalization, Pareto front + TNT Cannon optimizer
│       ├── library.rs                  # 29 verified redstone, cross-version & physics templates
│       └── main.rs                     # CLI + persistent stdio JSON-RPC engine (incl. stateful sim_open/sim_step/sim_close)
├── python/
│   ├── pyproject.toml
│   ├── rsforge/
│   │   ├── dsl.py                      # Fluent `CircuitBuilder` 3D redstone & real-block DSL
│   │   ├── client.py                   # Persistent Python RPC wrapper (`RedstoneEngine`)
│   │   ├── mc_server.py                # Headed MinecraftServer manager, RCON client, Spectator camera/HUD director, ffmpeg window recorder, headed differential verifier
│   │   ├── mujoco_bridge.py            # MuJoCo MJCF 3D compiler, OpenGL renderer, & coupled Redstone-Brain closed-loop co-simulator
│   │   ├── mcp_server.py               # 22-tool MCP stdio JSON-RPC 2.0 server for AI agents
│   │   ├── export.py                   # Minecraft `.mcfunction` & Sponge Schematic v2 `.schem` (gzipped NBT)
│   │   ├── visualizer.py               # Interactive 2.5D isometric + layer slicer + waveform/hill-climb HTML viewer
│   │   └── agent_loop.py               # Autonomous CEGIS verification + hill-climbing synthesis loop
│   └── tests/
│       └── test_suite.py               # End-to-end Rust + Python + MCP + MuJoCo + Headed-verification tests
├── minecraft_bridge/                   # Local Mojang server setup & optional Mineflayer in-world actor
│   ├── setup_server.py                 # Downloads official Mojang server-1.21.4.jar (SHA-1 verified) & writes flat lab config
│   ├── bot.js                          # Optional Mineflayer stdio JSON-RPC in-world actor (`activate_block`, `block_at`, `entities`)
│   └── package.json
└── examples/
    ├── demo_verify_and_climb.py        # Formal SAT + FSM + LTL-B + tileability + hill-climbing + .schem/.mcfunction/HTML export
    ├── demo_physics_and_versions.py    # 8-version compatibility matrix + 3D physics + TNT cannon optimization
    ├── demo_mujoco_redstone.py         # MJCF compilation & coupled Redstone-brain MuJoCo CartPole demo
    ├── demo_headed_minecraft.py        # Headed 12-circuit live Minecraft 1.21.4 verification suite (with optional `--record` MP4 capture)
    ├── live_ingame_director.py         # Cinematic 6-Act Spectator camera director for headed Minecraft 1.21.4
    ├── vanilla_quirk_suite.py          # Headed 101-probe Vanilla 1.21.4 quirk torture suite
    ├── multi_version_quirk_suite.py    # Headed multi-version & Bedrock differential suite
    ├── differential_fuzzer.py          # Headed randomized 3D redstone fuzzer (static / dynamic / chaos)
    └── benchmarks.py                   # Rust engine throughput benchmarks
```

---

## Key Capabilities

### 1. Faithful Multi-Version Minecraft Mechanics
See [MECHANICS.md](MECHANICS.md) for the complete technical specification:
- **Exact 4-phase 20 Hz Game-Tick engine**: Scheduled Tile Ticks with vanilla Java priority (`-3`, `-2`, `-1`, `0`) → Block Events (Pistons) → Block Entities (`MovingPiston` B36, Hoppers) → World Physics.
- **Strong vs. Weak vs. Wire Power (`0..15`)**, dust auto-connection / dot / cross, **Target Block** redirection, solid wire cutting, **Glass / Top Slab / Glowstone / Copper Bulb** upward-only diodes & climb-bending rules across versions.
- **Sticky Piston 1-RT (2-GT) block spitting & pull-back**, **Quasi-Connectivity (QC) & BUD**, 12-block push limit, **Slime & Honey** non-sticking structures, **Obsidian** immovability, **Glazed Terracotta** push-only non-stick, and Java vs. Bedrock movable tile entities & soft inversion.
- **Comparators** (Compare & Subtract, version-accurate side-input rules, container & Copper Bulb reading directly or through solid blocks with Java signal-15 override vs. Bedrock container priority).
- **Copper Bulbs (1.21)**, **Repeater Locking & Pulse Lengthening**, **Torch Burnout** (8 toggles in 60 GT), **Lamp 4-GT turn-off lag**, **Observers** (BlockState-only detection + silent clear on piston-pull), **Hoppers**, **Droppers**, and **instant 9-block Powered/Activator Rails**.

### 2. Formal Verification Engines
1. **Exhaustive Combinational & Analog (`0..15`) Verifier** (`verify_truth_table`): checks every input vector against expressions like `S = A ^ B; C = A & B` or `Y = sub(A, B)` (all 256 pairs), enforcing steady-state convergence, zero torch burnout, and DRC.
2. **Symbolic Static Netlist + DPLL SAT Prover** (`verify_symbolic_sat`): builds a Tseitin CNF miter to mathematically prove equivalence across all $2^N$ inputs.
3. **Sequential FSM Reachability Model Checker** (`verify_fsm`): explicit-state BFS over canonical state hashes for T-flip-flops, latches, and counters.
4. **Bounded Temporal Logic (LTL-B) & Physics Verifier** (`verify_temporal`, `verify_physics`): `Always`, `NeverBoth`, `Eventually`, `StableAfter`, `NoBurnout`, `ClockPeriod`, and 3D coordinate/entity assertions.
5. **Glitch & Transition Hazard Analyzer** (`verify_hazards`): exhaustively checks input transitions for static-0, static-1, and dynamic glitches.
6. **Tileability Formal Crosstalk Verifier** (`verify_tileable`): instantiates 3 adjacent slices at any stride `(dx, dy, dz)` and proves zero collision and zero signal/QC leakage.
7. **Cross-Version & Bedrock Race Verifier** (`verify_cross_version`, `verify_bedrock_determinism`): verifies compatibility across all 8 eras and randomized Bedrock piston update orders.

### 3. Hill-Climbing & Automated Compaction
- Smooth continuous fitness shaping transitioning onto a **verified manifold** (`score >= 10,000`) to minimize **bounding-box volume**, **worst-case latency (GT)**, **component count**, and **glitch count** (with optional **tileability** enforcement and Pareto frontier tracking).
- Includes a 3D physics **TNT Cannon optimizer** (`optimize_tnt_cannon`) that tunes repeater delays & propellant charges to hit target `(X, Y, Z)` coordinates with zero self-damage.

---

## Quick Start

### 1. Build & Test the Rust Core + Python SDK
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

### 2. Offline Formal Verification, Hill-Climbing & Exports
```bash
python examples/demo_verify_and_climb.py
python examples/demo_physics_and_versions.py
python examples/demo_mujoco_redstone.py

# CLI helpers
python cli.py templates
python cli.py versions
python cli.py verify half_adder --spec "S = A ^ B; C = A & B" --sat --hazards
python cli.py cross-verify xor_gate --spec "Y = A ^ B"
python cli.py climb xor_bulky --spec "Y = A ^ B" --out-schem outputs/xor.schem --out-html outputs/xor.html
```

### 3. Headed Live Minecraft Java 1.21.4 Verification
1. Download the official Mojang `server-1.21.4.jar` (SHA-1 verified) and configure the flat lab world:
   ```bash
   python minecraft_bridge/setup_server.py 1.21.4
   ```
2. Start a headed verification run (or pass `--launch-client` to open your installed official Minecraft Launcher) and join `127.0.0.1:25565` (or your LAN IP) in **Minecraft Java 1.21.4 → Multiplayer → Direct Connection**:
   ```bash
   # Verify any single template or circuit JSON live inside your Minecraft 1.21.4 window
   python cli.py mc-verify xor_gate --spec "Y = A ^ B" --player YourMinecraftName

   # Run the full 12-circuit headed verification suite (optionally record the real window via ffmpeg!)
   python examples/demo_headed_minecraft.py --player YourMinecraftName --record outputs/headed_demo.mp4

   # Or host the interactive lab server and join freely
   python cli.py mc-server --deploy half_adder --launch-client
   ```

### MCP Server for AI Agents
RSEngineMC includes a zero-dependency stdio JSON-RPC 2.0 MCP server with **22 tools** (`rs_load_template`, `rs_create_circuit`, `rs_edit_blocks`, `rs_drc`, `rs_simulate`, `rs_verify_truth_table`, `rs_verify_symbolic_sat`, `rs_verify_fsm`, `rs_verify_temporal`, `rs_verify_hazards`, `rs_verify_tileable`, `rs_verify_cross_version`, `rs_verify_bedrock_determinism`, `rs_verify_physics`, `rs_hill_climb`, `rs_optimize_tnt_cannon`, `rs_export`, `rs_mc_verify_ground_truth`, `rs_mc_deploy`, and more):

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

---

## License

MIT License — see [LICENSE](LICENSE). Mojang server jars are downloaded directly by the user via `minecraft_bridge/setup_server.py` under Mojang's EULA and are never bundled in this repository.
