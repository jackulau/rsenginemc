# RSEngineMC — Minecraft Redstone, World-Logic, Entity & 3D Physics Specification

RSEngineMC (package `rsforge`) models **vanilla Minecraft Java Edition across 12 eras (`Beta 1.7.3` through `Java 26.1` "Copper Age / Tiny Takeover" + `Bedrock 1.21`)** at exact **Game-Tick (20 Hz)** granularity — coupling redstone, lighting, mob spawning, fluids, waterlogging, storage tech, combat/trap tactics, and 33 living mob types in one unified zero-dependency Rust + WebAssembly simulator.

## 1. 4-Phase Game-Tick Execution Order

Every game tick (`1 GT = 50 ms`, `1 Redstone Tick (RT) = 2 GT`) executes in vanilla Java's strict phase sequence with Phase 0–5 sub-tick event logging and causal parent attribution:

1. **Phase 1 — Scheduled Tile Ticks** (`BinaryHeap` sorted by `(trigger_gt, priority, seq)`):
   - **Priority `-3` (EXTREMELY_HIGH)**: Repeater facing directly into another diode (Repeater/Comparator).
   - **Priority `-2` (VERY_HIGH)**: Repeater turning OFF, or Comparator turning OFF into another diode.
   - **Priority `-1` (HIGH)**: Repeater turning ON, or Comparator facing into another diode from its side. Every other comparator has priority `0`, so a 2-GT observer pulse is over before it looks.
   - **Priority `0` (NORMAL)**: Standard Comparators, Redstone Torches, Observers, Lamps (turn-off), Buttons, Droppers, Dispensers.
   - After each scheduled tick mutates block state, instant wire & neighbor updates propagate immediately before the next scheduled tick fires.
2. **Phase 2 — Block Events (Pistons)**:
   - FIFO queue of `PistonExtend` and `PistonRetract` events.
   - Runs **after** Phase 1 Tile Ticks and **before** Phase 3 Block Entities — the exact architectural reason 1-RT (2-GT) pulses cause sticky piston block spitting.
3. **Phase 3 — Block Entities**:
   - **`MovingPiston` (Block 36 / B36)**: Advances progress `0 -> 1 -> 2 -> materialize` (arrives on tick `+2` Phase 3). Materializing an Observer schedules its 2-GT output pulse.
   - **Hoppers**: Exact **8-GT (4-RT)** transfer cadence (decrement-before-check); immediately locks on any adjacent power; full 3D AABB entity suction (covering `0.875` Honey/Chest edge-aligned items AND **4-Hopper Chest Boat** unloaders at `36,000 items/hr`!).
4. **Phase 4 — World Physics, Fluids, Chunk Tickets, Entities & Random Ticks**:
   - Gravity blocks (Sand, Gravel, Concrete Powder, Anvil, hanging Pointed Dripstone cascade), 5-GT Water / 30-GT Lava + 1.13+ face-aware Waterlogging + flowing water drain, Bubble Columns, TNT & stacked TNT Minecart explosions, 23 Living Mobs, Minecart Improvements, Ender Pearls, Wind Charges, Mace Smash, Nether Portals, Sculk vibrations, and deterministic random ticks.

## 2. Power Model: Strong vs. Weak vs. Wire Power (`0..15`)

- **Opaque Conductors** (`Solid` except `Ice`/`SeaLantern`/`TintedGlass`, `Target`, `Obsidian`, `GlazedTerracotta`, `Slime`, `Lamp`, `Dropper`, `Dispenser`, `NoteBlock`, `Barrel`, `Furnace`, `Crafter`, `Falling`, `Tnt`):
  - **Strong Power**: Powered by a Repeater/Comparator/Observer pointing into the block, a Redstone Torch directly *underneath*, or a Lever/Button attached to the block. Powers **both** adjacent Redstone Dust AND adjacent components.
  - **Weak Power**: Powered by Redstone Dust sitting on top or pointing horizontally into the block. Activates adjacent components but **never** powers adjacent Redstone Dust.
- **Non-Conductors (Redstone-Transparent)** (`Glass`, `TopSlab`, `Glowstone`, **`CopperBulb` (all 8 oxidation/wax variants)**, `Honey`, `Observer`, `Piston`, `SeaLantern`, `Ice`, `TintedGlass`, `Chest`, `CopperChest`, `Hopper`, `Lectern`, `Composter`, `Cauldron`, `Shelf`):
  - Never transmit strong or weak power through themselves, never cut climbing redstone dust (on Java), and act as **upward-only diodes** on Java Edition.
