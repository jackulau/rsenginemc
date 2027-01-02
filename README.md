<h1 align="center">RSEngineMC</h1>

<p align="center">
  <strong>A 12-era Minecraft redstone, world-logic, entity &amp; combat-mechanics simulator: zero-dependency Rust + WebAssembly IDE,<br />
  all 1,090 Minecraft blocks (Beta 1.7.3 → Java 26.1 Copper Age + Bedrock 1.21), 74 living mobs (incl. rideable and breedable Horse, Donkey, Mule &amp; Camel, Llama caravans, Bats, young of every breedable animal, Tadpole growth, Wandering Trader with its real offers, Allay Jukebox dancing &amp; Amethyst Shard duplication, Parrot mimicry &amp; Java/Bedrock cookie parity, Husk 2-stage water drowning &amp; Hunger melee, Axolotl Play Dead / aquatic assist / variant-preserving Bucket scoop, Rabbit carrot raiding &amp; Killer Bunny, Biome &amp; Moon-Phase Slime/WitchHut/PillagerOutpost/Desert/SnowyPlains spawn matrix, Snow Golem snow trail &amp; hot-biome melt, Crossbow Piercing &amp; Java-only Spectral Arrows, Shield 5-GT raise &amp; Axe 100-GT disable, Impaling &amp; Loyalty Trident flight, Coral drying, XP Orb Mending repair &amp; Cocoa pod growth), 109 verified grounded templates, open-water fishing, anvil &amp; grindstone work, delayed raid-bell reveal, original hand-coded pixel art &amp; 4-piece mob armor, Per-Vertex Emissive Super-Batch + Dynamic Mob Atlas + pooled instanced particles + WebGL context-loss recovery (8–12 DC across flagship labs, 9 DC on 372-block CPU!), analytical AABB DDA picking, Interactive TNT Cannon 3D Trajectory &amp; Mace Loadout SVG Calculators, `.mca` Region Chunk Map &amp; `.vcd` Golden Waveform Diff + STA (`analyze_timing_paths`), MCP SSE + Snapshots, Compiled JIT (35.82B native / 1.30M Carpet MBE / 1.61M 2-Way Slimestone / 10.06M Farm Physics / 96.06M Analog Verify / 81.0K/s Directional 3D Light+Spawn · 54.71 ms active suite SUM!), lossless Build-to-Code decompiler, formal verifier, and hill-climber.</strong>
</p>

<p align="center"><sub>NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.</sub></p>

<p align="center">
  <a href="https://jackulau.github.io/rsenginemc/"><img src="https://img.shields.io/badge/Live%20Studio-Try%20in%20Browser-2ea043" alt="Try RSEngineMC Studio live in your browser" /></a>
  <a href="https://github.com/jackulau/rsenginemc/actions/workflows/ci.yml"><img src="https://img.shields.io/badge/Core-Rust%20%2B%20WASM%20(Zero%20Deps)-orange" alt="Rust and WebAssembly core, zero dependencies" /></a>
  <a href="https://github.com/jackulau/rsenginemc/actions/workflows/ci.yml"><img src="https://github.com/jackulau/rsenginemc/actions/workflows/ci.yml/badge.svg" alt="CI status" /></a>
  <a href="#rsenginemc-studio"><img src="https://img.shields.io/badge/Versions-12%20Eras%20(Beta%201.7.3%E2%80%9326.1)-brightgreen" alt="12 Minecraft versions from Beta 1.7.3 to Java 26.1 plus Bedrock 1.21" /></a>
  <a href="#benchmarks"><img src="https://img.shields.io/badge/Compiled%20JIT-35.8B%20Native%20%7C%2020.8B%20WASM%20TPS-blueviolet" alt="Compiled JIT throughput" /></a>
  <a href="#mcp-server-for-ai-agents"><img src="https://img.shields.io/badge/MCP%20Server-Code%20Mode%20%2B%2032%20Legacy%20Tools-blue" alt="Code-Mode MCP server for AI agents" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="MIT License" /></a>
</p>

<p align="center">
  <a href="https://jackulau.github.io/rsenginemc/"><strong>Live Web Studio</strong></a> ·
  <a href="#rsenginemc-studio">3D Studio</a> ·
  <a href="#live-minecraft-1214-verification">Real Game Checks</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#verified-against-the-real-game">Verification</a> ·
  <a href="#capabilities">Capabilities</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#mcp-server-for-ai-agents">MCP server</a> ·
  <a href="#project-layout">Layout</a>
</p>

<p align="center">
  <a href="https://github.com/jackulau/rsenginemc/blob/main/media/demo_studio_showcase.mp4">
    <img src="media/demo_studio_showcase.gif" alt="RSEngineMC Studio 3D showcase: 2x2 Piston Gatehouse, 1,087-block browser, 3D causal backtrace, hill-climbing compactor, mobs and live Build-to-Code" width="720" />
  </a>
</p>

<p align="center">
  <sub>Try <a href="https://jackulau.github.io/rsenginemc/"><strong>RSEngineMC Studio live in your browser</strong></a> (100% client-side WebAssembly, no install) or run locally with <code>python cli.py studio</code>. <a href="https://github.com/jackulau/rsenginemc/blob/main/media/demo_studio_showcase.mp4">Watch full 720p MP4</a>.</sub>
</p>

---

## RSEngineMC Studio