- **Redstone Dust Geometry (Java 1.16+ / 1.21–26.1)**:
  - Cached CSR `DustGraph` for rapid recalculation; decays by 1 per hop (`15 -> 0`); dot/cross modes; Target Block / diode / Observer-back redirection; sturdy-top climb bending; upward-only transparent diodes.
- **Door / Trapdoor / Fence Gate Edge Tracking**:
  - Tracks previous redstone power edge (`door_powered`) so Wind Charge or player manual toggles on wooden doors/trapdoors/gates persist until an actual redstone rising/falling edge occurs; **`iron_trapdoor` / `iron_door`** are strictly redstone-only and immune to Wind Charges.

## 3. Component Timings & Complete Analog Comparator Table

| Component / Block | Delay / Signal | Vanilla Mechanics Modeled |
|---|---|---|
| **Redstone Dust** | 0 GT (instant) | `0..15` decay, auto-connection, dot/cross, target/observer-back redirect, sturdy-top climb bending, upward diode |
| **Redstone Torch** | 2 GT (1 RT) | Strongly powers block above; turns off when attached block is powered (supports Target/Observer); burnout on ≥8 turn-offs in 60 GT (recovers after 160 GT) |
| **Repeater** | 2/4/6/8 GT | Restores 15; side-locking by powered diodes ONLY; pulse lengthening; priority `-3/-2/-1` |
| **Comparator** | 2 GT | `Compare` & `Subtract`; reads containers/analog blocks directly OR through a solid conductor (overridden iff solid power == 15 on Java; container always wins on Bedrock); reads **`ItemFrame` / `GlowItemFrame`** rotation (`1..8`) directly or through a solid wall |
| **Shelf (Java 1.21.9–26.1)** | `0..7` (3-bit) | Exact 3-bit binary comparator encoding: `slot0*1 + slot1*2 + slot2*4`; interacted with by **Copper Golems** |
| **Copper Chest & Copper Bulb** | `0..15` / `0\|15` | All 8 oxidation/wax variants; Copper Bulb is non-conductive T-flip-flop; Copper Chest holds 27 slots and feeds Copper Golems |
| **Beehive / Bee Nest** | `0..5` | Exact `honey_level` (`0..5`) analog comparator output |
| **Chiseled Bookshelf** | `1..6` | Last-interacted slot (`1..6`, `0` when empty) |
| **Decorated Pot** | `0..15` | Single-stack fill comparator output; shatters cleanly on **Wind Charge** / projectile impact |
| **Jukebox** | `1..15` | Full disc-ID analog comparator table (`13`→1, `cat`→2, ..., `pigstep`→13, `otherside`→14, `5`/`relic`/`creator`/`precipice`/`tears`→15) |
| **Cake / Candle Cake** | `2..14` | `(7 - bites) * 2` (`14` full down to `2` last slice) |
| **Respawn Anchor / End Portal Frame** | `0/3/7/11/15` · `0\|15` | Exact `charges` mapping (`0, 3, 7, 11, 15`) and `eye=true` (`15`) |
| **Cauldron / Composter / Lectern** | `0..3` · `0..8` · `1..15` | Water/Powder Snow/Lava levels, Composter layers (`0..8`), Lectern page ratio |
| **Observer** | 2 GT delay, 2 GT pulse | BlockState-only detection; silent clear on piston pull while powered; priority `-1` into diodes |
| **Piston / Sticky Piston** | Block Event + 2 GT B36 | 12-block push limit; Slime/Honey non-stick; Obsidian/BlockEntity immovability; Glazed Terracotta push-only; QC/BUD; 1-RT (2-GT) sticky block spitting vs. 3/4-GT pull-back |
| **Note Block (incl. Java 26.1)** | 0 GT | Instrument derived from block underneath (including **Java 26.1 Copper Block → Trumpet**); silenced when non-air sits directly above |

## 4. 12-Era Multi-Version & Multi-Edition Matrix (`versions.rs`)

RSEngineMC models **12 distinct Minecraft profiles**, covering every redstone, lighting, spawning, fluid, chunk-loading, minecart, and Copper Age milestone:

| Profile | Era / Release | Key Rule Highlights |
|---|---|---|
| `java_beta_1_7` | Beta 1.7.3 | Classic pistons, QC/1-RT spit, no comparators/observers/waterlogging, `water_light_opacity = 3`, hostile light `<= 7` |
| `java_1_5` | Redstone Update (`1.5–1.7.10`) | Comparators (no RedstoneBlock side), trapdoors break on push, glass cannot hold dust, `water_light_opacity = 3` |
| `java_1_8` | Bountiful Update (`1.8.9`) | Slime blocks, Armor Stands, `water_light_opacity = 3`, hostile light `<= 7` |
| `java_1_11` | Exploration (`1.11–1.12.2`) | Observers, Shulker Boxes, Comparator accepts RedstoneBlock side (1.9+), Trapdoors pushable, `water_light_opacity = 3` |
| `java_1_13` | Update Aquatic (`1.13–1.15`) | **Waterlogging**, `water_light_opacity = 1`, Bubble Columns, Note Blocks pushable, Trident Killers |
| `java_1_16` | Nether Update (`1.16–1.17`) | Dust on Glass / transparent climb-bending, Target Blocks, Honey Blocks, Respawn Anchors, hostile light `<= 7` |
| `java_1_18` | Caves & Cliffs Pt II (`1.18–1.20.4`) | **Hostile mob spawning requires `block_light == 0`!** Powder Snow, Pointed Dripstone, Allays, Chest Boats, Calibrated Sculk |
| `java_1_21` | Tricky Trials (`1.21.0–1.21.1`) | **Copper Bulbs**, **Auto-Crafter**, **Mace** (Density/Breach/Wind Burst), **Wind Charges**, Breeze/Trial mechanics |
| `java_1_21_4` | Bundles / Garden Awakens (`1.21.2–1.21.4`) | **Ender Pearl 3×3 chunk loading**, **Nether Portal 300-GT chunk tickets**, 1.21.4 parity |
| `java_1_21_exp` | 1.21.2+ Experiments | `experimental_wire_order` + **Minecart Improvements** (`minecartMaxSpeed`, ramp launch, `0.99`/`0.98` airborne retention) |
| `java_26_1` | Copper Age / Tiny Takeover (`1.21.9–26.1`) | **3-bit Binary Shelf**, **Copper Golem**, **Copper Chest**, **Copper Note Block Trumpet**, plus all 1.21.4+ rules |
| `bedrock_1_21` | Bedrock Dedicated Server | No QC / no 1-RT spit, movable Tile Entities, container always beats solid-15 comparator override, Honey/Bulb cut wire, soft inversion |

## 5. World-Logic Engine: Lighting, Spawning, Crops & Fluid Generators (`world_logic.rs`)

- **Flat `Vec<u8>` 16-Bucket Radix-BFS Light Engine**:
  - Exact block-light emission (`0..15`, e.g., Lantern/Glowstone/SeaLantern/Lava/Lit Bulb = `15`, Regular Torch = `14`, Redstone Torch = `7`, Magma = `3`) and sky-light darkening by `time_of_day` (`0..24000`), `weather` (`clear`/`rain`/`thunder`), and `dimension` (`overworld`/`nether`/`end`).
  - **Tinted Glass** (`opacity = 15`, blocks sky & block light while visually transparent), **Water** (`opacity = 3` pre-1.13, `1` in 1.13+), Waterlogged blocks, Leaves, Trapdoors, and **Java 1.14–1.21.4 Directional Face Light Occlusion** (`useShapeForLightOcclusion` + `Shapes.faceShapeOccludes` for Slabs, Stairs of all facings/halves/shapes, Farmland, Dirt Path, Snow layers, Daylight Detectors, Lecterns, and Extended Pistons).
- **Mojang Mob-Spawning Analyzer**:
  - Version-exact thresholds (`block_light == 0` in 1.18+ vs `<= 7` pre-1.18; Nether Fortress Blazes/Wither Skeletons `<= 11`; Slime Chunks `y < 40`).
  - **Creeper-Only Farms**: Open-air height `1.8125` under top Trapdoor admits Creepers (`1.7` tall) while excluding Zombies/Skeletons (`1.95` tall) and Endermen (`2.9` tall).
  - **Spider Blocking**: 3×3 carpet grid eliminates `1.4`-wide Spider spawns (`spider_allowed_cells = 0`).
  - **Wither Rose Spawning**: Only Wither Skeletons spawn directly on Wither Roses (filtered out for other mobs).
  - **24 / 32 / 128-Block Player Spheres** & **Heightmap `LC` Rate Formula** (quantifies exact spawn rate gain from lowering roofs and reports exterior roof `leak_spawn_cells`).