Open the interactive 3D browser IDE directly at **[jackulau.github.io/rsenginemc](https://jackulau.github.io/rsenginemc/)** (no install required — edit, simulate, step live sub-tick Phases 0–5 with `+Sub` / `Shift+Right` and watch live 60 FPS interpolated B36 `moving_piston` & entity animations, toggle the **3D numbered sub-tick update-order & dashed-cyan QC/BUD overlay (`O`)**, open the **docked Logic-Analyzer Waveform Drawer (`G`)**, run 1-click **Spec-Free 3-Core or All-12 Multi-Version Diff (`Diff versions`)**, control deterministic `world_seed` RNG & run 1-click **8-seed sweeps**, undo/redo build edits (`Ctrl+Z`/`Ctrl+Y`), fork timeline branches, inspect 3D light/mob-spawning overlays, toggle Carpet Mod `movableBlockEntities`, run Web Worker test suites, browse all 109 templates with `Ctrl+K`, run 1-click Live WebAssembly Benchmarks, toggle Dark/Light UI, and drop/paste `.litematic` / `.schem` / `.nbt` / `.mcfunction` / `.zip` resource packs right in Chrome, Firefox, or Safari powered 100% client-side by the zero-dependency [`studio/rsforge.wasm`](studio/rsforge.wasm) core), or launch locally with **`python cli.py studio`** for native multi-core trials and the Headed Minecraft bridge.

<table>
  <tr>
    <td width="50%" align="center">
      <a href="media/studio_minecraft_gatehouse.png"><img src="media/studio_minecraft_gatehouse.png" alt="RSEngineMC Studio rendering a working Minecraft 2x2 Sticky Piston Gatehouse with its own original textures and live actuation" width="100%" /></a><br />
      <sub><strong>All 1,087 Minecraft 1.21.4 Blocks in Original Pixel Art</strong> (Daylight Mode)</sub>
    </td>
    <td width="50%" align="center">
      <a href="media/studio_block_browser.png"><img src="media/studio_block_browser.png" alt="RSEngineMC Studio searchable Creative Block Browser displaying all 1,087 Minecraft 1.21.4 blocks drawn in original pixel art, and the resource pack loader" width="100%" /></a><br />
      <sub><strong>Searchable 1,087-Block Creative Browser &amp; Pack Loader</strong> (<code>B</code>)</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="media/studio_causal_trace.png"><img src="media/studio_causal_trace.png" alt="RSEngineMC Studio rendering 3D causal backtrace arcs and sub-tick phase telemetry on Compact XOR Gate" width="100%" /></a><br />
      <sub><strong>Time-Travel, Git Branching &amp; 3D Causal Backtrace</strong> (Dark CAD Mode)</sub>
    </td>
    <td width="50%" align="center">
      <a href="media/studio_impulsesv_sorter.png"><img src="media/studio_impulsesv_sorter.png" alt="RSEngineMC Studio showing ImpulseSV item sorter with pixel-art dropped diamond entity, wall-climbing redstone wire, and hopper lock indicator" width="100%" /></a><br />
      <sub><strong>Storage-Tech ImpulseSV Sorter &amp; Pixel-Art Dropped Items</strong> (Daylight Mode)</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="media/studio_compactor_versions.png"><img src="media/studio_compactor_versions.png" alt="RSEngineMC Studio showing in-browser hill-climbing compaction (180 to 72 volume) alongside 8-version compatibility check with yellow 3D block highlights" width="100%" /></a><br />
      <sub><strong>AI Hill-Climbing Compactor (<code>180 → 72</code>) &amp; 8-Version Diff</strong></sub>
    </td>
    <td width="50%" align="center">
      <a href="media/studio_build_to_code.png"><img src="media/studio_build_to_code.png" alt="RSEngineMC Studio live Build-to-Code tab converting Minecraft 2x2 Piston Gatehouse into Plain English, Python, JS, Verilog, and Build DSL with clickable Signal Flow" width="100%" /></a><br />
      <sub><strong>Live Build-to-Code Decompiler &amp; Signal Flow</strong> (Plain, Python, JS, Verilog, DSL)</sub>
    </td>
  </tr>
</table>

| Studio Feature | What it gives you |
| :--- | :--- |
| **All 1,090 Minecraft Blocks in Original Pixel Art** | Universal lossless support for every Minecraft block through Java 26.1 (including Copper Chests, 3-bit Shelves, Bubble Columns, Beehives, Chiseled Bookshelves, Decorated Pots, Pointed Dripstone, Powder Snow, Wither Roses, and 1.13+ Waterlogging) with authentic 3D shapes (sloped flowing Water/Lava with 4-corner averaged heights, seamless Double Chests, recessed 4-bar Item Frames & Glow Item Frames, Hanging Signs & 16-angle Standing Signs/Banners, wall/ceiling Bells & Grindstones, lit Campfires, seam-free Beds, floating Enchanting Table spellbook, charged Respawn Anchors, honey Beehives, moist Farmland, corner-connecting Stairs, Fences, open Fence Gates, stacked tall Walls, Glass Panes/Iron Bars, translucent Slime/Honey with opaque inner cores, Beacons, Nether/End Portals, Decorated Pots, Scaffolding, Flowering Azalea, Big Dripleaf, Heavy Core, Dragon/Turtle Eggs, Sea Pickles, Brewing Stands with 3D bottles, Candles, Lanterns, directional Redstone Dust, and 3D Pointed Dripstone). Every block, item and mob texture is original art drawn in code (`studio/pixelart.js`, `studio/textures.js`): Studio ships no Minecraft textures and downloads none. If you own a resource pack, drop its **`.zip` / `.jar`** on the viewport; it is read in your browser and never uploaded. Press **`B`** to open the Creative Block Browser. |
| **World-Logic Light BFS, Mob Spawning & Auto Spawn-Proofing** | Real-time 16-bucket radix-BFS block/sky lighting (`time_of_day`, `weather`, `dimension`, Tinted Glass, version-accurate water opacity), Creeper-only trapdoor, Spider-carpet, Nether Ghast (`4.0` clearance), Wither Rose, and Ocean Monument Guardian (95% underwater sky-access rule) spawn verification, heightmap `LC` rate math, **Random tick speed** selector (`3 / 60 / 4096`), **3D Light & Spawn Overlay** toggle in the viewport, and 1-click **Auto spawn-proof** hill-climbing. |
| **Quick-Drop Builds, Template Gallery & Mobile UX** | Drag-and-drop or paste (`.mcfunction` / `.json`) any **`.litematic`**, **`.schem` (v2/v3)**, legacy MCEdit **`.schematic`**, Vanilla Structure **`.nbt`**, **`.mcfunction`**, or **`.json`** build with lossless BlockEntities, Entities, waterlogging, all 10 rail shapes & dyed Shulker Boxes (hold **`Shift`** to merge/paste beside the current world). Copy **compressed shareable URL permalinks (`#c=...` / `?tpl=...`)**, edit container inventories **slot-by-slot** (including Crafter slot locking + 1,124-item searchable picker), pick blocks with **Alt+Click / `C`**, focus any active entity with 1 click, press **`Ctrl+K`** for the searchable **73-Template Gallery**, **`?`** for shortcuts, toggle **Dark / Light UI** (with theme-aware tick ruler), or run the **1-click Live WebAssembly Benchmark Suite**. Full zero-overflow mobile UX (`360px`–`390px` phones) with chunked 16×16×16 static-cube WebGL batching, touch-safe pointer cleanup, Frame (`F`) button on compass, single-row horizontally-scrollable quick-bar & port strips, mobile speed/`+100 GT` actions, 1-tap selection pill, 2-row dock, safe-area inset, coarse thumb scrubber, scrollable hotbar/tabs, compact overflow menu, drawer backdrop, `+Sub` live sub-tick stepper, up to `400 tps` O(K) delta-stepped playback (`applySceneDelta`) with 60 FPS B36/entity interpolation, Amanatides–Woo 3D voxel DDA picking, and **`Watch 3D`** scenario replay. |
| **Live Build-to-Code Decompiler** | Converts any 3D Minecraft build into **Plain English pseudocode** (with automatic 0-tick `TRIGGER_DROP`, 2-GT spit, same-GT Phase 2 BED cascade, rail update-order, Wallstone/Leafstone, and CopperBulb timing notes), **executable Python**, **JavaScript**, **synthesizable Verilog HDL**, and **lossless `CircuitBuilder` Python DSL** (preserving `b.version`, `b.world_time`, `b.set_environment(...)`, all block states, sparse inventories + Shulker Boxes, and entities) — live in the **`Code`** tab as you build, via `python cli.py decompile`, or via MCP. |
| **3D Sub-Tick Order Overlay, Logic Waveform & Time-Travel** | Bounded-memory sparse-keyframe scrubbing forward and backward with delta-stepped playback (`timeline_step_delta`), automatic Git-style timeline branching when editing the past, **true live mid-tick sub-tick stepping** (`+Sub` / `Shift+Right` / `.` pausing inside Phase 1 TileTicks, Phase 2 Piston BlockEvents, Phase 3 B36, and Phase 4 Physics), **3D numbered sub-tick update-order badges (`1, 2, 3...`) & dashed-cyan Java QC/BUD arcs (`O`)**, **docked Logic-Analyzer Waveform Drawer (`G`)** synced with the tick ruler (digital, `0..15` analog, B36 transit & Phase 1–5 pips), 1-click **8-seed RNG sweep** in Trials, and **"Trace cause"** 3D Bezier causal backtrace. |
| **Compiled Static Signal-Graph JIT** | Register-only pure-shift SWAR bitmask JIT (`BitJit64` with branchless Mojang lamp algebra & 32-byte delay-2 ring) + `DirectBit64` (incl. `CopperBulb`) + zero-overflow 4-priority bitmask-wheel `DirectFlat16`/`DirectFlat64` Kahn topological DAG fast-path, verified 100% bit-exact against the 3D voxel simulator at **1.08B TPS** native (**53.91M×** vanilla 20 TPS) and **75.9M (Node) / 238.1M (Chromium) TPS** in WebAssembly (active switching every 2 GT, zero idle skipping). |
| **74 Living Mobs, Combat Tactics, Farms & Storage-Tech** | Full simulation & 3D rendering for **74 living mob types**, exact Mojang `ChestBlock.isChestBlockedAt` lid obstruction & Double Chest partner sync, exact Hopper 8-GT entity suction & Dropper→Hopper cooldown parity, Observer zero-false-positive inventory/Dispenser/Door/ChiseledBookshelf/3-pulse Sculk detection, extending piston sturdy-face retention, exact Java **Push+Pull Coral-Rail TNT Duping** (riding moved rails & B36 transit), **2×2 Giant Spruce/Jungle/Dark Oak Trees & Natural Distance-7 Leaf Decay**, **Narrow Technical-MC Item-Aligner Hitboxes** (open trapdoors, seamless double chests, glass panes, iron bars, chains, sea pickles, 1.5-tall fences/walls), **Minecart Slopes, 45° Diagonal Curves & Latched Activator Rail**, **Flush 2×2 Jeb Piston Door**, **2-Way Slimestone Flying Machines**, **Villager 5-Gossip Iron Golem Summoning + Water/Lava Kill Chamber**, **Nether Piglin Gold Bartering**, **0-GT Wallstone & 1-GT Leafstone/Scaffolding wires**, **Dripstone Lava/Water Cauldron & Mud→Clay**, **Basalt Generator**, **Auto Beehive Shears/Bottle Harvester**, **Froglight Farms**, **Furnace/Blast Furnace/Smoker 2× Smelters**, **Double Chests, Double Copper Chests, Lossless Shulker Boxes (incl. all 16 dyed colors) & 20-GT Composter Ready**, **Amethyst Sculk `floor(dist)` Resonance & 4-Warning Warden Summoning**, **Mace tactics** (Density/Breach/Wind Burst), **Wind Charges**, **24-entity cramming + Vine/Ladder/Scaffolding anti-cramming**, **Ender Pearl & Nether Portal 3×3 Chunk Loaders**, **4-Hopper Chest Boat Unloader (`36k items/hr`)**, **Carpet Mod `movableBlockEntities` (Chest/Furnace/QC Dispenser flying machines)**, **Dustless QC Tree Farm (UTF + Leaf Crusher)**, **Interleaved Slime/Honey Quarry**, **Exact 5-Wide No-Repeater 0-Tick Rail Update-Order Generator (Mojang `triggerEvent` + `TRIGGER_DROP`)**, **Flush Double Piston Extender**, **3-Stage 0-GT Instant Repeater Wire**, **4-Piston Feed Tape**, **Deterministic `world_seed` RNG & `rs.trials.sweep_seeds`**, **1.21 Auto-Crafter**, **Java 1.21.2+ Experimental BFS Wire Order**, and **64 built-in verified templates**. |
| **Visual-Block & Code Parallel Trials** | Author test suites with visual action/assertion blocks or JSON, run trials in parallel across CPU cores (or warm browser Web Worker pools), and **click any trial result to teleport Time-Travel straight to its exact tick**. |
| **In-Browser Formal Verify, Compaction & Live MC** | Run Truth Table, DPLL SAT Proof, Hazard Scan, Tileability Proof, **12-Version Compatibility Diff** (with 3D yellow block outlines), **In-Browser Hill-Climbing Compaction** with `Show before` / `Show after` toggle, and 1-click **Paste / Verify in Real Headed Minecraft 1.21.4**. |
| **X-Ray Cutaway & Camera Spline Video Editor** | Y-layer slicing, independent opacity sliders (Solid / Containers / Redstone), Signal Strength (`0–15`) labels, Catmull-Rom camera keyframes, and deterministic `.webm` cutaway video recording straight from the viewport. |

---

## Live Minecraft 1.21.4 verification

Checked against the real game: a rendered Minecraft Java 1.21.4 client connected to Mojang's `server-1.21.4.jar`, compared live with the Rust engine: **12/12 circuits, 51/51 vectors and sequential steps, 100% match**. Run it on your own copy of the game with the commands under [Headed verification](#4-headed-live-minecraft-java-1214-verification).

`examples/live_ingame_director.py` plays six live acts in your client:

| Act | Circuit | What happens on screen |
| :---: | :--- | :--- |
| **1** | `xor_bulky` → compact XOR | **Rust hill-climbing compaction.** Shrinks bounding-box volume by 60% (`180 → 72`), blocks (`87 → 35`), and latency (`10 → 6 GT`) while preserving formal DPLL SAT equivalence and zero glitches, then verifies all 4 input vectors live in Minecraft 1.21.4. |
| **2** | `not_gate` | **Physical in-world actor.** An optional Mineflayer `RedstoneAgent` right-clicks the lever (`bot.activateBlock`) while the headed player watches the torch and lamp invert. |
| **3** | `analog_subtractor` | **0..15 analog comparator subtractor.** Real lectern writable-book pages drive exact `Y = max(0, A - B)` wire signal strengths. |
| **4** | `slime_honey_pusher` | **Slime + honey + obsidian piston contraption.** A sticky piston drags slime and cargo along an obsidian track while adjacent honey stays unmoved. |
| **5** | `copper_bulb_tff` | **Minecraft 1.21 Copper Bulb T-flip-flop.** Single-block stateful toggle verified across consecutive rising-edge pulses. |
| **6** | `sticky_piston_tff` | **Exact Java 2-GT sticky-piston block spitting.** Deterministic 1-redstone-tick (2-GT) pulses spit and retrieve a Redstone Block in real time, followed by celebration fireworks. |

> [!IMPORTANT]
> **Headed verification policy.** Every Minecraft ground-truth path (`cli.py mc-verify`, `examples/demo_headed_minecraft.py`, `examples/live_ingame_director.py`, `rs_mc_verify_ground_truth`, and Studio `/api/mc/verify`) **requires** a real rendered Minecraft client player connected to the server, and refuses to run headless.

---

## What's inside

**RSEngineMC** (Python package `rsforge`) pairs a zero-dependency Rust simulation core (compiled to both native multi-core and WebAssembly) with everything redstone engineers and AI agents need to design, debug, decompile, formally prove, compact, and ship a build.

| Component | What it does |
| :--- | :--- |
| **Rust + WASM core** | Zero-dependency 4-phase game-tick physics engine with 32-slot bitmask timing wheel, exact Mojang `LevelTicks.runCollectedTicks` per-tick clearing, Mojang `PistonBaseBlock.triggerEvent` & 0-tick `TRIGGER_DROP`, 2-GT retracting-piston immovability, full 400-GT Brewing Stand brewing loop (`blaze_powder` fuel, multi-stage recipes, `dragon_breath→glass_bottle` slot-3 remainder, `has_bottle_0..2` Observer sync), curved-rail diagonal `sqrt(2)` speed cap & full-stroke Minecart Piston Bolts, swept Arrow/Trident raycast & trapdoor unsticking, Mojang `ExperimentalRedstoneWireEvaluator` (`Back→Front→Left→Right→Down→Up`), 1–40 block `Tripwire↔TripwireHook` lines, directional 6-GT `Crafter`, Java 1.20+ Sculk distance-power vs comparator-frequency split + 90-GT Shrieker cooldown & `can_summon` guard, Lectern 2-GT page-turn pulse & Jukebox disc automation, sleeping idle/locked Hoppers & Furnaces, connected-component incremental CSR `DustGraph` + L1 `resolve_piston_structure_fast`, packed 64-bit `FastCell` physics+redstone grid, O(1) resting-mob & `entity_meta_flags` physics, single-pass zero-alloc flat-grid `analyze_world_logic` (`29.1K scans/s`), deterministic `world_seed` RNG, 12 Minecraft eras (`Beta 1.7.3 → Java 26.1 + Bedrock 1.21`), 1,090 blocks, 74 living mobs, **109 verified templates**, radix-BFS light & mob-spawning engine, O(1) idle-skipping Delta Time-Travel (`1.09M TPS`), register-only SWAR Compiled JIT + lazy branchless 16-lane Timed DAG `DirectFlat16`, Build-to-Code decompiler, multi-core parallel trials, Storage-Tech, verifiers, and O(1) Zobrist-hashed local-DRC hill-climbers (`studio/rsforge.wasm`, SIMD128) |
| **3D Browser Studio** | Zero-build-step Three.js WebGL2 IDE (`studio/`, live at [jackulau.github.io/rsenginemc](https://jackulau.github.io/rsenginemc/)) with original pixel-art textures, 4-pass chunked WebGL batching (opaque/cutout/translucent-self-culling/dynamic — 11× fewer draw calls on large farms!) + analytical O(1) Ray-vs-Local-AABB DDA picking, all 74 mobs with distinct 3D parity silhouettes (incl. Bogged, Creaking, Zoglin, Husk, Phantom, Pillager/Evoker, Copper Golem, 3 Frog variants, Charged Creeper, Bee, Allay, Endermite), 16 Copper Bulb oxidation/lit states, recessed 3-bay wooden Shelves with pixel-art items, Brewing Stand glass flasks, live **Java-LCG / Bedrock MT19937 Slime Chunk Oracle** + `16×16` chunk borders, **Layer-by-Layer Survival Build Guide (`[` / `]` + Ghost `Y-1`) & Stack/Shulker BOM**, **3D Coordinate Measure Tool (`M`)**, searchable **109-Template Gallery (`Ctrl+K`)**, 3-Core & All-12 Spec-Free Version Diff, 1-click Live WebAssembly Benchmark Suite, zero-overflow mobile UX (`360px`+), O(K) `applySceneDelta` + 60 FPS B36/entity interpolation, Sponge `.schem` v3 & nested Shulker Box I/O, live `Code` tab, Time-Travel dock (`+Sub` + `world_seed`), warm Web Worker Trials, X-Ray Video Editor, and Headed MC bridge |
| **Python SDK & Unified CLI** | Fluent `CircuitBuilder` DSL (`block`, `fill_box`, `merge`, `set_environment(world_seed=...)`, `brewing_stand`, `chiseled_bookshelf`, `sign`, `bed`, `double_chest`, `shelf`, `copper_chest`, all 36 mob helpers, `circuit_bom`, `compose_circuits`, `tile_circuit`, `is_slime_chunk`, `find_slime_seeds`, `studio_url`/`decode_studio_url`, `render_diff_svg`), thread-safe persistent RPC client (`RedstoneEngine`), unified CLI (`bench`, `convert`, `bom`, `share-url`, `simulate`, `diff-versions`, `slice`, `waveform`, `render-svg`, `explain`, `trials`), and lossless pure-Python `.litematic` / `.schem` v2 & v3 / `.nbt` / `.mcfunction` I/O (incl. nested Shulker Boxes & Brewing/Sign/Jukebox/Beehive/Pot/Bookshelf BlockEntities) |
| **Code-Mode MCP server** | Spec-compliant **Code Mode** (`search`, `describe`, hardened sandboxed `execute` with structured error recovery hints, `rs.store`, `rs.circuit` `bom`/`compose`/`tile`/`patch_blocks`/`lint`/`transform`/`stats`, `rs.world` `is_slime_chunk`/`find_slime_seeds`/`spawn_proof`, `rs.io` `studio_url`/`decode_studio_url`/`inspect`, `rs.viz` `inspect_bundle`/`diff_svg`/`render_svg`, O(log T) `rs.verify.diff_versions`, `rs.bench.run`, `structuredContent`, tool `annotations`, MCP `resources`, `prompts`, `logging`, and Origin-guarded Streamable HTTP `/mcp`) plus full backward-compatible **32-tool** annotated legacy `rs_*` mode for AI agents |
| **Headed Minecraft verifier** | Live ground-truth checks in a real rendered Java 1.21.4 window, with a Spectator camera director and an optional Mineflayer in-world actor |
| **MuJoCo bridge** | MJCF compiler and closed-loop 3D physics co-simulation |

**Coverage**

- **Versions (12 profiles):** `java_beta_1_7`, `java_1_5`, `java_1_8`, `java_1_11`, `java_1_13`, `java_1_16`, `java_1_18`, `java_1_21`, `java_1_21_4`, `java_1_21_exp` (1.21.2+ Redstone & Minecart Experiments), `java_26_1` (Copper Age / Tiny Takeover: 3-bit Shelves, Copper Golems, Copper Chests, Copper Note Block Trumpet), and `bedrock_1_21`.
- **Blocks & Templates:** **1,090** Minecraft blocks, **74** living mobs, 5/9/27/54-slot inventories (incl. Double Chests, Double Copper Chests, Furnaces/Blast Furnaces/Smokers with wet-sponge `water_bucket` extraction, full 400-GT Brewing Stands, 4-slot 600-GT Campfires, Composters w/ full 1.21 fill table, 1.21 Auto-Crafters w/ container remainders, Lossless Nested Shulker Boxes, Beehives, Chiseled Bookshelves, Decorated Pots w/ 23 official sherds, Jukeboxes with 19-disc song timers & Hopper playing lock, Item Frames, Shelves, Copper Chests), and **109** built-in strictly-grounded verified templates (including **Horse, Camel, Tadpole & Wandering Trader Lab (#107)**, **Open-Water Fishing, Conduit & Raid Bell Rig (#108)**, **Anvil, Grindstone, Composter & Cauldron Workshop (#109)**, **Jukebox Allay Duplicator, Parrot Mimicry & Rabbit/Coral Lab (#104)**, **Axolotl Play Dead, Impaling/Loyalty Trident & Crossbow Piercing Arena (#105)**, **Swamp Slime Moon-Phase, Husk Drowning, Snow Golem & Cocoa Pod Lab (#106)**, Lingering Potion, Creeper Swell & Evoker Fangs Arena (#101), Beehive Harvest, Goat Ram & Ravager Stun Ranch (#102), Bedrock Potion Cauldron, Chiseled Bookshelf & Pufferfish Lab (#103), Witch Potion, Dyed Shulker & Cave Spider Combat Lab (#98), Nether Gold, Blaze & Cold Strider Farm (#99), Milestone 100: Aquatic, Sniffer & Underwater TNT Park (#100), Mob Spawner, Skeleton Disc, Charged Creeper Head & Silverfish Swarm Arena (#95), Frost Walker, Dripstone Growth, Mud→Clay, Copper Oxidation & Jukebox Lab (#96), Nether Hoglin, Piglin/Brute, Armadillo Scute, Ghast Fireball & Phantom Arena (#97), Auto Melon/Pumpkin, 7×5×7 Moss & 4-Slot Campfire Farm (#92), Stronghold 12-Eye End Portal, Cured Villager Trading Hall & 4-Crystal Dragon Ritual (#93), Powder Snow Boots, Snow Melt, Honey Slide, Bed Bounce, Flaming Arrow & Tripwire Lab (#94), Nether Portal Cascade, Soul Fire, Anvil Chip & Scaffolding Lab, Level-30 Enchanting Table, Turtle Hatchery & Enderman Dodge Lab, Slime Split, Fox Berry, Guardian Laser & End Crystal Lab, Pale Garden Creaking Heart, Warden Sonic Boom & Chorus Harvester Lab, Wither Boss Constructor, 100%-Drop TNT & Dispenser Parity Lab, Villager Curing, Raid Bell & Ominous Trial/Vault Lab, Nether Bed & Respawn Anchor Blast Chamber Lab, 1.21 Trial Potions, Breeze & Java 26.1 Copper Golem Lab, Villager Activator Rail, 72.7 m/s Blue Ice Boat, Cauldron & Dragon Egg Lab, Allay Non-Stackable Item Sorter, Lightning Rod 128-Block Storm Redirector & 4-Mob Converter Lab, Sponge 65-Block Drain, Kelp Bubble Elevator, Redstone-Ore BUD & Campfire Lab, Sculk Catalyst XP & Block Converter Farm, Big Dripleaf Tilt-Stage Trap & Redstone Head-Lock Showcase, Level-4 Full Beacon Pyramid & 4-Instrument Note Block Chime Sequencer, Automatic Multi-Stage Brewing Stand Potion Brewer, High-Speed Diagonal Piston Bolt, 3-Slice 1-Wide Tileable Multi-Item Sorter, 8-Furnace Super-Smelter, 1.21 Auto-Crafter Honey & Bottle Recycler, Java-LCG Slime Chunk Farm, 16-Channel 1-Hot Analog Redcoder, Java QC Instant Vertical Dropper Elevator, End-Dimension Enderman XP & Pearl Farm, 3×3 Spiral Piston Door, 1-Wide Shulker Box Unloader, Calibrated Sculk Frequency Decoder, Flush 2×2 Jeb Piston Door, 5-Wide No-Repeater 0-Tick Update-Order Generator, Carpet MBE Flying Machine, Dustless QC Tree Farm, Interleaved Slime/Honey Quarry, Double Piston Extender, 3-Stage 0-GT Instant Wire, Rotating Piston Feed Tape, 2-Way Slimestone Flying Machine, Push+Pull Java Coral-Rail TNT Duper, 4-Hopper Chest Boat Unloader, Villager Gossip Iron Farm, Nether Piglin Gold Bartering Farm, Portal Chunk Loader Rollercoaster, 0-GT Wallstone + 1-GT Leafstone Wires, Dripstone Lava Cauldron + Mud→Clay + Basalt Generator, and Auto Beehive + Froglight + Blast Furnace 2× Smelter).
- **World-Logic, Combat & 3D Physics:** flat radix-BFS lighting & mob-spawning analyzer (incl. Ocean Monument Guardian 95% sky-access rule, Nether Hoglin/Ghast & Wither Rose filter), auto spawn-proof hill-climber, exact vanilla `FlowingFluid.getSlopeDistance` 4-block water BFS + 1.13+ face-aware waterlogging + 2×2 infinite water sources, gravity & hanging Pointed Dripstone/Anvil crush, TNT & 0-GT stacked TNT Minecart explosions, **74 living mob types**, Shulker 1.17+ cloning & teleportation, Villager gossip Iron Golem summoning, Mace (Density/Breach/Wind Burst), Wind Charges, 24-entity cramming + Vine/Ladder/Scaffolding anti-cramming, Ender Pearl & 300-GT Nether Portal 3×3 chunk loaders, 0.875 Honey/Chest edge alignment & Honey horizontal top-riding, 4-Hopper Chest Boat unloader, and Amethyst Sculk `floor(dist)` resonance + 4-warning Warden summoning.

---

## Benchmarks

Run the unified benchmark suite anytime with **`python cli.py bench`** (or `--quick`, `--suite jit|verify|optimize|trials|physics|world|wasm`, `--json`, `--markdown`, `--save`, `--compare`), **`./engine/target/release/rsforge bench`**, MCP **`rs.bench.run()`**, or the **1-click Live WebAssembly Benchmark modal** inside Studio.

Measured on Windows 11 (32 CPU cores, `rustc --release`, `node v24.20.0`, Chromium WebAssembly, `Python 3.14`) with register-only even-tick SWAR JIT (`BitJit64` + 32-byte delay-2 ring), zero-allocation `DirectFlat16` Kahn topological DAG fast-path (0-tick analytic verification & 0-ns equal-delay glitch proof), in-place undo-log hill-climbing, `WorldFastFlags` voxel simulation, and division-free radix-BFS `LightGrid`:

| Benchmark | Workload | Measured Result | vs Vanilla 20 TPS |
| :--- | :--- | :--- | :--- |
| **Native Compiled Redstone JIT** (`rsforge bench`) | `cpu_pipeline_32` (39 nodes, 36 dust collapsed, stack-only `u64` bitmask-wheel `FastRepeaterPlan::run_active_toggle_u64` + `defer_block_sync`, active toggle) | **35.82B TPS** (Voxel: **25.28M TPS**, **100% Bit-Exact**) | **1.79B×** |
| **Browser WebAssembly Voxel & JIT** (`studio/rsforge.wasm`) | `cpu_pipeline_32` inside SIMD128 `rsforge.wasm` (warmed steady-state active toggle on `run_active_toggle_u64`) | **13.13M TPS** WASM Voxel · **20.81B TPS** WASM JIT (`83.54M TPS` cold 500k) | **1.04B×** |
| **Storage-Tech Voxel Sim** (`rsforge bench`) | `impulsesv_item_sorter` (20,000 GT, O(1) idle skip + sleeping hoppers + integer `max_stack==64` comparator fast path) | **20.00B TPS** (`0.001 ms`) | **1.00B×** |
| **Farm & Mob Physics Sim** (`rsforge bench`) | `beehive_froglight_smelter` (10,000 GT, inline air-only Arrow flight, L1 hopper-below & `has_grass_block` resting-Item fast-step) | **10.06M TPS** (`0.994 ms`, **`1.12×`** vs W20 base / **`30.5×`** vs v1!) | **503,170×** |
| **Glitch-Free Hill-Climber** (`rsforge bench`) | `xor_bulky` compaction + direct-populated `count_hazards_flat16_with_base` + pure-delay DRC skip (`180 → 72`) | **3.12 ms** (`1.04×` vs W20 base / `5.08×` vs v1) | — |
| **5-Wide 0-Tick Update Order** (`rsforge bench`) | 200 sub-tick rail-wave 0-tick cycles (`zero_tick_update_order`, 4,800 GT, `rail_bbox` Observer fast path + `interior_idx_1_or_2` + incremental `direct_mask` early-exit) | **633.8K TPS** (**`17.1×`** vs v1!) | **31,692×** |
| **Carpet MBE & 2-Way Slimestone** (`rsforge bench`) | 100 flights MBE Chest+Furnace+QC / 100 East+West bounce round-trips (`pos_near_dust` Observer fast path + `try_sticky_pull` zero-lookup + `cached_furnaces` `swap_remove` + L1 `FC_BIT_ANALOG`) | **1.30M TPS** MBE (**`1.09×`** vs W20 base!) · **1.61M TPS** 2-Way | **80,354×** |
| **Dustless QC Tree Farm (UTF)** (`rsforge bench`) | 100 full tree grow + QC harvest + leaf crush (zero-alloc `try_grow_sapling_dirty_ex` + `defer_b36_progress` + `FC_BIT_ANALOG`, 6,000 GT) | **766.6K TPS** (**`13.49×`** vs v1!) | **38,328×** |
| **Analog `16 × 16 = 256` Verification** (`rsforge bench`) | 2,000 × 256-vector 0..15 comparator subtractor verifications (zero-loop 1- & 2-reactive-node SSE2/simd128 `eval_dag_timed_verify_x16_n4_1out` + compact 1-out latency pass) | **96.06M vectors / sec** (`0.0027 ms / run` · `xor_verify`: **1.86M/s**) | — |
| **Formal Hill-Climb Compaction** (`rsforge bench`) | `xor_bulky` → SAT-verified compact XOR (`389` evals, SIMD128 `eval_dag_timed_verify_x16` + lazy `fail_fast`) | **3.30 ms** (`1.15×` vs W20 base; `180 → 72` vol, `10 → 6 GT`, `87 → 35` blocks) | — |
| **Parallel Logic Trials** (`run_trials`, `rsforge bench`) | 128 `xor_gate` trials × 40 GT (`DirectFlat16` cached `fast_2in_1out_meta` + single-walk `v.inputs.iter()`) | **128 / 128 PASS in 0.033 ms** (**`1.95×`** vs W20 base!) | — |
| **3D Light BFS & Mob-Spawning** (`rsforge bench`) | `creeper_trapdoor_farm` (379 blocks, 1-byte `OCC_LUT` directional half-block light + disjoint-BBox non-directional bypass + flat-2D SSE2/simd128 sky trace + biome/moon-phase spawn matrix) | **0.0123 ms / run** (`80,990` full 3D analyses/sec, **`1.54×`** vs W20 base `-3.35 ms`!) | — |
| **Delta Timeline Playback** (`bench_timeline_delta`) | `flying_machine_2way` native delta stepping (2,000 GT, `MovingEntry` + `FastCell` bit-43 dirty tracking) | **4.96M TPS** (**`0.0002 ms / frame`**!) | **248,000×** |
| **Active Suite Sum** (`rsforge bench`) | Combined active kernel runtime across all 13 native benchmarks (3-run best) | **54.71 ms** (**`-4.90 ms` / `1.09×`** vs W20 base, **`1.03×`** vs W19 — new all-time record!) | — |

---

## Verified against the real game

Every redstone and mechanical rule in the Rust core (`engine/src/`) has been differentially cross-checked against **8 official Mojang server binaries**.

| Suite | Checked against | Result |
| :--- | :--- | :--- |
| **Multi-version & Bedrock quirk matrix**<br />`examples/multi_version_quirk_suite.py` | Java `1.7.10`, `1.8.9`, `1.12.2`, `1.16.5`, `1.20.4`, `1.21.4`, `1.21.4 + redstone_experiments`, and Windows Bedrock Dedicated Server (`bedrock_1_21`) | **367 / 367**<br />100% |
| **Vanilla 1.21.4 quirk torture suite**<br />`examples/vanilla_quirk_suite.py` | Official Mojang `server-1.21.4.jar`: conductivity, strong/weak power, diodes, climb-bending, QC/BUD, comparators, pistons, observers, copper bulbs | **101 / 101**<br />100% |
| **Randomized 3D differential fuzzer**<br />`examples/differential_fuzzer.py` | 210 randomized multi-layer 3D static, dynamic, and chaos circuits vs. live Mojang 1.21.4 | **210 / 210**<br />13,754 voxels, 0 mismatches |
| **Replay of the real game**<br />`python/tests/test_live_golden*.py` | Recordings from rendered, signed-in Java 1.8.9, 1.12.2, 1.16.5, 1.20.4, 1.21.1, 1.21.4 and 26.1 clients: 101 quirks, 21 templates, random circuits cell by cell and some tick by tick, pets, falling blocks, TNT, minecarts, conversions, breeding, trader offers, Warden anger, camel poses, conduits, anvil wear | **137 / 137** tests |
| **Rust core unit tests**<br />`cargo test --release` | 4-phase tick physics, Wave 26 piston, comparator & sculk order and Bedrock villages, Wave 25 water, walls, sensors & parrots, Wave 24 pets, natural traders & conduit targets, Wave 23 llamas, bats, leads, enchanting & every animal's young, Wave 22 breeding, mules & trader offers, Wave 21 mounts, tadpoles, traders, open-water fishing, bells, vindicator doors, anvil & grindstone, Wave 20 Allay Jukebox dancing & Amethyst duplication, Parrot mimicry & Java/Bedrock cookie parity, Husk 2-stage water drowning & Hunger melee, Axolotl Play Dead / aquatic assist / variant-preserving Bucket scoop, Rabbit carrot raiding & Killer Bunny, Biome & Moon-Phase spawn matrix, Snow Golem snow trail & hot-biome melt, Crossbow Piercing & Java-only Spectral Arrows, Shield 5-GT raise & Axe 100-GT disable, Impaling & Loyalty Trident flight, Coral drying, XP Orb Mending repair & Cocoa pod growth, **74 living mobs**, **109 strictly-grounded templates (0 skip list)**, directional slab/stair light + `OCC_LUT`, `crop_layout`/`min_lights`/`mob_farm`/`mace_loadout`/`tnt_cannon`/compact-by-rebuilding optimizers, Compiled JIT + zero-loop SSE2/simd128 `DirectFlat16`, Parallel Trials, SAT/FSM/LTL-B/Tileability, 1,090 custom blocks | **122 / 122** pass |
| **WebAssembly + Browser `.litematic`/`.schem`/`.mcstructure`/`.mca` suite**<br />`node studio/test_wasm.mjs` | SIMD128 WASM Time-Travel, Delta Stepping (**`4.96M TPS`** native!), Live Sub-Tick Stepping, Branching, Causal, Active-Toggle Voxel (`13.13M TPS`) & JIT (**`20.81B TPS`** bench / `83.54M TPS` cold 500k), Storage-Tech Trials, all flagship Farms, World-Logic Light/Spawning + Biome/Moon-Phase matrix + Crop/Lantern/Mob-Farm/Mace/TNT-Cannon Optimizers + Enchanting 15-Shelf + Beacon/Conduit + Java-LCG Slime Chunks, **109 templates** (incl. **#107 Horse/Camel/Tadpole/Trader Lab**, **#108 Fishing/Conduit/Bell Rig**, **#109 Anvil/Grindstone/Composter/Cauldron Workshop**, **#104 Jukebox Allay/Parrot/Rabbit/Coral Lab**, **#105 Axolotl/Trident/Crossbow Arena**, **#106 Swamp/Husk/SnowGolem/Cocoa Lab**, #101–#103 Wave 19, #98–#100 Wave 18 Milestone, #95–#97 Wave 17, #92–#94 Wave 16, #89–#91 Wave 15, Pale Garden/Warden/Chorus, Wither/TNT/Dispenser, Villager Curing/Raid/Trial, Nether Blast Chamber, Breeze/Copper Golem, Allay Sorter, Lightning Rod, Sponge/Kelp, Sculk Catalyst, Big Dripleaf, Level-4 Beacon, Auto Brewing, Diagonal Piston Bolt, Multi-Item Sorter, Super-Smelter, Honey Crafter, Slime Chunk Farm, Redcoder, Droppervator, Enderman XP, 3×3 Spiral Door, Shulker Unloader, Calibrated Sculk, Jeb Door, 5-Wide 0-Tick Update Order, Carpet MBE, QC Tree Farm, Push+Pull Java TNT Duper), all **62 Timeline RPCs** (incl. 5 Wave 21 RPCs), Lossless Decompile DSL, `world_seed` RNG, 1,090 blocks, lossless `.litematic`/`.schem` v2 & v3 (w/ Biomes)/legacy `.schematic`/Bedrock `.mcstructure`/`.mca` region/Vanilla `.nbt`/`.mcfunction`/`.zip` datapack/merge round-trips | **37 / 37** pass |
| **Python SDK, Schematics, Studio, Code-Mode MCP, SVG Visualizer, CLI, Benchmarks & headed-guard suite**<br />`python -m unittest discover -s python/tests` | 62-RPC `TimelineSession`, replay of 3,354 recorded real-game situations, Wave 25 silent inputs, parrots & spears, Wave 24 pets & natural traders, Wave 23 llamas, leads & enchanting offers, Wave 22 breeding & trades, Wave 21 mount/fishing/anvil/grindstone/name-tag SDK, MCP & CLI, `optimize_mace_loadout` & `optimize_tnt_cannon` MCP/CLI/Visualizer integration, Wave 20 mob/environment 5-format schematic round-trips, Full Pure-Stdlib `.mca` Anvil Region write/inspect/inject round-trip, Sponge v3 Biomes & multi-subregion `.litematic`, Static Timing Analysis (`analyze_timing_paths`), `vcd_to_actions`, `JitSession.run_vectors`, `render_waveform_diff_svg` & interactive offline HTML report, MCP SSE `GET /mcp` + `notifications/progress` + `rs.store.snapshot`/`rollback` + STA/DRC CI gates, all 109 templates, unified `rsforge.bench`, World-Logic & 12-era tests, MuJoCo CartPole, headed verification enforcement | **265 / 265** pass |

---

## Capabilities

### Faithful multi-version mechanics

The complete technical specification is in [MECHANICS.md](MECHANICS.md).

| Area | Modeled behavior |
| :--- | :--- |
| **Tick engine** | Exact 4-phase 20 Hz game tick with Phase 0–5 sub-tick event logging & causal parent attribution: scheduled tile ticks (`-3`, `-2`, `-1`, `0`) → block events (pistons) → block entities (`MovingPiston` B36, hoppers) → world physics |
| **Power** | Strong vs. weak vs. wire power (`0..15`); dust auto-connection, dot, and cross; Target Block redirection; solid wire cutting; Glass / Top Slab / Glowstone / Copper Bulb upward-only diodes and climb-bending rules across versions |
| **Pistons** | Sticky-piston 1-RT (2-GT) block spitting and pull-back; quasi-connectivity (QC) and BUD; 12-block push limit; slime and honey non-sticking structures; obsidian immovability; glazed terracotta push-only non-stick; Java vs. Bedrock movable tile entities and soft inversion |
| **Storage-Tech & 1.21 Auto-Crafter** | Slot-accurate 5/9/27-slot inventories (Hoppers, Droppers, Dispensers, Barrels, Chests, Furnaces, Crafters, Shulker Boxes); exact `1`/`16`/`64` stack-size comparator math & Crafter disabled slots; 1.21 Auto-Crafter even-fill hopper distribution & recipe crafting; Shulker Box non-nesting & piston-break item drop; filter-aware hopper entity & minecart push/pull |
| **Entities, Mobs & Farms** | **74 living mob types** (exact hitboxes, HP, fall damage, Lava Blades held by non-collidable signs, campfires, magma, cactus, cramming + Vine/Ladder/Scaffolding bypass, Sheep grass-eating & shearing, Chicken egg-laying, Villager 5-gossip Iron Golem summoning, Piglin bartering, Shulker 1.17+ cloning & teleportation, Bee pollination, Frog magma eating, death loot & XP orbs); Normal/Hopper/Chest/TNT Minecarts & Chest Boats (through-block Hopper Minecart suction, 4-Hopper Chest Boat unloader, Detector Rail 20-GT hold + analog signal, Powered Rail brake/relaunch/bumper bounce, Activator Rail TNT priming); Armor Stands (Stone Plate, Slime bounce, Water/Bubble Columns); Boats; Projectiles & Piston Trident Killers; inventory-driven Dispensers (shears, bone meal, flint & steel, fire charges, water/lava/powder snow buckets, shulkers, minecarts, spawn eggs); Piston crop & column-plant harvesting (`bamboo`, `sugar_cane`, `melon`, `pumpkin`, `wheat`, `cactus`); item merging & 6000-GT despawn |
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
| 7 | **Cross-version & Bedrock race verifier** | `verify_cross_version`<br />`verify_bedrock_determinism` | Verifies compatibility across all 12 eras and randomized Bedrock piston update orders |

### Hill-climbing & automated compaction

- **Compaction:** smooth continuous fitness shaping that transitions onto a **verified manifold** (`score >= 10,000`) to minimize bounding-box volume, worst-case latency (GT), component count, and glitch count, with optional tileability enforcement and Pareto frontier tracking.
- **TNT cannon optimizer** (`optimize_tnt_cannon`): tunes repeater delays and adds/removes propellant charges (with `max_charge_tnt`, random restarts, exhaustive mode, out-of-reach reporting, block diffs, and capped shot logs) to hit target `(X, Y, Z)` coordinates with hard zero self-damage.

### MuJoCo 3D physics co-simulation

RSEngineMC compiles Minecraft redstone contraptions directly into **MuJoCo MJCF `.xml`** scenes, and supports closed-loop co-simulation where a **Minecraft redstone circuit** acts as the real-time controller balancing a MuJoCo CartPole.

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

### 1. Open RSEngineMC 3D Studio (Online or Local)

- **Try instantly online (zero install):** **[https://jackulau.github.io/rsenginemc/](https://jackulau.github.io/rsenginemc/)** — runs 100% client-side in WebAssembly with Web Worker trials, full block & entity editing, and drag-and-drop `.litematic` / `.schem` / `.zip` resource packs.
- **Or launch locally** (adds multi-core native Rust trials and the Headed Minecraft 1.21.4 bridge):

```bash
python cli.py studio
```

Opens `http://127.0.0.1:8765/`. Drag and drop any `.litematic`, `.schem`, `.schematic`, `.nbt`, `.mcfunction`, `.json`, or texture pack `.zip`/`.jar` straight onto the canvas.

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

# Verify WebAssembly + Browser .litematic/.schem/Build-to-Code/World-Logic/Farms suite in Node.js (37 suites)
node studio/test_wasm.mjs

# Run all 26 Python SDK, World-Logic, .litematic, Studio, Build-to-Code, Farms, Code-Mode MCP, SVG Visualizer, Benchmarks, MuJoCo & headed-guard tests
python -m unittest discover -s python/tests -v

# Run unified native + WASM benchmark suite (supports --quick, --suite, --filter, --json, --markdown, --save, --compare)
python cli.py bench --suite all
```

### 3. Offline verification, World-Logic, Build-to-Code, unified benchmarks & hill-climbing

```bash
python cli.py templates
python cli.py versions
python cli.py bench --suite all --markdown
python cli.py world-logic creeper_trapdoor_farm --version java_1_21_4
python cli.py spawn-proof creeper_trapdoor_farm --objective mob_farm
python cli.py decompile xor_gate --lang python
python cli.py decompile minecraft_piston_door --lang dsl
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

RSEngineMC includes a zero-dependency **Code-Mode MCP server** (stdio JSON-RPC 2.0 + optional loopback HTTP `/mcp`) modeled on progressive-disclosure code execution: instead of dumping 32 heavy JSON tool schemas into an agent's context window, default **Code Mode** exposes **3 lean tools** (`search`, `describe`, sandboxed `execute` with persistent `rs.store`) plus readable MCP `resources` & templates (`rsenginemc://guide/code-mode`, `rsenginemc://mechanics/versions`, `rsenginemc://mechanics/entities`, `rsenginemc://templates/{name}`, and vision-ready **`rsenginemc://snapshot/{circuit_id}.svg`** isometric vector renders with numbered sub-tick badges & dashed cyan QC/BUD arcs). Agents can chain template loading, block edits, world-logic analysis, simulation, waveform inspection (`rs.timeline.waveform`), SVG snapshots (`rs.sim.render_svg`), deterministic RNG sweeps (`rs.trials.sweep_seeds`), verification, and hill-climbing in a **single round-trip**, while legacy `rs_*` tools remain 100% callable (or pass `--mode full` to expose all 32 individual schemas).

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

```bash
# Default Code Mode (3 tools: search, describe, execute + MCP resources)
python cli.py mcp

# Code Mode with loopback Streamable HTTP endpoint (/mcp)
python cli.py mcp --mode code --http 127.0.0.1:4312

# Full legacy schema mode (all 32 rs_* tools)
python cli.py mcp --mode full
```

<details>
<summary><strong>Code-Mode Python SDK namespaces &amp; all 32 legacy MCP tools</strong></summary>

<br />

| Group | Code-Mode `rs.*` API | Legacy `rs_*` Tools |
| :--- | :--- | :--- |
| **Discover & Import** | `rs.templates.*`, `rs.versions.*`, `rs.io.load` | `rs_list_templates`, `rs_list_versions`, `rs_load_template`, `rs_load_schematic` |
| **Build, Entities & Decompile** | `Circuit(...)`, `rs.store`, `rs.sim.{ascii,render_svg,drc,decompile}` | `rs_create_circuit`, `rs_edit_blocks`, `rs_spawn_entity`, `rs_render_ascii`, `rs_render_svg`, `rs_drc`, `rs_decompile_circuit` |
| **World-Logic & Spawning** | `rs.world.analyze`, `rs.world.optimize` | `rs_analyze_world_logic`, `rs_optimize_world_logic` |
| **Simulate, Debug & Bench** | `rs.sim.{run,open,step,close}`, `rs.timeline.{open,step,step_delta,step_subtick,waveform,seek,edit_at,switch_branch,causal_backtrace}`, `rs.trials.sweep_seeds`, `rs.jit.{compile,step,benchmark,bench_active}`, `rs.bench.run`, `rs.verify.trials` | `rs_simulate`, `rs_causal_backtrace`, `rs_timeline_waveform`, `rs_jit_benchmark`, `rs_run_trials` |
| **Verify** | `rs.verify.{truth_table,sat,fsm,temporal,hazards,tileable,cross_version,bedrock_determinism,physics}` | `rs_verify_truth_table`, `rs_verify_symbolic_sat`, `rs_verify_fsm`, `rs_verify_temporal`, `rs_verify_hazards`, `rs_verify_tileable`, `rs_verify_cross_version`, `rs_verify_bedrock_determinism`, `rs_verify_physics` |
| **Optimize** | `rs.optimize.hill_climb` (`rs.opt`), `rs.optimize.tnt_cannon` | `rs_hill_climb`, `rs_optimize_tnt_cannon` |
| **Export & Live MC** | `rs.io.{export,decompile}`, `rs.mc.{verify_ground_truth,deploy}` | `rs_export`, `rs_mc_verify_ground_truth`, `rs_mc_deploy` |

</details>

---

## Project layout

| Path | Contents |
| :--- | :--- |
| [`studio/`](studio) | Zero-build-step 3D Browser Studio (deployed to [GitHub Pages](https://jackulau.github.io/rsenginemc/); Three.js + `rsforge.wasm` + 1,090-block catalog + 74-mob 3D entities + 109-Template Gallery + O(K) `applySceneDelta` + Amanatides–Woo 3D Voxel DDA picking + 3D Sub-Tick Order &amp; QC/BUD Overlay + Docked Waveform Drawer + Live WASM Benchmarks + Dark/Light UI + 3D Light/Spawn Overlay + original pixel-art textures + `.litematic` I/O + X-Ray Video Editor) |
| [`engine/`](engine) | Zero-dependency Rust core (`cargo build --release` + `wasm32-unknown-unknown`) |
| [`python/`](python) | `rsforge` Python SDK, unified `rsforge.bench` + `rsforge.cli`, `.litematic`/`.schem` I/O, Studio server, zero-dep isometric/waveform SVG renderer, spec-compliant Code-Mode + 32-tool MCP server, and 26-test suite |
| [`minecraft_bridge/`](minecraft_bridge) | Local Mojang server setup and the optional Mineflayer in-world actor |
| [`examples/`](examples) | Demos, headed verification suites, fuzzer, and benchmarks |
| [`media/`](media) | Studio showcase GIF/MP4, Studio screenshots and MuJoCo renders |
| [`.github/`](.github) | GitHub Actions CI + GitHub Pages static Studio deployment workflows |
| [`cli.py`](cli.py) | Unified CLI shim (`rsforge.cli`): `studio`, `bench`, `world-logic`, `spawn-proof`, `decompile`, `jit-bench`, `templates`, `versions`, `show`, `verify`, `cross-verify`, `climb`, `cannon`, `mujoco-export`, `mc-verify`, `mc-server`, `mcp` |
| [`MECHANICS.md`](MECHANICS.md) | Full 12-era redstone, world-logic, entity & 3D physics specification |

<details>
<summary><strong>Full file tree</strong></summary>

<br />

```text
rsenginemc/
├── README.md
├── MECHANICS.md              # Full 12-era redstone, world-logic, entity & 3D physics specification
├── LICENSE                   # MIT License
├── cli.py                    # Unified CLI (studio, world-logic, spawn-proof, decompile, jit-bench, verify, climb, mc-verify, mcp, ...)
├── .github/
│   └── workflows/
│       ├── ci.yml            # GitHub Actions CI (Rust 122 tests, WASM build, Node 37 suites, Python 265 tests)
│       └── pages.yml         # Automated GitHub Pages static deployment of studio/
├── media/                    # Studio showcase GIF/MP4, screenshots & MuJoCo renders
├── studio/                   # Zero-build-step 3D Browser IDE (Chrome, Firefox, Safari, Mobile)
│   ├── index.html            # IDE layout (3D viewport, Quick-Drop HUD, Time-Travel + Waveform dock, 6-tab inspector + 4 modals)
│   ├── style.css             # Flat Dark/Light CAD engineering UI theme & zero-overflow mobile layout
│   ├── app.js                # Studio controller (O(K) Delta/Sub-Tick Time-Travel, Waveform Drawer, 1-Click Seed Sweep, 64-Template Gallery, Live Benchmarks, World-Logic, Build-to-Code, JIT, Trials)
│   ├── renderer3d.js         # Three.js Minecraft-accurate geometry, 74 mobs & entities, O(K) applySceneDelta, Amanatides-Woo DDA picking, 3D Sub-Tick Order & QC/BUD overlay, live B36 renderer, in-place visual patching, buried culling & Recorder
│   ├── textures.js           # Original block, item & mob art + optional resource pack reader + icon cache
│   ├── pixelart.js           # Original 16x16 tiles for stone, wood, ores, plants, glass, chests and more
│   ├── mc_catalog.json       # Complete MIT-clean 1,090-block Minecraft catalog through Java 26.1 (shapes, categories, RGB fallbacks)
│   ├── wasm_bridge.js        # Zero-dep WASM loader (reusable scratch buffer) + warm Web Worker pool / native dispatcher
│   ├── trial_worker.js       # Browser Web Worker for non-blocking WASM trials & RPC
│   ├── nbt.js                # Zero-dep browser Gzip + Binary NBT + .litematic/.schem/.schematic/.nbt/.mcfunction I/O
│   ├── entity_fields.js      # Which NBT tag holds each entity field (same table as python/rsforge/entity_fields.py)
│   ├── rsforge.wasm          # Compiled zero-dependency Rust core
│   └── test_wasm.mjs         # Node.js ESM verification suite (37 suites covering WASM, 109 templates, Jeb door, 0-tick, MBE, TNT duper, giant trees, active JIT, World-Logic, Farms & NBT)
├── engine/                   # Zero-dependency Rust core
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs            # Shared library root for native binary + wasm32-unknown-unknown (46 release tests)
│       ├── fast_hash.rs      # Zero-dep FastHasher/FastMap/FastSet, DenseGrid3D, PosBitSet & PowerScratch hot-path arenas
│       ├── json.rs           # Zero-dependency RFC 8259 JSON parser/serializer (streaming write_to)
│       ├── versions.rs       # 12 Minecraft editions/eras (Java Beta 1.7.3 -> Java 26.1 Copper Age + Bedrock 1.21)
│       ├── types.rs          # 3D voxel grid, 1,090 Minecraft blocks, waterlogging, 74 mobs, Shelf/CopperChest, ChestBoat, ItemFrame, ports
│       ├── storage.rs        # Slot-accurate inventories (Hopper/Chest/CopperChest/Shelf/Shulker/Crafter/Bookshelf/Pot) & comparator math
│       ├── world_logic.rs    # Flat radix-BFS Light Engine, Mob Spawning (creeper/spider/slime/fortress/guardian/hoglin/ghast), heightmap LC, crops & copper
│       ├── mechanics.rs      # Cached CSR DustGraph, Java1_21Exp BFS wire order, glass diodes, target redirect, QC, pistons, ItemFrame & Copper Trumpet
│       ├── physics.rs        # Gravity/Anvil/Dripstone, vanilla 4-block fluid BFS, TNT duping/stacked carts, 74 mobs, Mace, Wind Charges, Cramming, Pearls, Portals
│       ├── sim.rs            # Exact 4-phase game-tick engine, WorldFastFlags, 300-GT/Pearl Chunk Tickets, 8-GT Hoppers, 4-Hopper Chest Boat, Phase 0–5 logger
│       ├── timeline.rs       # Bounded sparse-keyframe Time-Travel, delta stepping, Git-style timeline branching & Causal Backtrace
│       ├── compiler.rs       # Zero-alloc DirectFlat16+DAG / DirectBit64 (incl. CopperBulb) / zero-overflow bitmask-wheel DirectFlat64 + register-only BitJit64 SWAR JIT (525M native / 238M WASM TPS)
│       ├── decompile.rs      # Live Build-to-Code decompiler (Plain English + 0-tick/BED timing notes, Python, JS, Verilog HDL & lossless Build DSL)
│       ├── trials.rs         # Multi-core `std::thread::scope` parallel trial runner with DirectFlat16 fast-path, world_seed RNG & exact failure ticks
│       ├── drc.rs            # Version-aware design rule checker
│       ├── verify.rs         # DirectFlat16/DAG truth-table/analog, SAT, FSM, LTL-B, 0-ns equal-delay hazards, tileability, 12-version cross-verify, physics
│       ├── optimize.rs       # Multi-core undo-log zero-clone hill-climbing, UCB1 bandit operators, SpawnProof/MobFarm & TNT cannon
│       ├── interactions.rs   # Player interactions: mounts, fishing, bells, name tags, anvil & grindstone use
│       ├── item_work.rs      # Anvil & grindstone rules, enchantment table, durability & repair materials
│       ├── library.rs        # 109 verified templates (Flush 2x2 Jeb Door, logic, 0-tick, MBE, QC tree farm, farms, TNT duper, flying machine, World-Logic, Pearl Stasis, 26.1 Copper Age, Storage-Tech)
│       ├── rpc.rs            # Shared JSON-RPC dispatcher + unified native bench for CLI & WebAssembly
│       ├── wasm_api.rs       # Zero-dep `extern "C"` WebAssembly ABI (`alloc`, `dealloc`, `rpc_call`, `rpc_result_len`)
│       └── main.rs           # Native CLI + persistent stdio JSON-RPC + `bench [--json] [--quick] [--filter]`
├── python/
│   ├── pyproject.toml
│   ├── rsforge/
│   │   ├── cli.py            # Unified CLI entry point (`rsforge` / `cli.py`)
│   │   ├── bench.py          # Unified Native + Synthesis + WASM benchmark runner, Markdown formatter & baseline regression comparator
│   │   ├── dsl.py            # Fluent `CircuitBuilder` 3D redstone, world-environment, real-block & 33-mob/entity DSL
│   │   ├── client.py         # Thread-safe persistent Python RPC wrapper (`RedstoneEngine`)
│   │   ├── schematics.py     # Pure-Python `.litematic`, `.schem` v2/v3, `.nbt` reader/writer + inventories
│   │   ├── entity_fields.py  # Which NBT tag holds each engine entity field, shared by the importers and exporters
│   │   ├── mc_assets.py      # Builds studio/mc_catalog.json (block ids, shapes, base colours)
│   │   ├── studio_server.py  # Local Studio HTTP server + `/api/rpc` + Headed MC bridge
│   │   ├── mc_server.py      # Headed server manager, RCON, camera/HUD director, recorder, verifier
│   │   ├── mujoco_bridge.py  # Lazy-import MJCF 3D compiler, OpenGL renderer, closed-loop co-simulator
│   │   ├── mcp_server.py     # Spec-compliant Code-Mode (`search`/`describe`/`execute` + hardened sandbox + `rs.bench.run` + `rs.timeline.waveform` + `rs.sim.render_svg` + `rs.trials.sweep_seeds` + HTTP `/mcp`) + 32-tool legacy MCP
│   │   ├── export.py         # `.mcfunction` & Sponge Schematic v2 `.schem` (gzipped NBT)
│   │   ├── visualizer.py     # Pure-stdlib isometric & waveform SVG renderer + 2.5D isometric/layer slicer/HTML viewer
│   │   └── agent_loop.py     # Autonomous CEGIS verification + hill-climbing synthesis loop
│   └── tests/
│       ├── test_entity_roundtrip.py # Every entity field through every schematic format, Python and Studio
│       └── test_suite.py     # 26 end-to-end Rust + Python + WASM/Studio + World-Logic + Farms + .litematic + Build-to-Code + Lossless DSL & Delta Parity + SVG + MCP + Benchmarks + MuJoCo tests
├── minecraft_bridge/
│   ├── setup_server.py       # Downloads official Mojang server-1.21.4.jar (SHA-1 verified), writes lab config
│   ├── bot.js                # Optional Mineflayer stdio JSON-RPC actor (`activate_block`, `block_at`, `entities`)
│   └── package.json
└── examples/
    ├── demo_verify_and_climb.py       # SAT + FSM + LTL-B + tileability + hill-climbing + exports
    ├── demo_physics_and_versions.py   # Multi-version compatibility matrix + 3D physics + TNT cannon
    ├── demo_mujoco_redstone.py        # MJCF compilation & redstone-brain MuJoCo CartPole
    ├── demo_headed_minecraft.py       # Headed 12-circuit live verification suite (optional `--record`)
    ├── live_ingame_director.py        # Cinematic 6-act Spectator camera director
    ├── vanilla_quirk_suite.py         # Headed 101-probe vanilla 1.21.4 quirk torture suite
    ├── multi_version_quirk_suite.py   # Headed multi-version & Bedrock differential suite
    ├── differential_fuzzer.py         # Headed randomized 3D redstone fuzzer (static / dynamic / chaos)
    ├── bedrock_iron_farm_decor.py     # Which decorations near a Bedrock iron farm break it (published rules, not compared with the game)
    └── benchmarks.py                  # Rust engine throughput benchmarks
```

</details>

---

## License

MIT License. See [LICENSE](LICENSE).

**NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.** Minecraft is a trademark of Microsoft Corporation; the name and block ids are used here only to say what the simulator models.

This repository contains no Minecraft textures, sounds, models or jars, and Studio does not download any. Its art is original and covered by the MIT license above. Mojang server jars, used only for the optional checks against the real game, are downloaded by you from Mojang through `minecraft_bridge/setup_server.py` under [Mojang's EULA](https://www.minecraft.net/eula). A resource pack you drop into Studio stays in your browser and keeps its own license.