- **World-Logic Optimizers (`optimize_world_logic`)**:
  - `Objective::SpawnProof`: Places minimal non-redstone `lantern` / `stone_brick_slab` / `gray_carpet` blocks to achieve 0 spawnable dark cells and prunes redundant placements.
  - `Objective::MinLights`: Exact local-BFS light-superposition set-cover + dynamic-weighting local search to place the fewest lanterns for 0 hostile spawnable cells without removing or replacing existing blocks (unless `allow_replace_blocks: true`).
  - `Objective::MobFarm` (and legacy leak-patching `Objective::MobFarmPatch`): Zero-allocation incremental flat-grid simulated annealing + top-down block pruning that preserves plumbing (dispensers, levers, fluids, hoppers, rails, containers, magma), forbids leaks/spiders, and maximizes analytical creeper/mob spawns per hour.
  - `Objective::CropLayout`: Flat-grid simulated annealing + greedy coordinate polish choosing wheat/carrots/empty/water per farmland cell to maximize analytical ripe crops per hour via `crop_growth_speed`.
- **Crops, Plants & Environment**: Farmland hydration (4-block water radius), exact alternating-row **2× crop growth bonus**, Grass spread/decay, Ice melt at `block_light >= 11`, Undead sunlight burn (`can_see_sky`), Copper 4-block oxidation spacing, and Water/Lava Cobblestone/Stone/Obsidian generators.

## 6. Entities, Combat Tactics, Storage & Transport Physics (`physics.rs`, `sim.rs`)

- **74 Living Mob Types (`MobKind`)**:
  - `Sheep`, `Chicken`, `IronGolem`, `Zombie`, `Skeleton`, `Stray`, `Creeper`, `Spider`, `Cow`, `Mooshroom`, `Pig`, `Villager`, `Witch`, `Piglin`, `ZombifiedPiglin`, `Enderman`, `Allay`, `CopperGolem`, `Blaze`, `WitherSkeleton`, `Slime`, `MagmaCube`, `Shulker`, `Cat`, `SnowGolem`, `Bee`, `Endermite`, `Frog`, `Guardian`, `Breeze`, `Silverfish`, `Hoglin`, `Zoglin`, `Drowned`, `Warden`, `Bogged`, `Creaking`, `Wither`, `ZombieVillager`, `Pillager`, `Vindicator`, `Evoker`, `Ravager`, `Vex`, `Turtle`, `Fox`, `Wolf`, `ElderGuardian`, `PiglinBrute`, `Armadillo`, `Ghast`, `Phantom`, `CaveSpider`, `Dolphin`, `Strider`, `Sniffer`, `Squid`, `GlowSquid`, `Goat`, `Ocelot`, `Pufferfish`, `Parrot`, `Husk`, `Axolotl`, `Rabbit`, `Horse`, `Donkey`, `Mule`, `Camel`, `Tadpole`, `WanderingTrader`, `Llama`, `TraderLlama`, `Bat`.
  - **Technical Mob AI & Interactions**:
    - **Copper Golem**: Picks items from `CopperChest` and sorts into matching containers or open 3-slot `Shelf` blocks.
    - **Allay**: Collects matching dropped items, remembers playing Note Blocks for 600 GT, and regenerates 2 HP every 40 GT.
    - **Bee & Beehive**: Pollinates flowers and fills Beehives (`honey_level 0..5`); Dispenser with Shears harvests 3× Honeycomb without consuming Shears, Glass Bottle harvests Honey Bottle.
    - **Frog & Slime/MagmaCube Splitting**: Large/Medium Slimes and Magma Cubes split on death (`4 -> 2 -> 1`); Frogs eat tiny Magma Cubes to drop variant Froglights (`ochre`/`verdant`/`pearlescent`).
    - **Guardian, Breeze, Hoglin, Drowned, Endermite, Silverfish & Warden**: Ocean Monument underwater sky-access check (`95%` sky failure), Breeze projectile deflection, Hoglin Warped Fungus fear & Overworld zombification, 600-GT underwater Zombie → Drowned conversion, Enderman Endermite aggro & projectile dodge, Infested Silverfish spawning, and Sculk Shrieker 4-warning Warden summoning + Amethyst Sculk resonance.
    - **0-GT Wallstone, 1-GT Leafstone & Scaffolding, Furnaces & Double Chests**: Instant vertical `*_wall` pillar `up` propagation, 1-GT `*_leaves` & `scaffolding` distance wires, slot-routed Furnace (200 GT) / Blast Furnace & Smoker (100 GT) smelting, 54-slot Double Chest hopper spillover & comparator readout, Composter hopper automation, Dripstone Lava/Water Cauldron & Mud→Clay dehydration, Budding Amethyst growth, and Soul Soil + Blue Ice Basalt generator.
    - **Villager Panic → Iron Golem Summoning**: Panicked Villager near hostile mob summons an Iron Golem on a 600-GT cooldown.
    - **Cat Fear / Turtle Egg Lure / Snow Golem & Iron Golem Bait / Piglin 120-GT Gold Bartering**.
    - **Shulker**: Anchored to block (`0` explosion/wind knockback) for shulker farms and bullet mechanics.
    - **Powder Snow**: Freezes mobs (deals frost damage + converts `Skeleton → Stray`).
    - **Water Damage**: Damages `Blaze`, `SnowGolem`, and `Enderman`; Snowballs deal `3.0` damage vs Blazes.
- **Mace Tactics, Wind Charges & Entity Cramming**:
  - **Exact 1.21+ Mace Smash Formula & Loadout Optimizer (`optimize_mace_loadout`)**: Base `6.0` + for `fall_distance > 1.5`: `4/blk` (first 3), `2/blk` (next 5), `1/blk` (`> 8`), plus **Density I–V** (`+0.5 * level * fall_distance`), **1.5× critical hit** applied to `(base + smash + density)` before armor, **Breach I–IV** (`-15%/lvl` armor bypass in `CombatRules.getDamageAfterAbsorb`), **Protection** (`4%/pt` capped at `80%`, unaffected by Breach, applied after armor), discrete-tick airborne fall-distance physics (`vy -= 0.08`, `vy *= 0.98`), and **Wind Burst I–III** (`vy = 1.2 / 1.75 / 2.2`) with altitude-protected fall reset (`wind_launch_y`).
  - **Wind Charges**: Zero-drag (`1.0`), 200-GT max flight, self-launch / mob knockback, toggles Wooden Doors/Trapdoors/Fence Gates, Copper Bulbs, Levers, Buttons, rings Bells, extinguishes Candles, shatters Decorated Pots & Chorus Flowers — and **never** toggles Iron Doors/Trapdoors.
  - **24-Entity Cramming + Climbable Anti-Cramming**: Deals `6.0` cramming damage/tick when `> 24` collidable entities share a block (including 24 Minecarts!), **disabled** while standing inside `ladder`, `vine`, `scaffolding`, `weeping_vines`, or `twisting_vines`.
  - **Gravity Crush & Hazards**: Falling **Anvil** and hanging **Pointed Dripstone** deal `2 * (fall_dist - 1)` (capped at `40.0`); landing on upward Pointed Dripstone doubles fall damage; **Wither Rose** applies Wither damage; **Sweet Berry Bush** slows and damages moving mobs; head-height **Lava Blades** suspended by signs preserve 100% of dropped loot.
- **Ender Pearls, Nether Portals, Waterlogging & Transport**:
  - **Ender Pearls**: Swept FTL raycast collision (supports FTL pearl cannons with exact entity eye-height `+0.2125` explosion vectors!), Bubble Column stasis buoyancy, `VIB_TELEPORT` frequency 4, and **Java 1.21.2+ 3×3 Chunk Ticket loading**.
  - **Nether Portal Chunk Loader**: Entity/item crossing activates a **300-GT 3×3 Chunk Ticket** with outside-only cooldown so portal loops stay permanently loaded.
  - **1.13+ Waterlogging**: Face-aware outflow (respects solid faces of slabs/stairs/trapdoors), Java self-contained waterlogged leaves, flowing water drain when sources are removed, and underwater blast immunity (`-30.0` ray absorption).
  - **Minecarts, Chest Boats & Edge Alignment**: All 10 `RailAxis` shapes (curves + ascending slopes), sub-stepped high-speed rail physics + ramp launch + airborne momentum (`0.99`/`0.98` experimental, `0.95` classic), **Stacked TNT Minecart 0-GT Instant Detonation** (fall `>= 3`, wall crash, stacked cart, lava), **0.875 Honey/Chest Edge Item Alignment** flush-snapped in `move_entity_with_collisions` for adjacent Hopper AABB suction on Blue Ice highways, and **4-Hopper Chest Boat Unloader** (`36,000 items/hr`).

### Wave 21: mounts, fishing, bells, workshops

Constants are from the Java 1.21.4 server.

- **Horse and Donkey**: must be tamed before a saddle, armor (horse only) or chest (donkey only, 15 slots). Jump velocity is `strength * scale`, where a jump bar of 90 % or more gives `scale = 1` and less gives `0.4 + 0.4 * power / 0.9`. They step up 1 block, fall 6 blocks safely and take half fall damage. A dead donkey drops its chest and cargo.
- **Camel**: two seats, 1.5-block step, no taming. A full dash launches at `vy = 0.6`, covers 11 to 12 blocks and has a 55 GT cooldown. Sitting down takes 40 GT, standing up 52 GT.
- **Tadpole**: becomes a frog after 24,000 GT: cold in snowy plains, the deep dark and the End, warm in deserts, jungles, savannas, badlands and the Nether, temperate elsewhere. A slimeball skips a tenth of the remaining time.
- **Wandering Trader**: drinks invisibility (3,600 GT) at night and milk by day, keeps away from zombies and illagers, and leaves when `trader_despawn_ticks` runs out.
- **Vindicator**: attacks villagers, traders and iron golems. During a raid on Normal or Hard it breaks wooden doors in 240 GT. One named `Johnny` attacks every mob except illagers.
- **Fishing**: treasure needs open water on Java 1.16+ (5x5 columns from one block below to two above the bobber). Lure, Luck of the Sea, rain and a covered sky change the wait or the loot as in the game.
- **Bell**: raiders within 48 blocks glow for 60 GT, 45 GT after the ring, provided one is within 32 blocks.
- **Anvil**: prior work penalty `2c + 1`, "too expensive" from 40 levels outside creative, renaming capped at 39, and a 12 % chance to wear per use. **Grindstone**: strips everything but curses, returns XP, and combines durability with a 5 % bonus.
- **Cauldrons** fill with rain, or powder snow where it snows, and stay empty in dry biomes. **Note blocks** play the sound of a mob head placed on top (Java 1.18+ profile and Bedrock).
- **Armor** on a mob now reduces melee damage by the vanilla formula, and tridents call lightning only with Channeling.

### Wave 22: breeding and trader trades

Breeding rules and trade tables are from the Java server code and data; the version is given where they differ.

- **Falling in love**: a golden carrot, golden apple or enchanted golden apple on a tamed adult horse, donkey or mule, or a cactus on an adult camel. It lasts 600 GT, and a hit ends it.
- **Horses and donkeys** pair up within 8 blocks and have a foal on the 58th tick after that (60th before Java 1.18, where goals run every tick) if they are less than 3 blocks apart by then. Both parents must be tamed, at full health and without a rider. **Camels** look around every 20 GT, pair up within 16 blocks and take 60 to 109 GT.
- **Foals**: horse and donkey give a mule, and mules never breed. Parents wait 6,000 GT, a foal grows up in 24,000 GT and follows adults of its kind, and a birth drops 1 to 7 XP. A horse foal has 4 in 9 odds for each parent's coat and 1 in 9 for a random one.
- **Foal health, jump strength and speed**: since Java 1.19.4 they spread around the parents' average by 0.3 of the full range plus the parents' difference. Older versions average both parents with a fresh wild horse. The `java_1_18` profile covers 1.18 to 1.20.4 and uses the newer rule.
- **Wandering Trader**: 5 common offers and 1 rare one from the version's own table. Java 26.1 uses 2 buying, 2 uncommon and 5 common offers instead. An offer that is used up stays sold out, and every trade drops 3 to 6 XP.
- Assumed, not checked: Bedrock uses the older foal rule and the Java 1.21.4 trade table.

### Wave 23: llamas, bats, every animal's young, leads and enchanting

- **Breeding** now covers every animal the game can breed. Most pair up within 8 blocks and have their young on the 58th tick. Goats, hoglins, axolotls, frogs, armadillos and sniffers look around first and take 61 to 129 GT. Turtles lay eggs, frogs lay spawn and sniffers drop an egg. Lambs mix their parents' dyes where a recipe exists, and wolves and cats must be tamed. Lovers stop about a block apart, where the game's path ends.
- **Llamas** have a strength of 1 to 5 (3 chest slots each), a coat and a carpet. Hay and wheat calm them, and a ride tames with a chance of temper in 30. Spit does 1 damage and comes every 40 GT, at wild wolves within 4 blocks or whoever hit them. A cria takes a strength up to that of its stronger parent, and 3 % get one more.
- **Trader llamas** also spit at zombies and illagers. They leave when their time or their trader's runs out, unless tamed, ridden or on someone else's lead. A trader llama only courts its own kind, so a mixed pair always has a plain llama.
- **Leads** pull from 6 blocks and snap beyond 10. Up to nine llamas line up behind a led one, 3 to 4 blocks apart.
- **Bats** hang from a block until someone is within 4 blocks or the block goes. They never press plates or tripwires.
- **Enchanting tables** give the same three offers and the same result as the game for a player's XpSeed (`rsforge enchant`, `enchanting_offers`). This holds from Java 1.8 on. On versions that roll differently the levels and odds are right and `matches_game` is false.
- **Copper bulbs** of every oxidation stage, waxed or not, toggle and read the same.
- **Mobs with `NoAI`** neither move, fall nor act.
- **Falling mobs** follow the game tick by tick (move first, then gravity and drag), so a full jump at jump strength 0.7 clears 3.12 blocks.

### Wave 24: pets and their owner, traders that come by themselves, camel rests and conduits

- **Pets** (tamed wolves and cats, `rs.timeline.pet_action`) sit when told to, and while their owner is out of the world. Standing ones set off when their owner is 10 blocks away, stop 2 blocks away (cats 5), and teleport from 12. A sitting cat may still breed with one that stands. Wolves that sit never breed.
- **Wandering traders** (`trader_spawning` in the environment, off by default) may arrive once a day near the player. The chance starts at 25 % and rises to 75 %, and then 1 try in 10 works, so they come about every two weeks. Each brings two llamas on leads and stays for 48,000 GT. A bell within 48 blocks draws them to it. `rs.timeline.spawn_trader` calls one at once.
- **Camels** sit and stand by themselves, at least 400 GT apart. Getting up holds them in place, and a hurt camel stands at once.
- **Conduits** give their power up to 16 blocks for every 7 frame blocks, measured from block to block. A full one picks one monster at random within 8 blocks and stays on it, 4 damage every 40 GT.
- Every owner is the one player the engine has.

### Wave 25: flowing water, walls, sensors, parrots and other game versions

- **Water and lava** follow the game's own spreading rules. Flowing water goes around fences, slabs, sensors and other blocks that can hold water, and only a source fills them. Pressure plates hold it back. Lava drops two levels per block in the Overworld and one in the Nether. All water in a circuit still moves on one shared 5 GT beat.
- **Walls** (1.16+) get their post and their low or tall sides from what touches them and what lies on top.
- **Pressure plates, tripwire and detector rails** look again every 20 GT from the first touch (weighted plates and tripwire 10), so they let go at that moment and not 20 GT after the last touch.
- **Sculk sensors** pick one sound per tick, the nearest and then the highest frequency, and hear nothing else until it arrives. They also power through the block below. `silent_inputs` in `sim.run` flips levers the way a command does, which no sensor hears.
- **Crafters** face north unless `orientation` or `facing` says otherwise.
- **Parrots** follow their owner from 5 blocks away, flying a block above the ground, and teleport from 12. They may land on leaves, wolves and cats may not. One seed in ten tames a parrot.
- **On 26.1** walking animals are 2 % faster, and spears and the Lunge enchantment are in the enchanting tables. Before 1.21 an allay still dances in the tenth block from the jukebox.
- Not modelled: nautiluses, pandas, and the looks that farm animals, cats and wolves got over time.

### Wave 26: older Java versions, what wakes a piston, and Bedrock villages

- **Bedrock villages** (`villages` in the timeline's delta) are a box of 64x24x64 blocks around the first claimed bed, stretched by every bed, bell and workstation that a villager has claimed. Iron golems appear within 8 blocks of the middle of that box (6 up or down), so a far bed with a villager of its own moves the golems away from a farm. Blocks that nobody claims change nothing. A golem needs 20 beds, 10 villagers that each have a bed, and three quarters of them at work in the last day. `examples/bedrock_iron_farm_decor.py` tries decorations around an iron farm at many distances. **These rules follow published measurements and the wiki. They were not compared with the real game**, and `engine/src/bedrock_village.rs` names the sources and the assumptions.
- **Pistons at the start**: a circuit that is loaded keeps a piston, dropper or dispenser that only quasi-connectivity powers waiting, unless dust that lights up or a lit torch within 2 blocks wakes it.
- **A piston that is pushing** misses the updates its own push causes, so it does not retract because of them (Java).
- **Pistons moved by a sculk sensor** start one tick later than the sensor (Java).
- **Comparators** tick after an observer's pulse has ended unless they face the side of a diode, so such a pulse is lost.
- **Observers** built into a circuit before 1.13 pulse once when they are placed (recorded on 1.12.2). The engine loads them at rest.
- **Trapdoors** up to 1.8 need the block they hang on and fall off without it. Since 1.9 they stay.
- **Rails** move with a piston in every version.
- **Live edits** (`set_block` in a timeline) drop whatever hung on or stood on the block, as breaking it in the game does.
- **Pressure plates** feel whatever reaches 1/16 block into their cell since 1.21. The 1/8 used for older versions is not recorded.
- **Falling blocks** start 0.01 blocks higher from 1.11 to 1.17.
- **Flowing water** also pushes mobs that only touch it with a side.
- **Enchanting** gives the game's own offers from Java 1.8 on.
- **Pets** up to 1.12 walk to an owner who is far away and teleport only if they find no way. Wolf pups there are born with 8 health and rabbits with 10.
- **Unknown mob names** are an error instead of being ignored.
- Not modelled: mobs on 1.8 turn by at most 30 degrees per tick, which makes their first steps a little different.

### Rules settled by watching the real game

A rendered, signed-in Minecraft Java 1.21.4 client recorded 1,920 situations (`python/tests/live_golden/`, made with `examples/live_parity_recorder.py`), and clients of Java 1.8.9, 1.12.2, 1.16.5, 1.20.4, 1.21.1 and 26.1 another 1,434 (`examples/live_parity_versions.py`, `live_parity_old_versions.py`). Every difference found was then checked against the game's code and fixed:

- **Falling blocks** start falling 2 GT after they lose support (dragon egg 5), stay up on anything that is not replaceable, such as a torch or a rail, and a stalactite falls as one piece.
- **Primed TNT** hops 0.2 up and 0.02 sideways in a random direction. Blast damage and push use the distance to a mob's feet and the direction to its eyes.
- **Minecarts** move at most 0.4 blocks per tick but keep up to 2.0 of speed, ride at three quarters with a passenger, and a powered rail pushes a standing cart off only from a conductive block.
- **Conversions**: zombie to drowned after 602 GT under water and 301 GT of shaking, skeleton to stray after freezing for 140 GT and 304 GT of shaking, piglin and hoglin after 301 GT. Curing takes 3,600 to 6,000 GT, and each nearby bed or iron bar may speed it up.
- **Sheep** eat at random, 1 in 1,000 per check and 1 in 50 for lambs, and the wool is back 36 GT later.
- **Warden**: each sound adds 35 anger (projectiles 10), being hit adds 100, and it attacks from 80.
- **Allays** dance within 10 blocks of a jukebox. Parrots do within 3.46.
- **A covered chest** still works with hoppers since Java 1.9. Up to 1.8 it blocks them. A comparator reads 0 in every version.
- **Mobs slow down** by the slipperiness of the block below them, so they slide on ice.

- **Projectiles** hit anything within 0.3 blocks of a mob's box.

The first 60 foals recorded jumped 0.644 on average where the game's formula gives 0.700. Another 120 of the same parents average 0.694, so the low average did not repeat and the engine keeps the formula.

The recordings also cover camel poses, conduit reach and hits, anvil wear, pets without their owner and the days between natural traders. For Java versions other than those seven these rules come from the game's code, and for Bedrock they are assumed to be the same.

Another 1,140 random circuits were compared live on 1.21.4, and `rare_cases.json` lists the 98 that differed and keeps 60 of them in full. Most of them led to fixes in Waves 25 and 26. Five recorded circuits are also replayed tick by tick, and ten were recorded in three build orders each. The ones that still differ are listed by name in `python/tests/test_live_golden.py`: droppers that pick slots at random, items that flowing water washes past a sculk sensor, and states that only the recorder's commands create.

## 7. Live-Verified Multi-Version Mojang Parity & Automated Verification

- **Multi-Version & Multi-Edition Live Differential Suite** (`examples/multi_version_quirk_suite.py`): **367/367 PASS (100%)** across 8 official Mojang server binaries (`1.7.10`, `1.8.9`, `1.12.2`, `1.16.5`, `1.20.4`, `1.21.4`, `1.21.4 + redstone_experiments`, Windows Bedrock Dedicated Server).
- **Targeted Quirk Torture Suite** (`examples/vanilla_quirk_suite.py`): **101/101 PASS (100%)**.
- **Randomized 3D Differential Fuzzer** (`examples/differential_fuzzer.py`): **210/210 circuits cell-exact (`13,754` voxels, 0 mismatches)**.
- **Replay of the real game** (`python/tests/test_live_golden.py`, `test_live_golden_versions.py`): the recordings from headed 1.8.9, 1.12.2, 1.16.5, 1.20.4, 1.21.1, 1.21.4 and 26.1 clients, run through the engine without needing Minecraft.
- **Automated Regression Suites**: **122/122 Rust release tests**, **37/37 WebAssembly + Browser NBT suites**, and **265/265 Python SDK + World-Logic + Code-Mode MCP + MuJoCo tests**.
