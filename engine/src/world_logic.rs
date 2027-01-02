use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use crate::json::{pos_to_json, vec3_from_json, vec3_to_json, Json};
use crate::types::{
    Block, Circuit, ContainerKind, Dir, EntityKind, FluidKind, GravityKind, Material, Pos,
    MC_FLAG_CONDUCTIVE, MC_FLAG_STURDY_TOP, MC_FLAG_TRANSPARENT,
};
use crate::versions::MinecraftVersion;

// ============================================================================
// 1. WORLD ENVIRONMENT (TIME, WEATHER, DIMENSION, PLAYER SPHERE, BIOME FLAGS)
// ============================================================================

/// Overworld weather state affecting celestial sky darkening, daylight detectors,
/// thunderstorm daytime mob spawning, and undead sunlight burning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Weather {
    #[default]
    Clear,
    Rain,
    Thunder,
}

impl Weather {
    pub const fn as_str(self) -> &'static str {
        match self {
            Weather::Clear => "clear",
            Weather::Rain => "rain",
            Weather::Thunder => "thunder",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "clear" | "sun" | "sunny" => Some(Weather::Clear),
            "rain" | "rainy" | "downfall" => Some(Weather::Rain),
            "thunder" | "thunderstorm" | "storm" => Some(Weather::Thunder),
            _ => None,
        }
    }
}

/// Minecraft dimension controlling sky light availability and eligible mob tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Dimension {
    #[default]
    Overworld,
    Nether,
    End,
}

impl Dimension {
    pub const fn as_str(self) -> &'static str {
        match self {
            Dimension::Overworld => "overworld",
            Dimension::Nether => "nether",
            Dimension::End => "end",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "overworld" | "the_overworld" => Some(Dimension::Overworld),
            "nether" | "the_nether" => Some(Dimension::Nether),
            "end" | "the_end" => Some(Dimension::End),
            _ => None,
        }
    }

    pub const fn has_sky_light(self) -> bool {
        matches!(self, Dimension::Overworld)
    }
}

/// Wave 20 Gap #6: Minecraft biome selector driving Swamp Slime Moon-Phase spawning,
/// MushroomFields/DeepDark zero-hostile rules, Desert Husk & SnowyPlains Stray overrides,
/// and Snow Golem temperature trails / hot-biome melting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Biome {
    #[default]
    Plains,
    Swamp,
    Desert,
    SnowyPlains,
    MushroomFields,
    DeepDark,
    Jungle,
    Badlands,
    Savanna,
}

impl Biome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Biome::Plains => "plains",
            Biome::Swamp => "swamp",
            Biome::Desert => "desert",
            Biome::SnowyPlains => "snowy_plains",
            Biome::MushroomFields => "mushroom_fields",
            Biome::DeepDark => "deep_dark",
            Biome::Jungle => "jungle",
            Biome::Badlands => "badlands",
            Biome::Savanna => "savanna",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "plains" => Some(Biome::Plains),
            "swamp" | "swampland" | "mangrove_swamp" => Some(Biome::Swamp),
            "desert" => Some(Biome::Desert),
            "snowy_plains" | "snowy_tundra" | "ice_spikes" | "snowy_taiga" => Some(Biome::SnowyPlains),
            "mushroom_fields" | "mushroom_island" => Some(Biome::MushroomFields),
            "deep_dark" => Some(Biome::DeepDark),
            "jungle" | "bamboo_jungle" | "sparse_jungle" => Some(Biome::Jungle),
            "badlands" | "mesa" => Some(Biome::Badlands),
            "savanna" => Some(Biome::Savanna),
            _ => None,
        }
    }

    /// Exact Mojang base biome temperature (`SnowGolem` leaves snow at `<= 0.8`, takes heat damage at `> 1.0`).
    #[inline]
    pub const fn temperature(self) -> f32 {
        match self {
            Biome::SnowyPlains => 0.0,
            Biome::Plains | Biome::Swamp | Biome::MushroomFields | Biome::DeepDark => 0.8,
            Biome::Jungle => 0.95,
            Biome::Desert | Biome::Badlands | Biome::Savanna => 2.0,
        }
    }
}

/// Exact Mojang `MOON_BRIGHTNESS_PER_PHASE`: phase `0` = Full Moon (`1.0`), phase `4` = New Moon (`0.0`).
pub const MOON_BRIGHTNESS_PER_PHASE: [f64; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];

/// Environmental context for lighting, mob spawning, crops, and world-logic analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldEnvironment {
    /// Time of day in game ticks `0..24000` (0=sunrise, 6000=noon, 12000=sunset, 18000=midnight).
    pub time_of_day: u32,
    pub weather: Weather,
    pub dimension: Dimension,
    /// Optional player position `[x, y, z]` for exact Mojang 24/32/128-block spawning/despawn spheres.
    pub player_pos: Option<[f64; 3]>,
    /// True if the build sits inside a Slime Chunk (enables Slimes at `y < 40` at any light level).
    pub slime_chunk: bool,
    /// True if the build sits inside a Nether Fortress bounding box (Blazes & Wither Skeletons).
    pub nether_fortress: bool,
    /// True if the build sits inside an Ocean Monument bounding box (Guardians in water, 95% sky failure!).
    pub ocean_monument: bool,
    /// Optional solid ground floor Y level below which columns are considered solid ground
    /// (also used as the base Y for heightmap `LC` spawn-rate calculation; defaults to build `min_y`).
    pub light_floor_y: Option<i32>,
    /// Vanilla `randomTickSpeed` (default `3` per 4096 blocks/GT; `0` disables, `4096` triggers every GT for fast deterministic tests).
    pub random_tick_speed: u32,
    /// Optional Java 1.21.2+ `minecartMaxSpeed` gamerule in blocks/sec (default `24.0` when experimental, clamped `1.0..=1000.0`).
    pub minecart_max_speed: Option<f64>,
    /// Optional Carpet Mod `movableBlockEntities` rule override (`None` = inherit Minecraft version default:
    /// `false` on Java, `true` on Bedrock; `Some(true)` enables movable tile entities on Java WITH full QC + 1-tick spit!).
    pub movable_block_entities: Option<bool>,
    /// Optional Minecraft world seed for exact Java LCG (`WorldgenRandom.seedSlimeChunk`) / Bedrock MT19937
    /// chunk-coordinate Slime Chunk calculation (`None` falls back to `slime_chunk` boolean toggle).
    pub world_seed: Option<i64>,
    /// True in cold/snowy biomes: open-sky Cauldrons fill with Powder Snow during Rain/Thunder (10% chance/RT).
    pub snowy: bool,
    /// Vanilla game difficulty (`"peaceful"`, `"easy"`, `"normal"`, `"hard"`; default `"normal"`).
    /// Controls Villager zombification rate (`0%` Easy / `50%` Normal / `100%` Hard) & Warden damage (`10` vs `15` HP)!
    pub difficulty: std::borrow::Cow<'static, str>,
    /// Wave 17: True when the simulated player wears at least 1 piece of golden armor (keeps adult Piglins neutral).
    pub player_gold_armor: bool,
    /// Wave 20 Gap #6: Active biome (Plains default; Swamp/Desert/SnowyPlains/MushroomFields/DeepDark/Jungle/Badlands/Savanna).
    pub biome: Biome,
    /// Wave 20 Gap #6: Lunar phase `0..=7` (`0` = Full Moon `1.0`, `4` = New Moon `0.0` disabling Swamp Slimes!).
    pub moon_phase: u8,
    /// Wave 20 Gap #6: Swamp Witch Hut bounding box (restricts Overworld hostile spawns strictly to Witches).
    pub witch_hut: bool,
    /// Wave 20 Gap #6: Pillager Outpost bounding box (restricts Overworld hostile spawns strictly to Pillagers).
    pub pillager_outpost: bool,
    /// True while a raid runs here: vindicators may break wooden doors on Normal and Hard.
    pub raid_active: bool,
    /// True if wandering traders may arrive by themselves (gamerule `doTraderSpawning`). Off unless asked for.
    pub trader_spawning: bool,
}

/// What falls from the sky at the build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precipitation {
    None,
    Rain,
    Snow,
}

impl WorldEnvironment {
    /// Deserts, savannas and badlands stay dry while it rains elsewhere; cold biomes get snow.
    #[inline]
    pub fn precipitation(&self) -> Precipitation {
        if self.weather == Weather::Clear || self.dimension != Dimension::Overworld {
            return Precipitation::None;
        }
        if self.snowy || self.biome == Biome::SnowyPlains {
            return Precipitation::Snow;
        }
        match self.biome {
            Biome::Desert | Biome::Savanna | Biome::Badlands => Precipitation::None,
            _ => Precipitation::Rain,
        }
    }

    #[inline]
    pub fn is_hard(&self) -> bool {
        self.difficulty.eq_ignore_ascii_case("hard")
    }
    #[inline]
    pub fn is_easy(&self) -> bool {
        self.difficulty.eq_ignore_ascii_case("easy")
    }
    #[inline]
    pub fn is_peaceful(&self) -> bool {
        self.difficulty.eq_ignore_ascii_case("peaceful")
    }
    #[inline]
    pub const fn moon_brightness(&self) -> f64 {
        MOON_BRIGHTNESS_PER_PHASE[(self.moon_phase & 7) as usize]
    }
}

impl Default for WorldEnvironment {
    fn default() -> Self {
        Self {
            time_of_day: 6000, // Noon
            weather: Weather::Clear,
            dimension: Dimension::Overworld,
            player_pos: None,
            slime_chunk: false,
            nether_fortress: false,
            ocean_monument: false,
            light_floor_y: None,
            random_tick_speed: 3,
            minecart_max_speed: None,
            movable_block_entities: None,
            world_seed: None,
            snowy: false,
            difficulty: std::borrow::Cow::Borrowed("normal"),
            player_gold_armor: false,
            biome: Biome::Plains,
            moon_phase: 0,
            witch_hut: false,
            pillager_outpost: false,
            raid_active: false,
            trader_spawning: false,
        }
    }
}

/// Exact Mojang Java (`WorldgenRandom.seedSlimeChunk`) & Bedrock Edition MT19937 Slime Chunk test!
pub fn is_slime_chunk(cx: i32, cz: i32, seed: i64, version: MinecraftVersion) -> bool {
    if version.is_bedrock() {
        // Bedrock Edition uses seed-independent MT19937 seeded by (cx * 0x1f1f1f1f) ^ cz!
        let s0 = (cx as u32).wrapping_mul(0x1f1f_1f1f) ^ (cz as u32);
        let mut mt = [0u32; 624];
        mt[0] = s0;
        for i in 1..624usize {
            mt[i] = 1812433253u32
                .wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        // Twist index 0 only (we only need the first MT19937 output!)
        let y = (mt[0] & 0x8000_0000) | (mt[1] & 0x7fff_ffff);
        let mut x = mt[397] ^ (y >> 1) ^ if (y & 1) != 0 { 0x9908_b0df } else { 0 };
        x ^= x >> 11;
        x ^= (x << 7) & 0x9d2c_5680;
        x ^= (x << 15) & 0xefc6_0000;
        x ^= x >> 18;
        (x % 10) == 0
    } else {
        // Exact Mojang Java `WorldgenRandom.seedSlimeChunk(cx, cz, seed, 987234911L).nextInt(10) == 0`!
        let t1 = cx.wrapping_mul(cx).wrapping_mul(0x4c1906) as i64;
        let t2 = cx.wrapping_mul(0x5ac0db) as i64;
        let t3 = (cz.wrapping_mul(cz) as i64).wrapping_mul(0x4307a7);
        let t4 = cz.wrapping_mul(0x5f24f) as i64;
        let combined = seed
            .wrapping_add(t1)
            .wrapping_add(t2)
            .wrapping_add(t3)
            .wrapping_add(t4)
            ^ 0x3ad8025f;
        let mut rng = ((combined as u64) ^ 0x5DEE_CE66Du64) & ((1u64 << 48) - 1);
        let val = loop {
            rng = rng.wrapping_mul(0x5DEE_CE66Du64).wrapping_add(0xBu64) & ((1u64 << 48) - 1);
            let bits = (rng >> 17) as i32;
            let r = bits % 10;
            if bits.wrapping_sub(r).wrapping_add(9) >= 0 {
                break r;
            }
        };
        val == 0
    }
}

impl WorldEnvironment {
    #[inline]
    pub fn is_slime_chunk_at(&self, pos: Pos, version: MinecraftVersion) -> bool {
        if let Some(seed) = self.world_seed {
            is_slime_chunk(pos.x >> 4, pos.z >> 4, seed, version)
        } else {
            self.slime_chunk
        }
    }
}

impl WorldEnvironment {
    /// Build a default environment inheriting `time_of_day` from `circuit.world_time`.
    pub fn from_circuit(circuit: &Circuit) -> Self {
        Self {
            time_of_day: (circuit.world_time % 24000) as u32,
            ..Self::default()
        }
    }
}

// ============================================================================
// 2. EXACT MOJANG LIGHT ENGINE (FLAT 3D Vec<u8> + 16-BUCKET RADIX BFS)
// ============================================================================

#[inline]
fn clean_id(id: &str) -> &str {
    if id.as_bytes().first() == Some(&b'm') {
        id.strip_prefix("minecraft:").unwrap_or(id)
    } else {
        id
    }
}

#[inline]
fn prop_is_true(props: &BTreeMap<String, String>, key: &str, default_val: bool) -> bool {
    match props.get(key).map(String::as_str) {
        Some("true") => true,
        Some("false") => false,
        _ => default_val,
    }
}

/// Exact vanilla Minecraft block light emission level (`0..=15`).
pub fn block_light_emission(block: &Block) -> u8 {
    match block {
        Block::Glowstone => 15,
        Block::Lamp { lit: true } => 15,
        Block::CopperBulb { lit: true, .. } => 15,
        Block::Solid { material } => match material {
            Material::SeaLantern => 15,
            Material::CryingObsidian => 10,
            Material::MagmaBlock => 3,
            _ => 0,
        },
        Block::Fluid {
            kind: FluidKind::Lava,
            ..
        } => 15,
        Block::Torch { lit: true, .. } => 7,
        Block::SculkSensor { power, .. } => {
            if *power > 0 {
                1
            } else {
                0
            }
        }
        Block::Custom { id, props, .. } => {
            let clean = clean_id(id);
            match clean {
                // Level 15 emitters
                "glowstone"
                | "sea_lantern"
                | "jack_o_lantern"
                | "shroomlight"
                | "ochre_froglight"
                | "verdant_froglight"
                | "pearlescent_froglight"
                | "lantern"
                | "beacon"
                | "fire"
                | "lava"
                | "conduit"
                | "end_gateway"
                | "end_portal" => 15,
                "campfire" => {
                    if prop_is_true(props, "lit", true) {
                        15
                    } else {
                        0
                    }
                }
                "redstone_lamp" | "copper_bulb" | "waxed_copper_bulb" => {
                    if prop_is_true(props, "lit", false) {
                        15
                    } else {
                        0
                    }
                }
                "respawn_anchor" => match props
                    .get("charges")
                    .and_then(|s| s.parse::<u8>().ok())
                {
                    Some(0) => 0,
                    Some(1) => 3,
                    Some(2) => 7,
                    Some(3) => 11,
                    Some(_) | None => 15,
                },
                "light" => props
                    .get("level")
                    .and_then(|s| s.parse::<u8>().ok())
                    .map(|v| v.min(15))
                    .unwrap_or(15),
                "sea_pickle" => {
                    if !prop_is_true(props, "waterlogged", true) {
                        0
                    } else {
                        let count = props
                            .get("pickles")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(1)
                            .clamp(1, 4);
                        3 + 3 * count
                    }
                }

                // Level 14 emitters
                "torch" | "wall_torch" | "end_rod" => 14,
                "cave_vines" | "cave_vines_plant" => {
                    if prop_is_true(props, "berries", false) {
                        14
                    } else {
                        0
                    }
                }

                // Level 13 emitters
                "furnace" | "blast_furnace" | "smoker" => {
                    if prop_is_true(props, "lit", false) {
                        13
                    } else {
                        0
                    }
                }

                // Level 12 emitters (exposed copper bulb)
                "exposed_copper_bulb" | "waxed_exposed_copper_bulb" => {
                    if prop_is_true(props, "lit", false) {
                        12
                    } else {
                        0
                    }
                }

                // Level 11 emitters
                "nether_portal" => 11,

                // Level 10 emitters
                "soul_lantern" | "soul_torch" | "soul_wall_torch" | "soul_fire"
                | "crying_obsidian" => 10,
                "soul_campfire" => {
                    if prop_is_true(props, "lit", true) {
                        10
                    } else {
                        0
                    }
                }

                // Level 8 emitters (weathered copper bulb)
                "weathered_copper_bulb" | "waxed_weathered_copper_bulb" => {
                    if prop_is_true(props, "lit", false) {
                        8
                    } else {
                        0
                    }
                }

                // Level 7 emitters
                "redstone_torch" | "redstone_wall_torch" => {
                    if prop_is_true(props, "lit", true) {
                        7
                    } else {
                        0
                    }
                }
                "redstone_ore" | "deepslate_redstone_ore" => {
                    if prop_is_true(props, "lit", false) {
                        7
                    } else {
                        0
                    }
                }
                "enchanting_table" | "ender_chest" | "glow_lichen" => 7,

                // Level 6 emitters
                "sculk_catalyst" => 6,

                // Level 5 emitters
                "amethyst_cluster" => 5,

                // Level 4 emitters (oxidized copper bulb & large bud)
                "oxidized_copper_bulb" | "waxed_oxidized_copper_bulb" => {
                    if prop_is_true(props, "lit", false) {
                        4
                    } else {
                        0
                    }
                }
                "large_amethyst_bud" => 4,

                // Level 3 emitters
                "magma_block" => 3,

                // Level 2 emitters
                "medium_amethyst_bud" => 2,

                // Level 1 emitters
                "brewing_stand" | "brown_mushroom" | "dragon_egg" | "small_amethyst_bud" => 1,
                "sculk_sensor" | "calibrated_sculk_sensor" => {
                    let phase_active = props
                        .get("sculk_sensor_phase")
                        .map(|s| s.eq_ignore_ascii_case("active"))
                        .unwrap_or(false);
                    let power_active = props
                        .get("power")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        > 0;
                    if phase_active || power_active {
                        1
                    } else {
                        0
                    }
                }
                _ if clean == "candle" || clean.ends_with("_candle") => {
                    if prop_is_true(props, "lit", false) {
                        let count = props
                            .get("candles")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(1)
                            .clamp(1, 4);
                        3 * count
                    } else {
                        0
                    }
                }
                _ => 0,
            }
        }
        _ => 0,
    }
}

/// Exact vanilla Minecraft intrinsic light-block opacity (`0..=15`) matching Mojang Java 1.14–1.21.4
/// `BlockState.getLightBlock()`.
///
/// Key Mojang rules modeled:
/// - `0`: Air, Glass, Stained Glass, Redstone fixtures (Dust, Torch, Repeater, Comparator, Rail,
///   Button, Lever, PressurePlate, Tripwire), Carpet, Sign, Trapdoor, Fence, Crops, Flowers, Cobweb,
///   AND shape-occluding partial blocks (`TopSlab`, single `*_slab`, `*_stairs`, `farmland`,
///   `dirt_path`, `daylight_detector`, `lectern`, `enchanting_table`, `stonecutter`,
///   `end_portal_frame`, `snow` layers 1..7, extended `Piston`, `PistonHead`) which block light
///   directionally via `block_light_occlusion_mask` (`Shapes.faceShapeOccludes`) instead of
///   blocking all directions uniformly. Waterlogged partial blocks have opacity `1`.
/// - `1`: Water, BubbleColumn, Ice, Frosted Ice, Leaves (`*_leaves`), Slime, Powder Snow.
/// - `15`: Full opaque solids, `TintedGlass` (non-conductive & visually transparent, yet opacity 15!),
///   double slabs (`*_slab[type=double]`), full snow (`snow[layers=8]`), retracted Pistons,
///   Opaque containers (`Barrel`, `Furnace`, `Crafter`, `ShulkerBox`),
///   `Glowstone` & `SeaLantern` (block sky light while emitting 15 block light from themselves).
pub fn block_light_opacity(block: &Block) -> u8 {
    match block {
        Block::Air
        | Block::Glass
        | Block::Honey
        | Block::TopSlab
        | Block::Dust { .. }
        | Block::Torch { .. }
        | Block::Repeater { .. }
        | Block::Comparator { .. }
        | Block::Lever { .. }
        | Block::Button { .. }
        | Block::Rail { .. }
        | Block::Trapdoor { .. }
        | Block::Door { .. }
        | Block::FenceGate { .. }
        | Block::PressurePlate { .. }
        | Block::Tripwire { .. }
        | Block::SculkSensor { .. }
        | Block::DaylightDetector { .. }
        | Block::Hopper { .. }
        | Block::PistonHead { .. }
        | Block::MovingPiston { .. } => 0,

        Block::Fluid {
            kind: FluidKind::Water,
            ..
        }
        | Block::BubbleColumn { .. }
        | Block::Leaves { .. }
        | Block::Slime => 1,

        // Lava dims light by one level, like water; it is not opaque.
        Block::Fluid {
            kind: FluidKind::Lava,
            ..
        } => 1,

        Block::Solid { material } => match material {
            Material::Ice => 1,
            Material::TintedGlass => 15, // Critical Mojang 1.17+ rule!
            _ => 15,
        },

        Block::Piston { extended, .. } => {
            if *extended {
                0
            } else {
                15
            }
        }

        Block::Container { kind, .. } => match kind {
            ContainerKind::Barrel
            | ContainerKind::Furnace
            | ContainerKind::Crafter
            | ContainerKind::ShulkerBox => 15,
            ContainerKind::Chest
            | ContainerKind::CopperChest
            | ContainerKind::Shelf
            | ContainerKind::Lectern
            | ContainerKind::Composter
            | ContainerKind::Cauldron => 0,
        },

        Block::Falling { kind } => match kind {
            GravityKind::Anvil | GravityKind::PointedDripstone => 0,
            _ => 15,
        },

        Block::Glowstone
        | Block::Target { .. }
        | Block::RedstoneBlock
        | Block::Obsidian
        | Block::GlazedTerracotta
        | Block::Observer { .. }
        | Block::Lamp { .. }
        | Block::CopperBulb { .. }
        | Block::Dropper { .. }
        | Block::Dispenser { .. }
        | Block::NoteBlock { .. }
        | Block::Tnt => 15,

        Block::Custom { id, props, flags } => {
            let clean = clean_id(id);
            let wl_min = if props.get("waterlogged").map(String::as_str) == Some("true") { 1 } else { 0 };
            if clean == "tinted_glass" {
                return 15;
            }
            if matches!(
                clean,
                "water" | "lava" | "bubble_column" | "ice" | "frosted_ice" | "slime_block" | "powder_snow"
            ) || clean.ends_with("_leaves")
            {
                return 1;
            }
            if clean.ends_with("_slab") {
                return if props.get("type").map(String::as_str) == Some("double") {
                    15
                } else {
                    wl_min
                };
            }
            if clean.ends_with("_stairs") {
                return wl_min;
            }
            if matches!(clean, "farmland" | "dirt_path" | "daylight_detector") {
                return wl_min;
            }
            if clean == "snow" {
                let layers = props
                    .get("layers")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(1);
                return if layers >= 8 { 15 } else { 0 };
            }
            if matches!(clean, "piston" | "sticky_piston") {
                return if prop_is_true(props, "extended", false) {
                    0
                } else {
                    15
                };
            }
            if clean == "piston_head" {
                return 0;
            }
            if clean == "glass"
                || clean.ends_with("_stained_glass")
                || clean == "glass_pane"
                || clean.ends_with("_glass_pane")
                || clean == "carpet"
                || clean.ends_with("_carpet")
                || clean.ends_with("_sign")
                || clean.ends_with("_banner")
                || clean.ends_with("_trapdoor")
                || clean.ends_with("_door")
                || clean.ends_with("_fence")
                || clean.ends_with("_fence_gate")
                || clean.ends_with("_wall")
                || clean.ends_with("_button")
                || clean.ends_with("_pressure_plate")
                || clean.ends_with("_torch")
                || clean.ends_with("_sapling")
                || clean.ends_with("_bed")
                || clean.ends_with("_candle")
                || clean.ends_with("_rail")
                || clean.ends_with("_tulip")
                || clean.ends_with("_bush")
                || clean.ends_with("_vine")
                || clean.ends_with("_vines")
                || clean.ends_with("_vines_plant")
                || clean.ends_with("_coral")
                || clean.ends_with("_coral_fan")
                || clean.ends_with("_head")
                || clean.ends_with("_skull")
                || clean.ends_with("_amethyst_bud")
                || clean.starts_with("potted_")
                || clean.contains("_grate")
                || matches!(
                    clean,
                    "air"
                        | "cave_air"
                        | "void_air"
                        | "light"
                        | "rail"
                        | "bamboo"
                        | "bamboo_sapling"
                        | "sugar_cane"
                        | "cactus"
                        | "wheat"
                        | "carrots"
                        | "potatoes"
                        | "beetroots"
                        | "nether_wart"
                        | "melon_stem"
                        | "pumpkin_stem"
                        | "attached_melon_stem"
                        | "attached_pumpkin_stem"
                        | "torchflower_crop"
                        | "pitcher_crop"
                        | "cobweb"
                        | "torch"
                        | "wall_torch"
                        | "end_rod"
                        | "lantern"
                        | "soul_lantern"
                        | "chain"
                        | "iron_bars"
                        | "scaffolding"
                        | "snow"
                        | "fire"
                        | "soul_fire"
                        | "campfire"
                        | "soul_campfire"
                        | "brewing_stand"
                        | "enchanting_table"
                        | "ender_chest"
                        | "beacon"
                        | "conduit"
                        | "flower_pot"
                        | "bell"
                        | "grindstone"
                        | "stonecutter"
                        | "lightning_rod"
                        | "ladder"
                        | "vine"
                        | "glow_lichen"
                        | "sculk_vein"
                        | "short_grass"
                        | "tall_grass"
                        | "fern"
                        | "large_fern"
                        | "dead_bush"
                        | "dandelion"
                        | "poppy"
                        | "blue_orchid"
                        | "allium"
                        | "azure_bluet"
                        | "oxeye_daisy"
                        | "cornflower"
                        | "lily_of_the_valley"
                        | "wither_rose"
                        | "sunflower"
                        | "lilac"
                        | "peony"
                        | "brown_mushroom"
                        | "red_mushroom"
                        | "lily_pad"
                        | "cake"
                        | "dragon_egg"
                        | "candle"
                        | "amethyst_cluster"
                        | "pointed_dripstone"
                        | "sea_pickle"
                        | "turtle_egg"
                        | "sniffer_egg"
                        | "end_portal"
                        | "end_gateway"
                        | "nether_portal"
                        | "end_portal_frame"
                        | "decorated_pot"
                        | "chest"
                        | "trapped_chest"
                        | "lectern"
                        | "composter"
                        | "cauldron"
                        | "hopper"
                        | "anvil"
                        | "chipped_anvil"
                        | "damaged_anvil"
                )
            {
                return wl_min;
            }
            if (*flags & MC_FLAG_CONDUCTIVE) != 0 {
                15
            } else if (*flags & MC_FLAG_TRANSPARENT) != 0 {
                wl_min
            } else {
                15
            }
        }
    }
}

/// Bit-shift offsets into the packed 24-bit directional face occlusion mask (`u32`).
///
/// Each of the 6 faces stores a 4-bit canonical 2x2 quadrant mask in world-aligned
/// coordinates so that two adjacent blocks `A -> B` across direction `d` occlude
/// (`Shapes.faceShapeOccludes`) iff `((occ_a >> shift(d)) | (occ_b >> shift(-d))) & 0xF == 0xF`:
/// - `West` (`-X`) / `East` (`+X`), YZ plane: bit0=BotN, bit1=BotS, bit2=TopN, bit3=TopS
/// - `North` (`-Z`) / `South` (`+Z`), YX plane: bit0=BotW, bit1=BotE, bit2=TopW, bit3=TopE
/// - `Down` (`-Y`) / `Up` (`+Y`), XZ plane: bit0=NW, bit1=NE, bit2=SW, bit3=SE
pub const OCC_WEST_SHIFT: u32 = 0;
pub const OCC_EAST_SHIFT: u32 = 4;
pub const OCC_NORTH_SHIFT: u32 = 8;
pub const OCC_SOUTH_SHIFT: u32 = 12;
pub const OCC_DOWN_SHIFT: u32 = 16;
pub const OCC_UP_SHIFT: u32 = 20;

#[inline]
const fn pack_occ_faces(w: u32, e: u32, n: u32, s: u32, d: u32, u: u32) -> u32 {
    (w & 0xF)
        | ((e & 0xF) << OCC_EAST_SHIFT)
        | ((n & 0xF) << OCC_NORTH_SHIFT)
        | ((s & 0xF) << OCC_SOUTH_SHIFT)
        | ((d & 0xF) << OCC_DOWN_SHIFT)
        | ((u & 0xF) << OCC_UP_SHIFT)
}

#[inline]
const fn occ_shift_for_dir(dir: Dir) -> u32 {
    match dir {
        Dir::West => OCC_WEST_SHIFT,
        Dir::East => OCC_EAST_SHIFT,
        Dir::North => OCC_NORTH_SHIFT,
        Dir::South => OCC_SOUTH_SHIFT,
        Dir::Down => OCC_DOWN_SHIFT,
        Dir::Up => OCC_UP_SHIFT,
    }
}

/// Horizontal XZ quadrant bitmask (`NW=1, NE=2, SW=4, SE=8`) touching horizontal side `dir`.
#[inline]
const fn stair_side_quads(dir: Dir) -> u32 {
    match dir {
        Dir::North => 0b0011, // NW | NE
        Dir::South => 0b1100, // SW | SE
        Dir::West => 0b0101,  // NW | SW
        Dir::East => 0b1010,  // NE | SE
        _ => 0,
    }
}

/// Project an 8-octant voxel shape (`bot_q` for y in 0..8, `top_q` for y in 8..16, each with
/// bits `NW=0, NE=1, SW=2, SE=3`) onto all 6 faces in canonical 2x2 coordinates.
#[inline]
const fn occ_from_octants(bot_q: u32, top_q: u32) -> u32 {
    let w = (bot_q & 1)
        | (((bot_q >> 2) & 1) << 1)
        | ((top_q & 1) << 2)
        | (((top_q >> 2) & 1) << 3);
    let e = ((bot_q >> 1) & 1)
        | (((bot_q >> 3) & 1) << 1)
        | (((top_q >> 1) & 1) << 2)
        | (((top_q >> 3) & 1) << 3);
    let n = (bot_q & 1)
        | (((bot_q >> 1) & 1) << 1)
        | ((top_q & 1) << 2)
        | (((top_q >> 1) & 1) << 3);
    let s = ((bot_q >> 2) & 1)
        | (((bot_q >> 3) & 1) << 1)
        | (((top_q >> 2) & 1) << 2)
        | (((top_q >> 3) & 1) << 3);
    pack_occ_faces(w, e, n, s, bot_q, top_q)
}

/// Precomputed packed masks for common partial blocks.
pub(crate) const OCC_BOTTOM_SLAB: u32 = pack_occ_faces(0b0011, 0b0011, 0b0011, 0b0011, 0xF, 0x0);
const OCC_TOP_SLAB: u32 = pack_occ_faces(0b1100, 0b1100, 0b1100, 0b1100, 0x0, 0xF);
const OCC_BOTTOM_ONLY: u32 = pack_occ_faces(0x0, 0x0, 0x0, 0x0, 0xF, 0x0);

/// Exact directional occlusion mask for an extended piston base (12/16 thick against `facing.opposite()`).
#[inline]
const fn occ_extended_piston(facing: Dir) -> u32 {
    match facing {
        Dir::Up => OCC_BOTTOM_SLAB,
        Dir::Down => OCC_TOP_SLAB,
        Dir::East => pack_occ_faces(0xF, 0x0, 0b0101, 0b0101, 0b0101, 0b0101),
        Dir::West => pack_occ_faces(0x0, 0xF, 0b1010, 0b1010, 0b1010, 0b1010),
        Dir::South => pack_occ_faces(0b0101, 0b0101, 0xF, 0x0, 0b0011, 0b0011),
        Dir::North => pack_occ_faces(0b1010, 0b1010, 0x0, 0xF, 0b1100, 0b1100),
    }
}

/// Exact directional occlusion mask for a piston head (4/16 plate flush with `facing`).
#[inline]
const fn occ_piston_head(facing: Dir) -> u32 {
    0xF << occ_shift_for_dir(facing)
}

/// Wave 20 Perf P0.1: Compact 1-byte directional occlusion ID (`0..=55`) + 256-byte L1 `OCC_LUT`.
const OCC_ID_NONE: u8 = 0;
const OCC_ID_BOTTOM_SLAB: u8 = 1;
const OCC_ID_TOP_SLAB: u8 = 2;
const OCC_ID_BOTTOM_ONLY: u8 = 3;

#[inline]
const fn occ_dir_idx(d: Dir) -> u8 {
    match d {
        Dir::North => 0,
        Dir::South => 1,
        Dir::East => 2,
        Dir::West => 3,
        Dir::Up => 4,
        Dir::Down => 5,
    }
}

const fn build_occ_lut() -> [u32; 64] {
    let mut lut = [0u32; 64];
    lut[OCC_ID_NONE as usize] = 0;
    lut[OCC_ID_BOTTOM_SLAB as usize] = OCC_BOTTOM_SLAB;
    lut[OCC_ID_TOP_SLAB as usize] = OCC_TOP_SLAB;
    lut[OCC_ID_BOTTOM_ONLY as usize] = OCC_BOTTOM_ONLY;
    let dirs = [Dir::North, Dir::South, Dir::East, Dir::West, Dir::Up, Dir::Down];
    let mut di = 0usize;
    while di < 6 {
        lut[4 + di] = occ_extended_piston(dirs[di]);
        lut[10 + di] = occ_piston_head(dirs[di]);
        di += 1;
    }
    let hdirs = [Dir::North, Dir::South, Dir::East, Dir::West];
    let mut top = 0usize;
    while top < 2 {
        let mut fi = 0usize;
        while fi < 4 {
            let f = hdirs[fi];
            let back = stair_side_quads(f);
            let left = stair_side_quads(f.rotate_ccw());
            let right = stair_side_quads(f.rotate_cw());
            let shapes = [back, back | left, back | right, back & left, back & right];
            let mut si = 0usize;
            while si < 5 {
                let step = shapes[si];
                lut[16 + top * 20 + fi * 5 + si] = if top != 0 {
                    occ_from_octants(step, 0xF)
                } else {
                    occ_from_octants(0xF, step)
                };
                si += 1;
            }
            fi += 1;
        }
        top += 1;
    }
    lut
}

const OCC_LUT: [u32; 64] = build_occ_lut();

/// Exact 1-byte directional occlusion ID (`0..=55`) bijective with `block_light_occlusion_mask`.
#[inline]
fn block_light_occlusion_id(block: &Block) -> u8 {
    match block {
        Block::TopSlab => OCC_ID_TOP_SLAB,
        Block::DaylightDetector { .. } => OCC_ID_BOTTOM_ONLY,
        Block::Container { kind: ContainerKind::Lectern, .. } => OCC_ID_BOTTOM_ONLY,
        Block::Piston { facing, extended: true, .. } => 4 + occ_dir_idx(*facing),
        Block::PistonHead { facing, .. } => 10 + occ_dir_idx(*facing),
        Block::Custom { id, props, .. } => {
            let clean = clean_id(id);
            if clean.ends_with("_slab") {
                return match props.get("type").map(String::as_str) {
                    Some("double") => OCC_ID_NONE,
                    Some("top") => OCC_ID_TOP_SLAB,
                    _ => OCC_ID_BOTTOM_SLAB,
                };
            }
            if clean.ends_with("_stairs") {
                let fi = match props.get("facing").and_then(|s| Dir::from_str(s)) {
                    Some(Dir::North) => 0u8,
                    Some(Dir::South) => 1,
                    Some(Dir::East) => 2,
                    Some(Dir::West) => 3,
                    _ => 0,
                };
                let top = if props.get("half").map(String::as_str) == Some("top") { 20u8 } else { 0 };
                let si = match props.get("shape").map(String::as_str) {
                    Some("inner_left") => 1u8,
                    Some("inner_right") => 2,
                    Some("outer_left") => 3,
                    Some("outer_right") => 4,
                    _ => 0,
                };
                return 16 + top + fi * 5 + si;
            }
            if matches!(clean, "farmland" | "dirt_path" | "enchanting_table" | "end_portal_frame" | "stonecutter") {
                return OCC_ID_BOTTOM_SLAB;
            }
            if matches!(clean, "daylight_detector" | "lectern") {
                return OCC_ID_BOTTOM_ONLY;
            }
            if clean == "snow" {
                let layers = props.get("layers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1);
                return if layers >= 8 { OCC_ID_NONE } else if layers >= 4 { OCC_ID_BOTTOM_SLAB } else { OCC_ID_BOTTOM_ONLY };
            }
            if matches!(clean, "piston" | "sticky_piston") && prop_is_true(props, "extended", false) {
                let facing = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
                return 4 + occ_dir_idx(facing);
            }
            if clean == "piston_head" {
                let facing = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
                return 10 + occ_dir_idx(facing);
            }
            OCC_ID_NONE
        }
        _ => OCC_ID_NONE,
    }
}

/// Exact Minecraft Java 1.14–1.21.4 directional face light-occlusion mask for blocks with
/// `useShapeForLightOcclusion() == true`.
#[inline]
pub fn block_light_occlusion_mask(block: &Block) -> u32 {
    OCC_LUT[block_light_occlusion_id(block) as usize]
}

/// The mask of a block that closes its whole face `dir` and nothing else.
#[inline]
pub const fn face_mask(dir: Dir) -> u32 {
    0xF << occ_shift_for_dir(dir)
}

/// Returns `true` iff light traveling from `from_occ` into `to_occ` in direction `dir`
/// is blocked by `Shapes.faceShapeOccludes`.
#[inline]
pub const fn face_occludes_between(from_occ: u32, to_occ: u32, dir: Dir) -> bool {
    let su = occ_shift_for_dir(dir);
    let sv = occ_shift_for_dir(dir.opposite());
    (((from_occ >> su) | (to_occ >> sv)) & 0xF) == 0xF
}

/// Returns `true` if `above` suffocates a grass block directly beneath it
/// (Mojang `SpreadingSnowyDirtBlock.canBeGrass`: light block into `above` going `Up` >= 15,
/// except 1-layer snow, or water).
#[inline]
pub fn block_suffocates_grass(above: &Block) -> bool {
    if above.is_air() {
        return false;
    }
    if above.is_water() {
        return true;
    }
    if let Block::Custom { id, props, .. } = above {
        if clean_id(id) == "snow" {
            let layers = props
                .get("layers")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(1);
            if layers == 1 {
                return false;
            }
        }
    }
    block_light_opacity(above) >= 15
        || ((block_light_occlusion_mask(above) >> OCC_DOWN_SHIFT) & 0xF) == 0xF
}

/// Exact Mojang `DimensionType.timeOfDay(dayTime)` celestial angle in `[0.0, 1.0)`.
/// `0.0` = solar noon (`time_of_day = 6000`), `0.5` = solar midnight (`time_of_day = 18000`).
pub fn celestial_angle(time_of_day: u32) -> f64 {
    let t = (time_of_day % 24000) as f64;
    let d0 = ((t / 24000.0) - 0.25).rem_euclid(1.0);
    let d1 = 0.5 - crate::detmath::cos(d0 * PI) / 2.0;
    (d0 * 2.0 + d1) / 3.0
}

/// Exact Mojang `Level.updateSkyBrightness()` celestial sky darkening (`0..=11` in Overworld).
/// Returns `15` in Nether/End (no sky light).
///
/// Key reference values in Overworld:
/// - Clear noon (`6000`): `0` (internal sky = 15)
/// - Rain noon (`6000`): `3` (internal sky = 12)
/// - Thunder noon (`6000`): `5` (internal sky = 10; see `spawn_sky_darken_for_env` for mob-spawn override `10`)
/// - Clear midnight (`18000`): `11` (internal sky = 4)
pub fn sky_darken_for_time(env: &WorldEnvironment) -> u8 {
    if !env.dimension.has_sky_light() {
        return 15;
    }
    let rain_level: f64 = match env.weather {
        Weather::Clear => 0.0,
        Weather::Rain | Weather::Thunder => 1.0,
    };
    let thunder_level: f64 = match env.weather {
        Weather::Thunder => 1.0,
        _ => 0.0,
    };
    let d = 1.0 - (rain_level * 5.0) / 16.0;
    let e = 1.0 - (thunder_level * 5.0) / 16.0;
    let angle = celestial_angle(env.time_of_day);
    let f = 0.5 + 2.0 * crate::detmath::cos(angle * TAU).clamp(-0.25, 0.25);
    let darken = ((1.0 - f * d * e) * 11.0).clamp(0.0, 11.0) as u8;
    darken
}

/// Exact Mojang `Monster.isDarkEnoughToSpawn` sky darkening used for hostile mob spawning.
/// During `Weather::Thunder`, Mojang forces sky darkening to at least `10` (so open-sky internal
/// light drops to `15 - 10 = 5 <= 7`, allowing hostile mobs to spawn even at solar noon!).
pub fn spawn_sky_darken_for_env(env: &WorldEnvironment) -> u8 {
    let base = sky_darken_for_time(env);
    if env.dimension.has_sky_light() && env.weather == Weather::Thunder {
        base.max(10)
    } else {
        base
    }
}

/// Exact Mojang Java `DaylightDetectorBlock.updateSignalStrength` output (`0..=15`).
///
/// Uses `internal_sky = sky_light.saturating_sub(sky_darken)` and Mojang's cosine solar angle
/// adjustment. Note an authentic Mojang quirk: in `inverted` mode under full open sky (`sky=15`),
/// midnight (`sky_darken=11`) outputs `15 - (15 - 11) = 11` (and reaches `15` when shaded to `sky <= 11`).
/// In dimensions without sky light (Nether / End), returns `0`.
pub fn daylight_detector_signal(sky_light: u8, env: &WorldEnvironment, inverted: bool) -> u8 {
    if !env.dimension.has_sky_light() {
        return 0;
    }
    let darken = sky_darken_for_time(env);
    let internal_sky = sky_light.min(15).saturating_sub(darken);
    if inverted {
        return 15u8.saturating_sub(internal_sky);
    }
    if internal_sky == 0 {
        return 0;
    }
    let sun_angle = celestial_angle(env.time_of_day) * TAU;
    let g = if sun_angle < PI { 0.0 } else { TAU };
    let adj = sun_angle + (g - sun_angle) * 0.2;
    let raw = ((internal_sky as f64) * crate::detmath::cos(adj)).round() as i32;
    raw.clamp(0, 15) as u8
}

/// Bounded flat 3D lighting and heightmap grid computed via zero-HashMap 16-bucket radix BFS.
#[derive(Debug, Clone)]
pub struct LightGrid {
    pub min: Pos,
    pub max: Pos,
    pub size_x: usize,
    pub size_y: usize,
    pub size_z: usize,
    pub block_light: Vec<u8>,
    pub sky_light: Vec<u8>,
    pub opacity: Vec<u8>,
    /// Per-(x, z) column `WORLD_SURFACE` heightmap (`highest_non_air_y + 1`, or `floor_y` if empty).
    /// Indexed by `(z - min.z) * size_x + (x - min.x)`.
    pub heightmap: Vec<i32>,
    pub floor_y: i32,
    pub sky_darken: u8,
    pub spawn_sky_darken: u8,
    pub has_sky_light: bool,
}

impl LightGrid {
    #[inline]
    fn cell_index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        if x < self.min.x
            || x > self.max.x
            || y < self.min.y
            || y > self.max.y
            || z < self.min.z
            || z > self.max.z
        {
            return None;
        }
        let dx = (x - self.min.x) as usize;
        let dy = (y - self.min.y) as usize;
        let dz = (z - self.min.z) as usize;
        Some((dy * self.size_z + dz) * self.size_x + dx)
    }

    #[inline]
    pub fn block_light_at(&self, pos: Pos) -> u8 {
        match self.cell_index(pos.x, pos.y, pos.z) {
            Some(i) => self.block_light[i],
            None => 0,
        }
    }

    #[inline]
    pub fn sky_light_at(&self, pos: Pos) -> u8 {
        if !self.has_sky_light {
            return 0;
        }
        match self.cell_index(pos.x, pos.y, pos.z) {
            Some(i) => self.sky_light[i],
            None => {
                if pos.y >= self.floor_y {
                    15
                } else {
                    0
                }
            }
        }
    }

    /// Sky light adjusted by celestial darkening (`Level.getSkyDarken()`).
    #[inline]
    pub fn internal_sky_light_at(&self, pos: Pos) -> u8 {
        self.sky_light_at(pos).saturating_sub(self.sky_darken)
    }

    /// Sky light adjusted for hostile mob spawning (includes Mojang's thunderstorm noon override).
    #[inline]
    pub fn spawn_sky_light_at(&self, pos: Pos) -> u8 {
        self.sky_light_at(pos).saturating_sub(self.spawn_sky_darken)
    }

    /// Effective combined light level `max(block_light, internal_sky_light)`.
    #[inline]
    pub fn effective_light_at(&self, pos: Pos) -> u8 {
        self.block_light_at(pos).max(self.internal_sky_light_at(pos))
    }

    /// Column `WORLD_SURFACE` heightmap (`highest_non_air_y + 1`, or `floor_y` if empty).
    #[inline]
    pub fn heightmap_y(&self, x: i32, z: i32) -> i32 {
        if x < self.min.x || x > self.max.x || z < self.min.z || z > self.max.z {
            return self.floor_y;
        }
        let dx = (x - self.min.x) as usize;
        let dz = (z - self.min.z) as usize;
        self.heightmap[dz * self.size_x + dx]
    }
}

/// Stamp the 1-voxel outer sentinel shell (`opacity = 15`) on a padded `(gx, gy, gz)` grid
/// so `run_light_bfs_padded` needs ZERO coordinate unpacking and ZERO bounds branches.
#[inline]
fn stamp_opacity_border(opacity: &mut [u8], gx: usize, gy: usize, gz: usize) {
    let stride_y = gx * gz;
    let total = gy * stride_y;
    opacity[..stride_y].fill(15);
    opacity[total - stride_y..total].fill(15);
    for ly in 1..(gy - 1) {
        let y_off = ly * stride_y;
        opacity[y_off..y_off + gx].fill(15);
        let south_off = y_off + (gz - 1) * gx;
        opacity[south_off..south_off + gx].fill(15);
        for lz in 1..(gz - 1) {
            let row = y_off + lz * gx;
            opacity[row] = 15;
            opacity[row + gx - 1] = 15;
        }
    }
}

/// Run exact 16-bucket decreasing-light BFS on a 1-voxel sentinel-padded flat 3D `Vec<u8>` buffer.
/// Stores compact 4-byte `u32` flat indices (2x denser L1 buckets) with ZERO bounds checks or bit unpacking!
/// Wave 19 Perf P1.2: Monomorphized `TRACK_TOUCHED` + branchless `op.max(1)` (handles `op >= 15` with zero branch!).
fn run_light_bfs_padded_mask_inner<const TRACK_TOUCHED: bool>(
    light: &mut [u8],
    opacity: &[u8],
    buckets: &mut [Vec<u32>; 16],
    stride_z: usize,
    stride_y: usize,
    mut active_mask: u16,
    mut touched: Option<&mut Vec<u32>>,
) {
    while active_mask != 0 {
        let level = (15 - active_mask.leading_zeros()) as usize;
        active_mask &= !(1u16 << level);
        let lvl_u8 = level as u8;
        while let Some(u_u32) = buckets[level].pop() {
            let u = u_u32 as usize;
            if light[u] != lvl_u8 {
                continue;
            }

            #[inline(always)]
            fn relax<const TRACK_TOUCHED: bool>(
                vi: usize,
                lvl_u8: u8,
                light: &mut [u8],
                opacity: &[u8],
                buckets: &mut [Vec<u32>; 16],
                active_mask: &mut u16,
                touched: &mut Option<&mut Vec<u32>>,
            ) {
                let atten = opacity[vi].max(1);
                let nl = lvl_u8.saturating_sub(atten);
                if nl > light[vi] {
                    if TRACK_TOUCHED {
                        if let Some(t) = touched.as_deref_mut() {
                            if light[vi] == 0 {
                                t.push(vi as u32);
                            }
                        }
                    }
                    light[vi] = nl;
                    if nl > 1 {
                        buckets[nl as usize].push(vi as u32);
                        *active_mask |= 1u16 << nl;
                    }
                }
            }

            relax::<TRACK_TOUCHED>(u - 1, lvl_u8, light, opacity, buckets, &mut active_mask, &mut touched);
            relax::<TRACK_TOUCHED>(u + 1, lvl_u8, light, opacity, buckets, &mut active_mask, &mut touched);
            relax::<TRACK_TOUCHED>(u - stride_z, lvl_u8, light, opacity, buckets, &mut active_mask, &mut touched);
            relax::<TRACK_TOUCHED>(u + stride_z, lvl_u8, light, opacity, buckets, &mut active_mask, &mut touched);
            relax::<TRACK_TOUCHED>(u - stride_y, lvl_u8, light, opacity, buckets, &mut active_mask, &mut touched);
            relax::<TRACK_TOUCHED>(u + stride_y, lvl_u8, light, opacity, buckets, &mut active_mask, &mut touched);
        }
    }
}

#[inline]
fn run_light_bfs_padded_mask(
    light: &mut [u8],
    opacity: &[u8],
    buckets: &mut [Vec<u32>; 16],
    stride_z: usize,
    stride_y: usize,
    active_mask: u16,
    touched: Option<&mut Vec<u32>>,
) {
    if touched.is_some() {
        run_light_bfs_padded_mask_inner::<true>(light, opacity, buckets, stride_z, stride_y, active_mask, touched);
    } else {
        run_light_bfs_padded_mask_inner::<false>(light, opacity, buckets, stride_z, stride_y, active_mask, None);
    }
}

fn run_light_bfs_padded(
    light: &mut [u8],
    opacity: &[u8],
    buckets: &mut [Vec<u32>; 16],
    stride_z: usize,
    stride_y: usize,
) {
    let mut active_mask: u16 = 0;
    for lvl in 2usize..=15usize {
        if !buckets[lvl].is_empty() {
            active_mask |= 1u16 << lvl;
        }
    }
    run_light_bfs_padded_mask(light, opacity, buckets, stride_z, stride_y, active_mask, None);
}

/// Ensure `sky_15_layer` holds `15` on interior `(1..=sx, 1..=sz)` and `0` on the 1-voxel sentinel border.
#[inline]
fn ensure_sky_15_layer(layer: &mut Vec<u8>, dims: &mut (usize, usize), gx: usize, gz: usize) {
    if *dims == (gx, gz) && layer.len() == gx * gz {
        return;
    }
    let stride_y = gx * gz;
    layer.clear();
    layer.resize(stride_y, 0);
    let sx = gx.saturating_sub(2);
    let sz = gz.saturating_sub(2);
    for lz in 1..=sz {
        let row = lz * gx + 1;
        layer[row..row + sx].fill(15u8);
    }
    *dims = (gx, gz);
}

/// Wave 20 Perf P0.2: Flat-2D 16-wide SSE2/simd128 vertical sky-light propagation for one layer.
/// Sentinel border cells have `col_sky == 0 && opacity == 15`, so borders stay `0` and never trigger `any_dark`.
/// Returns `true` iff any non-opaque voxel in this layer ended with `sky_light < 14`.
#[inline]
fn vertical_sky_step_flat(col_sky: &mut [u8], op_layer: &[u8], sky_layer: &mut [u8]) -> bool {
    let n = col_sky.len();
    let mut off = 0usize;
    let mut any_dark = false;

    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    unsafe {
        use core::arch::x86_64::*;
        let v0 = _mm_setzero_si128();
        let v1 = _mm_set1_epi8(1);
        let v14 = _mm_set1_epi8(14);
        let v15 = _mm_set1_epi8(15);
        let mut v_any_dark = _mm_setzero_si128();
        let cs_ptr = col_sky.as_mut_ptr();
        let op_ptr = op_layer.as_ptr();
        let sk_ptr = sky_layer.as_mut_ptr();
        while off + 16 <= n {
            let vs = _mm_loadu_si128(cs_ptr.add(off) as *const __m128i);
            let vop = _mm_loadu_si128(op_ptr.add(off) as *const __m128i);
            let keep15 = _mm_and_si128(_mm_cmpeq_epi8(vop, v0), _mm_cmpeq_epi8(vs, v15));
            let atten = _mm_andnot_si128(keep15, _mm_max_epu8(vop, v1));
            let vns = _mm_subs_epu8(vs, atten);
            _mm_storeu_si128(cs_ptr.add(off) as *mut __m128i, vns);
            _mm_storeu_si128(sk_ptr.add(off) as *mut __m128i, vns);
            let dark = _mm_and_si128(_mm_cmplt_epi8(vns, v14), _mm_cmplt_epi8(vop, v15));
            v_any_dark = _mm_or_si128(v_any_dark, dark);
            off += 16;
        }
        if _mm_movemask_epi8(v_any_dark) != 0 {
            any_dark = true;
        }
    }

    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        use core::arch::wasm32::*;
        let v0 = u8x16_splat(0);
        let v1 = u8x16_splat(1);
        let v14 = u8x16_splat(14);
        let v15 = u8x16_splat(15);
        let mut v_any_dark = u8x16_splat(0);
        let cs_ptr = col_sky.as_mut_ptr();
        let op_ptr = op_layer.as_ptr();
        let sk_ptr = sky_layer.as_mut_ptr();
        while off + 16 <= n {
            let vs = unsafe { v128_load(cs_ptr.add(off) as *const v128) };
            let vop = unsafe { v128_load(op_ptr.add(off) as *const v128) };
            let keep15 = v128_and(u8x16_eq(vop, v0), u8x16_eq(vs, v15));
            let atten = v128_andnot(u8x16_max(vop, v1), keep15);
            let vns = u8x16_sub_sat(vs, atten);
            unsafe {
                v128_store(cs_ptr.add(off) as *mut v128, vns);
                v128_store(sk_ptr.add(off) as *mut v128, vns);
            }
            let dark = v128_and(u8x16_lt(vns, v14), u8x16_lt(vop, v15));
            v_any_dark = v128_or(v_any_dark, dark);
            off += 16;
        }
        if u8x16_bitmask(v_any_dark) != 0 {
            any_dark = true;
        }
    }

    while off < n {
        let s = col_sky[off];
        let op = op_layer[off];
        let ns = if op == 0 && s == 15 {
            15
        } else {
            s.saturating_sub(op.max(1))
        };
        col_sky[off] = ns;
        sky_layer[off] = ns;
        if ns < 14 && op < 15 {
            any_dark = true;
        }
        off += 1;
    }
    any_dark
}

/// Contiguous flat-3D SIMD direct-relax sky-light pass + non-directional BFS (shared by plain & bypassed directional grids).
#[allow(clippy::too_many_arguments)]
fn relax_sky_light_nondirectional_and_bfs(
    sky_light: &mut [u8],
    opacity: &[u8],
    buckets: &mut [Vec<u32>; 16],
    highest_dark_ly: usize,
    sx: usize,
    sz: usize,
) {
    if highest_dark_ly == 0 {
        return;
    }
    let gx = sx + 2;
    let stride_y_g = gx * (sz + 2);
    let mut active_mask: u16 = 0;
    let mut idx = stride_y_g + gx + 1;
    let scan_end = highest_dark_ly * stride_y_g + sz * gx + sx + 1;

    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    unsafe {
        use core::arch::x86_64::*;
        let v1 = _mm_set1_epi8(1);
        let v14 = _mm_set1_epi8(14);
        let v15 = _mm_set1_epi8(15);
        let sky_ptr = sky_light.as_ptr();
        let op_ptr = opacity.as_ptr();
        while idx + 16 <= scan_end {
            let vcur = _mm_loadu_si128(sky_ptr.add(idx) as *const __m128i);
            let vop = _mm_loadu_si128(op_ptr.add(idx) as *const __m128i);
            let need = _mm_and_si128(_mm_cmplt_epi8(vcur, v14), _mm_cmplt_epi8(vop, v15));
            if _mm_movemask_epi8(need) == 0 {
                idx += 16;
                continue;
            }
            let b0 = _mm_max_epu8(
                _mm_loadu_si128(sky_ptr.add(idx - 1) as *const __m128i),
                _mm_loadu_si128(sky_ptr.add(idx + 1) as *const __m128i),
            );
            let b1 = _mm_max_epu8(
                _mm_loadu_si128(sky_ptr.add(idx - gx) as *const __m128i),
                _mm_loadu_si128(sky_ptr.add(idx + gx) as *const __m128i),
            );
            let b2 = _mm_max_epu8(
                _mm_loadu_si128(sky_ptr.add(idx - stride_y_g) as *const __m128i),
                _mm_loadu_si128(sky_ptr.add(idx + stride_y_g) as *const __m128i),
            );
            let vbest = _mm_max_epu8(_mm_max_epu8(b0, b1), b2);
            let vatten = _mm_max_epu8(vop, v1);
            let vnl = _mm_subs_epu8(vbest, vatten);
            let imp = _mm_movemask_epi8(_mm_and_si128(need, _mm_cmpgt_epi8(vnl, vcur))) as u32;
            if imp == 0 {
                idx += 16;
                continue;
            }
            let first = imp.trailing_zeros() as usize;
            let chunk_end = idx + 16;
            let mut j = idx + first;
            while j < chunk_end {
                let cur = sky_light[j];
                if cur < 14 {
                    let op = opacity[j];
                    if op < 15 {
                        let best = sky_light[j - 1]
                            .max(sky_light[j + 1])
                            .max(sky_light[j - gx])
                            .max(sky_light[j + gx])
                            .max(sky_light[j - stride_y_g])
                            .max(sky_light[j + stride_y_g]);
                        let atten = op.max(1);
                        if best > atten {
                            let nl = best - atten;
                            if nl > cur {
                                sky_light[j] = nl;
                                if nl > 1 {
                                    buckets[nl as usize].push(j as u32);
                                    active_mask |= 1u16 << nl;
                                }
                            }
                        }
                    }
                }
                j += 1;
            }
            idx = chunk_end;
        }
    }

    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        use core::arch::wasm32::*;
        let v1 = u8x16_splat(1);
        let v14 = u8x16_splat(14);
        let v15 = u8x16_splat(15);
        let sky_ptr = sky_light.as_ptr();
        let op_ptr = opacity.as_ptr();
        while idx + 16 <= scan_end {
            let vcur = unsafe { v128_load(sky_ptr.add(idx) as *const v128) };
            let vop = unsafe { v128_load(op_ptr.add(idx) as *const v128) };
            let need = v128_and(u8x16_lt(vcur, v14), u8x16_lt(vop, v15));
            if u8x16_bitmask(need) == 0 {
                idx += 16;
                continue;
            }
            let b0 = u8x16_max(
                unsafe { v128_load(sky_ptr.add(idx - 1) as *const v128) },
                unsafe { v128_load(sky_ptr.add(idx + 1) as *const v128) },
            );
            let b1 = u8x16_max(
                unsafe { v128_load(sky_ptr.add(idx - gx) as *const v128) },
                unsafe { v128_load(sky_ptr.add(idx + gx) as *const v128) },
            );
            let b2 = u8x16_max(
                unsafe { v128_load(sky_ptr.add(idx - stride_y_g) as *const v128) },
                unsafe { v128_load(sky_ptr.add(idx + stride_y_g) as *const v128) },
            );
            let vbest = u8x16_max(u8x16_max(b0, b1), b2);
            let vatten = u8x16_max(vop, v1);
            let vnl = u8x16_sub_sat(vbest, vatten);
            let imp = u8x16_bitmask(v128_and(need, u8x16_gt(vnl, vcur))) as u32;
            if imp == 0 {
                idx += 16;
                continue;
            }
            let first = imp.trailing_zeros() as usize;
            let chunk_end = idx + 16;
            let mut j = idx + first;
            while j < chunk_end {
                let cur = sky_light[j];
                if cur < 14 {
                    let op = opacity[j];
                    if op < 15 {
                        let best = sky_light[j - 1]
                            .max(sky_light[j + 1])
                            .max(sky_light[j - gx])
                            .max(sky_light[j + gx])
                            .max(sky_light[j - stride_y_g])
                            .max(sky_light[j + stride_y_g]);
                        let atten = op.max(1);
                        if best > atten {
                            let nl = best - atten;
                            if nl > cur {
                                sky_light[j] = nl;
                                if nl > 1 {
                                    buckets[nl as usize].push(j as u32);
                                    active_mask |= 1u16 << nl;
                                }
                            }
                        }
                    }
                }
                j += 1;
            }
            idx = chunk_end;
        }
    }

    while idx < scan_end {
        let cur = sky_light[idx];
        if cur < 14 {
            let op = opacity[idx];
            if op < 15 {
                let best = sky_light[idx - 1]
                    .max(sky_light[idx + 1])
                    .max(sky_light[idx - gx])
                    .max(sky_light[idx + gx])
                    .max(sky_light[idx - stride_y_g])
                    .max(sky_light[idx + stride_y_g]);
                let atten = op.max(1);
                if best > atten {
                    let nl = best - atten;
                    if nl > cur {
                        sky_light[idx] = nl;
                        if nl > 1 {
                            buckets[nl as usize].push(idx as u32);
                            active_mask |= 1u16 << nl;
                        }
                    }
                }
            }
        }
        idx += 1;
    }
    if active_mask != 0 {
        run_light_bfs_padded_mask_inner::<false>(sky_light, opacity, buckets, gx, stride_y_g, active_mask, None);
    }
}

/// Exact sentinel-padded vertical sky-light trace (flat-2D SSE2/simd128) + direct-relax pass + 3D BFS.
#[allow(clippy::too_many_arguments)]
fn fill_sky_light_and_bfs_padded(
    sky_light: &mut [u8],
    opacity: &[u8],
    buckets: &mut [Vec<u32>; 16],
    col_sky: &mut Vec<u8>,
    sky_15_layer: &mut Vec<u8>,
    sky_15_dims: &mut (usize, usize),
    min_y: i32,
    light_floor_y: Option<i32>,
    top_non_air_ly: usize,
    sx: usize,
    sy: usize,
    sz: usize,
) {
    let gx = sx + 2;
    let gz = sz + 2;
    let stride_y_g = gx * gz;
    ensure_sky_15_layer(sky_15_layer, sky_15_dims, gx, gz);
    col_sky.clear();
    col_sky.extend_from_slice(sky_15_layer);

    let mut highest_dark_ly: usize = 0;
    for ly in (1..=sy).rev() {
        let y = min_y + (ly - 1) as i32;
        if let Some(fy) = light_floor_y {
            if y < fy {
                sky_light[stride_y_g..(ly + 1) * stride_y_g].fill(0);
                if highest_dark_ly == 0 {
                    highest_dark_ly = ly;
                }
                break;
            }
        }
        let y_off = ly * stride_y_g;
        if ly > top_non_air_ly {
            sky_light[y_off..y_off + stride_y_g].copy_from_slice(sky_15_layer);
            continue;
        }
        let layer_dark = vertical_sky_step_flat(
            col_sky,
            &opacity[y_off..y_off + stride_y_g],
            &mut sky_light[y_off..y_off + stride_y_g],
        );
        if layer_dark && highest_dark_ly == 0 {
            highest_dark_ly = ly;
        }
    }
    relax_sky_light_nondirectional_and_bfs(sky_light, opacity, buckets, highest_dark_ly, sx, sz);
}

/// Wave 20 Perf P0.3: Monomorphized directional light BFS using 1-byte `occ_id` + 256-byte `OCC_LUT`.
/// Checks `nl <= light[v]` BEFORE reading `occ_id[v]` and skips `OCC_LUT` whenever both cells are non-partial.
#[allow(clippy::too_many_arguments)]
fn run_light_bfs_padded_directional_inner<const TRACK_TOUCHED: bool>(
    light: &mut [u8],
    opacity: &[u8],
    occ_id: &[u8],
    buckets: &mut [Vec<u32>; 16],
    stride_z: usize,
    stride_y: usize,
    mut active_mask: u16,
    mut touched: Option<&mut Vec<u32>>,
) {
    while active_mask != 0 {
        let level = (15 - active_mask.leading_zeros()) as u8;
        active_mask &= !(1u16 << level);
        while let Some(u) = buckets[level as usize].pop() {
            let u = u as usize;
            if light[u] != level {
                continue;
            }
            let oid_u = occ_id[u];
            let occ_u = if oid_u != 0 { OCC_LUT[oid_u as usize] } else { 0 };
            for (v, su, sv) in [
                (u - 1, OCC_WEST_SHIFT, OCC_EAST_SHIFT),
                (u + 1, OCC_EAST_SHIFT, OCC_WEST_SHIFT),
                (u - stride_z, OCC_NORTH_SHIFT, OCC_SOUTH_SHIFT),
                (u + stride_z, OCC_SOUTH_SHIFT, OCC_NORTH_SHIFT),
                (u - stride_y, OCC_DOWN_SHIFT, OCC_UP_SHIFT),
                (u + stride_y, OCC_UP_SHIFT, OCC_DOWN_SHIFT),
            ] {
                let op = opacity[v];
                let nl = level.saturating_sub(op.max(1));
                if nl <= light[v] {
                    continue;
                }
                let oid_v = occ_id[v];
                if (oid_u | oid_v) != 0
                    && (((occ_u >> su) | (OCC_LUT[oid_v as usize] >> sv)) & 0xF) == 0xF
                {
                    continue;
                }
                if TRACK_TOUCHED && light[v] == 0 {
                    if let Some(t) = touched.as_deref_mut() {
                        t.push(v as u32);
                    }
                }
                light[v] = nl;
                if nl > 1 {
                    buckets[nl as usize].push(v as u32);
                    active_mask |= 1u16 << nl;
                }
            }
        }
    }
}

/// Wave 20 Perf P0.2: Band-split flat-2D SSE2 vertical sky trace + exact non-directional bypass (`pmin_ly > highest_dark_ly + 1`)
/// + SSE2/simd128-prefiltered directional dark-cell direct-relax + directional BFS!
#[allow(clippy::too_many_arguments)]
fn fill_sky_light_and_bfs_padded_directional(
    sky_light: &mut [u8],
    opacity: &[u8],
    occ_id: &[u8],
    buckets: &mut [Vec<u32>; 16],
    col_sky: &mut Vec<u8>,
    col_down: &mut Vec<u8>,
    sky_15_layer: &mut Vec<u8>,
    sky_15_dims: &mut (usize, usize),
    min_y: i32,
    light_floor_y: Option<i32>,
    top_non_air_ly: usize,
    pmin_ly: usize,
    pmax_ly: usize,
    sx: usize,
    sy: usize,
    sz: usize,
) {
    let gx = sx + 2;
    let gz = sz + 2;
    let stride_y_g = gx * gz;
    ensure_sky_15_layer(sky_15_layer, sky_15_dims, gx, gz);
    col_sky.clear();
    col_sky.extend_from_slice(sky_15_layer);
    let mut down_initialized = false;

    let mut highest_dark_ly: usize = 0;
    for ly in (1..=sy).rev() {
        let y = min_y + (ly - 1) as i32;
        if let Some(fy) = light_floor_y {
            if y < fy {
                sky_light[stride_y_g..(ly + 1) * stride_y_g].fill(0);
                if highest_dark_ly == 0 {
                    highest_dark_ly = ly;
                }
                break;
            }
        }
        let y_off = ly * stride_y_g;
        if ly > top_non_air_ly && ly > pmax_ly {
            sky_light[y_off..y_off + stride_y_g].copy_from_slice(sky_15_layer);
            continue;
        }
        if ly > pmax_ly || ly + 1 < pmin_ly {
            let layer_dark = vertical_sky_step_flat(
                col_sky,
                &opacity[y_off..y_off + stride_y_g],
                &mut sky_light[y_off..y_off + stride_y_g],
            );
            if layer_dark && highest_dark_ly == 0 {
                highest_dark_ly = ly;
            }
        } else if ly + 1 == pmin_ly {
            // Transition layer immediately below `pmin_ly`: `occ_id == 0` everywhere here, so a column is blocked
            // iff the layer above ended with a full bottom occlusion face (`col_down == 0xF`).
            if down_initialized {
                for off in 0..stride_y_g {
                    if col_down[off] == 0xF {
                        col_sky[off] = 0;
                    }
                }
            }
            let layer_dark = vertical_sky_step_flat(
                col_sky,
                &opacity[y_off..y_off + stride_y_g],
                &mut sky_light[y_off..y_off + stride_y_g],
            );
            if layer_dark && highest_dark_ly == 0 {
                highest_dark_ly = ly;
            }
        } else {
            // Inside partial band `pmin_ly..=pmax_ly`.
            if !down_initialized {
                if col_down.len() == stride_y_g {
                    col_down.fill(0);
                } else {
                    col_down.clear();
                    col_down.resize(stride_y_g, 0);
                }
                down_initialized = true;
            }
            let mut layer_dark = false;
            let op_layer = &opacity[y_off..y_off + stride_y_g];
            let occ_layer = &occ_id[y_off..y_off + stride_y_g];
            let sky_layer = &mut sky_light[y_off..y_off + stride_y_g];
            for off in 0..stride_y_g {
                let s0 = col_sky[off];
                let op = op_layer[off];
                let oid = occ_layer[off];
                let down = col_down[off];
                let ns = if s0 == 0 || op >= 15 {
                    col_down[off] = 0;
                    0
                } else if (down | oid) == 0 {
                    if op == 0 && s0 == 15 { 15 } else { s0.saturating_sub(op.max(1)) }
                } else {
                    let occ = OCC_LUT[oid as usize];
                    let up = ((occ >> OCC_UP_SHIFT) & 0xF) as u8;
                    if (down | up) == 0xF {
                        col_down[off] = 0;
                        0
                    } else {
                        let v = if op == 0 && s0 == 15 { 15 } else { s0.saturating_sub(op.max(1)) };
                        col_down[off] = if v > 0 { ((occ >> OCC_DOWN_SHIFT) & 0xF) as u8 } else { 0 };
                        v
                    }
                };
                col_sky[off] = ns;
                sky_layer[off] = ns;
                if ns < 14 && op < 15 {
                    layer_dark = true;
                }
            }
            if layer_dark && highest_dark_ly == 0 {
                highest_dark_ly = ly;
            }
        }
    }

    if highest_dark_ly == 0 {
        return;
    }

    // Mathematical bit-exact bypass: every improving relaxation touches `(u -> v)` with `ly(v) <= highest_dark_ly`
    // and `ly(u) <= highest_dark_ly + 1`. When `pmin_ly > highest_dark_ly + 1`, ZERO partial cells can participate!
    if pmin_ly > highest_dark_ly + 1 {
        relax_sky_light_nondirectional_and_bfs(sky_light, opacity, buckets, highest_dark_ly, sx, sz);
        return;
    }

    // True directional grid: contiguous flat-3D SIMD unoccluded upper-bound prefilter + directional relaxation!
    let mut active_mask: u16 = 0;
    let mut idx = stride_y_g + gx + 1;
    let scan_end = highest_dark_ly * stride_y_g + sz * gx + sx + 1;

    #[inline(always)]
    fn relax_dir_voxel(
        j: usize,
        sky_light: &mut [u8],
        opacity: &[u8],
        occ_id: &[u8],
        buckets: &mut [Vec<u32>; 16],
        active_mask: &mut u16,
        gx: usize,
        stride_y_g: usize,
    ) {
        let cur = sky_light[j];
        if cur >= 14 {
            return;
        }
        let op = opacity[j];
        if op >= 15 {
            return;
        }
        let atten = op.max(1);
        let oid_j = occ_id[j];
        let occ_j = if oid_j != 0 { OCC_LUT[oid_j as usize] } else { 0 };
        let mut best = 0u8;
        for (nb, sj, snb) in [
            (j - 1, OCC_WEST_SHIFT, OCC_EAST_SHIFT),
            (j + 1, OCC_EAST_SHIFT, OCC_WEST_SHIFT),
            (j - gx, OCC_NORTH_SHIFT, OCC_SOUTH_SHIFT),
            (j + gx, OCC_SOUTH_SHIFT, OCC_NORTH_SHIFT),
            (j - stride_y_g, OCC_DOWN_SHIFT, OCC_UP_SHIFT),
            (j + stride_y_g, OCC_UP_SHIFT, OCC_DOWN_SHIFT),
        ] {
            let ns = sky_light[nb];
            if ns <= best {
                continue;
            }
            let oid_nb = occ_id[nb];
            if (oid_j | oid_nb) != 0
                && (((occ_j >> sj) | (OCC_LUT[oid_nb as usize] >> snb)) & 0xF) == 0xF
            {
                continue;
            }
            best = ns;
        }
        if best > atten {
            let nl = best - atten;
            if nl > cur {
                sky_light[j] = nl;
                if nl > 1 {
                    buckets[nl as usize].push(j as u32);
                    *active_mask |= 1u16 << nl;
                }
            }
        }
    }

    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    unsafe {
        use core::arch::x86_64::*;
        let v1 = _mm_set1_epi8(1);
        let v14 = _mm_set1_epi8(14);
        let v15 = _mm_set1_epi8(15);
        let sky_ptr = sky_light.as_ptr();
        let op_ptr = opacity.as_ptr();
        while idx + 16 <= scan_end {
            let vcur = _mm_loadu_si128(sky_ptr.add(idx) as *const __m128i);
            let vop = _mm_loadu_si128(op_ptr.add(idx) as *const __m128i);
            let need = _mm_and_si128(_mm_cmplt_epi8(vcur, v14), _mm_cmplt_epi8(vop, v15));
            if _mm_movemask_epi8(need) == 0 {
                idx += 16;
                continue;
            }
            let b0 = _mm_max_epu8(
                _mm_loadu_si128(sky_ptr.add(idx - 1) as *const __m128i),
                _mm_loadu_si128(sky_ptr.add(idx + 1) as *const __m128i),
            );
            let b1 = _mm_max_epu8(
                _mm_loadu_si128(sky_ptr.add(idx - gx) as *const __m128i),
                _mm_loadu_si128(sky_ptr.add(idx + gx) as *const __m128i),
            );
            let b2 = _mm_max_epu8(
                _mm_loadu_si128(sky_ptr.add(idx - stride_y_g) as *const __m128i),
                _mm_loadu_si128(sky_ptr.add(idx + stride_y_g) as *const __m128i),
            );
            let vbest = _mm_max_epu8(_mm_max_epu8(b0, b1), b2);
            let vatten = _mm_max_epu8(vop, v1);
            let vnl = _mm_subs_epu8(vbest, vatten);
            let imp = _mm_movemask_epi8(_mm_and_si128(need, _mm_cmpgt_epi8(vnl, vcur))) as u32;
            if imp == 0 {
                idx += 16;
                continue;
            }
            let first = imp.trailing_zeros() as usize;
            let chunk_end = idx + 16;
            let mut j = idx + first;
            while j < chunk_end {
                relax_dir_voxel(j, sky_light, opacity, occ_id, buckets, &mut active_mask, gx, stride_y_g);
                j += 1;
            }
            idx = chunk_end;
        }
    }

    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        use core::arch::wasm32::*;
        let v1 = u8x16_splat(1);
        let v14 = u8x16_splat(14);
        let v15 = u8x16_splat(15);
        let sky_ptr = sky_light.as_ptr();
        let op_ptr = opacity.as_ptr();
        while idx + 16 <= scan_end {
            let vcur = unsafe { v128_load(sky_ptr.add(idx) as *const v128) };
            let vop = unsafe { v128_load(op_ptr.add(idx) as *const v128) };
            let need = v128_and(u8x16_lt(vcur, v14), u8x16_lt(vop, v15));
            if u8x16_bitmask(need) == 0 {
                idx += 16;
                continue;
            }
            let b0 = u8x16_max(
                unsafe { v128_load(sky_ptr.add(idx - 1) as *const v128) },
                unsafe { v128_load(sky_ptr.add(idx + 1) as *const v128) },
            );
            let b1 = u8x16_max(
                unsafe { v128_load(sky_ptr.add(idx - gx) as *const v128) },
                unsafe { v128_load(sky_ptr.add(idx + gx) as *const v128) },
            );
            let b2 = u8x16_max(
                unsafe { v128_load(sky_ptr.add(idx - stride_y_g) as *const v128) },
                unsafe { v128_load(sky_ptr.add(idx + stride_y_g) as *const v128) },
            );
            let vbest = u8x16_max(u8x16_max(b0, b1), b2);
            let vatten = u8x16_max(vop, v1);
            let vnl = u8x16_sub_sat(vbest, vatten);
            let imp = u8x16_bitmask(v128_and(need, u8x16_gt(vnl, vcur))) as u32;
            if imp == 0 {
                idx += 16;
                continue;
            }
            let first = imp.trailing_zeros() as usize;
            let chunk_end = idx + 16;
            let mut j = idx + first;
            while j < chunk_end {
                relax_dir_voxel(j, sky_light, opacity, occ_id, buckets, &mut active_mask, gx, stride_y_g);
                j += 1;
            }
            idx = chunk_end;
        }
    }

    while idx < scan_end {
        relax_dir_voxel(idx, sky_light, opacity, occ_id, buckets, &mut active_mask, gx, stride_y_g);
        idx += 1;
    }
    if active_mask != 0 {
        run_light_bfs_padded_directional_inner::<false>(
            sky_light, opacity, occ_id, buckets, gx, stride_y_g, active_mask, None,
        );
    }
}

/// Extract unpadded `(sx, sy, sz)` slice from a 1-voxel sentinel-padded `(sx+2, sy+2, sz+2)` buffer.
fn unpad_grid_u8(src: &[u8], sx: usize, sy: usize, sz: usize) -> Vec<u8> {
    let gx = sx + 2;
    let gz = sz + 2;
    let stride_y_g = gx * gz;
    let mut out = vec![0u8; sx * sy * sz];
    let mut dst_off = 0usize;
    for ly in 1..=sy {
        let y_off = ly * stride_y_g;
        for lz in 1..=sz {
            let row = y_off + lz * gx + 1;
            out[dst_off..dst_off + sx].copy_from_slice(&src[row..row + sx]);
            dst_off += sx;
        }
    }
    out
}

/// Compute exact Mojang block light, sky light, and `WORLD_SURFACE` heightmap
/// over bounded padded 3D grid `(min_x-2..=max_x+2, min_y..=max_y+3, min_z-2..=max_z+2)`.
pub fn compute_light_grid(blocks: &BTreeMap<Pos, Block>, env: &WorldEnvironment) -> LightGrid {
    compute_light_grid_with_water_opacity(blocks, env, 1)
}

/// Version-aware light engine supporting pre-1.13 Java water opacity (`3`) vs 1.13+ (`1`).
pub fn compute_light_grid_with_water_opacity(
    blocks: &BTreeMap<Pos, Block>,
    env: &WorldEnvironment,
    water_opacity: u8,
) -> LightGrid {
    let has_sky_light = env.dimension.has_sky_light();
    let sky_darken = sky_darken_for_time(env);
    let spawn_sky_darken = spawn_sky_darken_for_env(env);

    // Find non-air bounding box
    let mut bmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
    let mut bmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
    let mut any = false;
    for (&p, blk) in blocks {
        if blk.is_air() {
            continue;
        }
        any = true;
        bmin.x = bmin.x.min(p.x);
        bmin.y = bmin.y.min(p.y);
        bmin.z = bmin.z.min(p.z);
        bmax.x = bmax.x.max(p.x);
        bmax.y = bmax.y.max(p.y);
        bmax.z = bmax.z.max(p.z);
    }

    if !any {
        let floor_y = env.light_floor_y.unwrap_or(0);
        return LightGrid {
            min: Pos::new(0, floor_y, 0),
            max: Pos::new(0, floor_y, 0),
            size_x: 1,
            size_y: 1,
            size_z: 1,
            block_light: vec![0],
            sky_light: vec![if has_sky_light { 15 } else { 0 }],
            opacity: vec![0],
            heightmap: vec![floor_y],
            floor_y,
            sky_darken,
            spawn_sky_darken,
            has_sky_light,
        };
    }

    let floor_y = env.light_floor_y.unwrap_or(bmin.y);
    let min = Pos::new(bmin.x - 2, bmin.y.min(floor_y), bmin.z - 2);
    let max = Pos::new(bmax.x + 2, bmax.y + 3, bmax.z + 2);
    let size_x = (max.x - min.x + 1) as usize;
    let size_y = (max.y - min.y + 1) as usize;
    let size_z = (max.z - min.z + 1) as usize;
    let gx = size_x + 2;
    let gy = size_y + 2;
    let gz = size_z + 2;
    let stride_y_g = gx * gz;
    let total_g = gy * stride_y_g;

    let mut opacity_g = vec![0u8; total_g];
    stamp_opacity_border(&mut opacity_g, gx, gy, gz);
    let mut block_light_g = vec![0u8; total_g];
    let mut sky_light_g = vec![0u8; total_g];
    let mut heightmap = vec![floor_y; size_x * size_z];
    let mut buckets: [Vec<u32>; 16] = Default::default();
    let mut has_block_emitters = false;
    // Compact 1-byte occlusion IDs (`0..=55`). Stays empty when no partial blocks exist.
    let mut occ_id_g: Vec<u8> = Vec::new();
    let mut top_non_air_ly: usize = 0;
    let mut pmin_ly: usize = usize::MAX;
    let mut pmax_ly: usize = 0;

    // Step 1: Populate opacity, heightmap, and initial block-light emitters
    for (&p, blk) in blocks {
        if blk.is_air() {
            continue;
        }
        let dx = (p.x - min.x) as usize;
        let dy = (p.y - min.y) as usize;
        let dz = (p.z - min.z) as usize;
        let ly = dy + 1;
        let idx = ly * stride_y_g + (dz + 1) * gx + (dx + 1);
        if ly > top_non_air_ly {
            top_non_air_ly = ly;
        }

        let mut op = block_light_opacity(blk);
        if water_opacity > 1 && blk.is_water() && op < water_opacity {
            op = water_opacity;
        }
        opacity_g[idx] = op;
        if op < 15 {
            let oid = block_light_occlusion_id(blk);
            if oid != 0 {
                if occ_id_g.is_empty() {
                    occ_id_g.resize(total_g, 0);
                }
                occ_id_g[idx] = oid;
                pmin_ly = pmin_ly.min(ly);
                pmax_ly = pmax_ly.max(ly);
            }
        }

        let col = dz * size_x + dx;
        let top_y = p.y + 1;
        if top_y > heightmap[col] {
            heightmap[col] = top_y;
        }

        let emit = block_light_emission(blk);
        if emit > 0 {
            block_light_g[idx] = emit;
            if emit > 1 {
                has_block_emitters = true;
                buckets[emit as usize].push(idx as u32);
            }
        }
    }

    // Step 2: Block-light multi-source BFS (skipped completely when no emitters exist!)
    if has_block_emitters && occ_id_g.is_empty() {
        run_light_bfs_padded(&mut block_light_g, &opacity_g, &mut buckets, gx, stride_y_g);
    } else if has_block_emitters {
        run_light_bfs_padded_directional_inner::<false>(
            &mut block_light_g, &opacity_g, &occ_id_g, &mut buckets, gx, stride_y_g, 0xFFFC, None,
        );
    }

    // Step 3: Sky-light vertical column trace + dark-cell frontier + 3D BFS flood
    if has_sky_light {
        let mut col_sky = Vec::new();
        let mut sky_15_layer = Vec::new();
        let mut sky_15_dims = (0usize, 0usize);
        if occ_id_g.is_empty() {
            fill_sky_light_and_bfs_padded(
                &mut sky_light_g,
                &opacity_g,
                &mut buckets,
                &mut col_sky,
                &mut sky_15_layer,
                &mut sky_15_dims,
                min.y,
                env.light_floor_y,
                top_non_air_ly,
                size_x,
                size_y,
                size_z,
            );
        } else {
            let mut col_down = Vec::new();
            fill_sky_light_and_bfs_padded_directional(
                &mut sky_light_g,
                &opacity_g,
                &occ_id_g,
                &mut buckets,
                &mut col_sky,
                &mut col_down,
                &mut sky_15_layer,
                &mut sky_15_dims,
                min.y,
                env.light_floor_y,
                top_non_air_ly,
                pmin_ly,
                pmax_ly,
                size_x,
                size_y,
                size_z,
            );
        }
    }

    let block_light = unpad_grid_u8(&block_light_g, size_x, size_y, size_z);
    let sky_light = if has_sky_light {
        unpad_grid_u8(&sky_light_g, size_x, size_y, size_z)
    } else {
        vec![0u8; size_x * size_y * size_z]
    };
    let opacity = unpad_grid_u8(&opacity_g, size_x, size_y, size_z);

    LightGrid {
        min,
        max,
        size_x,
        size_y,
        size_z,
        block_light,
        sky_light,
        opacity,
        heightmap,
        floor_y,
        sky_darken,
        spawn_sky_darken,
        has_sky_light,
    }
}

// ============================================================================
// 3. EXACT MOJANG MOB SPAWNING, CLEARANCE, SPIDER-PROOFING & HEIGHTMAP LC
// ============================================================================

/// Mojang player distance spawning / despawning zone relative to `player_pos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpawnSphereZone {
    /// `< 24.0` blocks: hard no-spawn sphere!
    TooCloseNoSpawn,
    /// `24.0..=32.0` blocks: optimal spawning zone (mobs stay active and never randomly despawn).
    ActiveOptimal,
    /// `32.0 < d <= 128.0` blocks: valid spawning, subject to soft/random idle despawning.
    ActiveSoftDespawn,
    /// `> 128.0` blocks: instant despawn sphere!
    InstantDespawn,
    /// No `player_pos` configured in `WorldEnvironment`.
    NoPlayerConfigured,
}

impl SpawnSphereZone {
    pub const fn as_str(self) -> &'static str {
        match self {
            SpawnSphereZone::TooCloseNoSpawn => "too_close_no_spawn",
            SpawnSphereZone::ActiveOptimal => "active_optimal",
            SpawnSphereZone::ActiveSoftDespawn => "active_soft_despawn",
            SpawnSphereZone::InstantDespawn => "instant_despawn",
            SpawnSphereZone::NoPlayerConfigured => "no_player_configured",
        }
    }

    pub const fn allows_spawn(self) -> bool {
        matches!(
            self,
            SpawnSphereZone::ActiveOptimal
                | SpawnSphereZone::ActiveSoftDespawn
                | SpawnSphereZone::NoPlayerConfigured
        )
    }

    pub const fn rate_factor(self) -> f64 {
        match self {
            SpawnSphereZone::ActiveOptimal | SpawnSphereZone::NoPlayerConfigured => 1.0,
            SpawnSphereZone::ActiveSoftDespawn => 0.85,
            SpawnSphereZone::TooCloseNoSpawn | SpawnSphereZone::InstantDespawn => 0.0,
        }
    }
}

/// Classify a candidate mob spawn voxel against Mojang's exact 24 / 32 / 128-block spheres.
pub fn spawn_sphere_zone(pos: Pos, player_pos: Option<[f64; 3]>) -> SpawnSphereZone {
    let Some(pp) = player_pos else {
        return SpawnSphereZone::NoPlayerConfigured;
    };
    let dx = (pos.x as f64 + 0.5) - pp[0];
    let dy = (pos.y as f64) - pp[1];
    let dz = (pos.z as f64 + 0.5) - pp[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    if dist_sq < 24.0 * 24.0 {
        SpawnSphereZone::TooCloseNoSpawn
    } else if dist_sq <= 32.0 * 32.0 {
        SpawnSphereZone::ActiveOptimal
    } else if dist_sq <= 128.0 * 128.0 {
        SpawnSphereZone::ActiveSoftDespawn
    } else {
        SpawnSphereZone::InstantDespawn
    }
}

/// Version-aware maximum block light allowing standard Overworld/End hostile spawns:
/// - Modern 1.18+ (`Java1_18`, `Java1_21`, `Java1_21_4`, `Java1_21Exp`, `Java26_1`, `Bedrock1_21`): **`0`** (`block_light == 0`)
/// - Pre-1.18 (`JavaBeta1_7`..`Java1_16`): **`7`** (`block_light <= 7`)
pub const fn hostile_max_block_light(version: MinecraftVersion) -> u8 {
    version.rules().hostile_spawn_block_light_limit
}

/// Returns `true` if `block` is a fire-immune-only spawning surface (`MagmaBlock`),
/// where Overworld mobs cannot spawn, while fire-immune Nether mobs (Zombified Piglin,
/// Magma Cube, Blaze, Wither Skeleton) CAN spawn.
#[inline]
pub fn is_magma_surface(block: &Block) -> bool {
    matches!(
        block,
        Block::Solid {
            material: Material::MagmaBlock
        }
    ) || matches!(block, Block::Custom { id, .. } if clean_id(id) == "magma_block")
}

/// Exact Mojang Java `isValidSpawn` surface check for land mobs standing on top of `block`.
///
/// Key Mojang rules:
/// - **Spawnable (`true`)**: Full opaque solids, `TopSlab`, double slabs, top-half stairs,
///   `RedstoneBlock`, `SeaLantern`, `Barrel`, `Furnace`, `Crafter`, `PackedIce`, `BlueIce`,
///   `SoulSand`, `MagmaBlock` (filtered to fire-immune mobs in class checks), `Observer`,
///   `Dropper`, `Dispenser`, `Target`, `NoteBlock`, `Tnt`, `Obsidian`, `GlazedTerracotta`,
///   unlit `Lamp`/`CopperBulb`, `Sand`/`Gravel`/`ConcretePowder`.
/// - **Non-spawnable (`false`)**: `Glass`, `TintedGlass`, `Glowstone`, `Ice`, `Bedrock`,
///   `Slime`, `Honey`, `Leaves`, `Piston`, `Hopper`, `Chest`, `Lectern`, `Composter`,
///   `Cauldron`, `ShulkerBox`, `Anvil`, bottom slabs, bottom stairs, `Trapdoor`, `Carpet`,
///   `Button`, `PressurePlate`, `Rail`, `Dust`, `Torch`, `Scaffolding`, `Farmland`, `DirtPath`.
pub fn is_spawnable_surface(block: &Block) -> bool {
    match block {
        Block::Solid { material } => !matches!(
            material,
            Material::Bedrock | Material::Ice | Material::TintedGlass
        ),

        Block::TopSlab
        | Block::Target { .. }
        | Block::RedstoneBlock
        | Block::Obsidian
        | Block::GlazedTerracotta
        | Block::Observer { .. }
        | Block::Dropper { .. }
        | Block::Dispenser { .. }
        | Block::NoteBlock { .. }
        | Block::Tnt => true,

        // Exact Mojang rule: lit Redstone Lamps & Copper Bulbs are STILL full spawnable surfaces
        // (Slimes / Magma Cubes ignore light; light-sensitive hostiles are excluded by block_light > 0!)
        Block::Lamp { .. } => true,
        Block::CopperBulb { .. } => true,

        Block::Container { kind, .. } => matches!(
            kind,
            ContainerKind::Barrel | ContainerKind::Furnace | ContainerKind::Crafter
        ),

        Block::Falling { kind } => !matches!(kind, GravityKind::Anvil),

        Block::Air
        | Block::Glass
        | Block::Glowstone
        | Block::Slime
        | Block::Honey
        | Block::Dust { .. }
        | Block::Torch { .. }
        | Block::Repeater { .. }
        | Block::Comparator { .. }
        | Block::Piston { .. }
        | Block::PistonHead { .. }
        | Block::MovingPiston { .. }
        | Block::Lever { .. }
        | Block::Button { .. }
        | Block::Hopper { .. }
        | Block::Rail { .. }
        | Block::Trapdoor { .. }
        | Block::Door { .. }
        | Block::FenceGate { .. }
        | Block::Fluid { .. }
        | Block::BubbleColumn { .. }
        | Block::PressurePlate { .. }
        | Block::Tripwire { .. }
        | Block::SculkSensor { .. }
        | Block::DaylightDetector { .. }
        | Block::Leaves { .. } => false,

        Block::Custom { id, props, flags } => {
            let clean = clean_id(id);
            if clean.ends_with("_slab") {
                return matches!(
                    props.get("type").map(String::as_str),
                    Some("top") | Some("double")
                );
            }
            if clean.ends_with("_stairs") {
                return props.get("half").map(String::as_str) == Some("top");
            }
            if clean == "snow" {
                return props.get("layers").map(String::as_str) == Some("8");
            }
            if clean == "soul_sand" || clean == "sea_lantern" || clean == "magma_block" {
                return true;
            }
            if clean.ends_with("_leaves")
                || clean == "carpet"
                || clean.ends_with("_carpet")
                || clean.ends_with("_trapdoor")
                || clean.ends_with("_door")
                || clean.ends_with("_fence")
                || clean.ends_with("_fence_gate")
                || clean.ends_with("_wall")
                || clean.ends_with("_button")
                || clean.ends_with("_pressure_plate")
                || clean.ends_with("_sign")
                || clean.ends_with("_banner")
                || clean.ends_with("_bed")
                || clean.ends_with("_rail")
                || clean.ends_with("_stained_glass")
                || clean.ends_with("_glass_pane")
                || clean.ends_with("_shulker_box")
                || clean.contains("_grate")
                || matches!(
                    clean,
                    "glass"
                        | "tinted_glass"
                        | "glass_pane"
                        | "glowstone"
                        | "ice"
                        | "frosted_ice"
                        | "bedrock"
                        | "slime_block"
                        | "honey_block"
                        | "scaffolding"
                        | "farmland"
                        | "dirt_path"
                        | "rail"
                        | "piston"
                        | "sticky_piston"
                        | "hopper"
                        | "chest"
                        | "trapped_chest"
                        | "ender_chest"
                        | "shulker_box"
                        | "lectern"
                        | "composter"
                        | "cauldron"
                        | "anvil"
                        | "chipped_anvil"
                        | "damaged_anvil"
                        | "barrier"
                        | "spawner"
                        | "beacon"
                        | "enchanting_table"
                        | "brewing_stand"
                        | "campfire"
                        | "soul_campfire"
                )
            {
                return false;
            }
            (*flags & MC_FLAG_STURDY_TOP) != 0 && (*flags & MC_FLAG_TRANSPARENT) == 0
        }
    }
}

/// Exact Mojang `NaturalSpawner.isValidEmptySpawnBlock` check for a mob's feet voxel.
///
/// In Mojang Java, redstone dust, rails, buttons, pressure plates, carpet, tripwire,
/// torches, fluids, slabs, walls, fences, signs, and trapdoors ALL prevent land mob
/// spawning inside that voxel. Only `Air` (and benign non-colliding grass/flowers) passes.
pub fn is_non_spawn_blocking_space(block: Option<&Block>) -> bool {
    match block {
        None | Some(Block::Air) => true,
        Some(Block::Custom { id, .. }) => {
            let clean = clean_id(id);
            matches!(
                clean,
                "air"
                    | "cave_air"
                    | "void_air"
                    | "light"
                    | "short_grass"
                    | "tall_grass"
                    | "fern"
                    | "large_fern"
                    | "dead_bush"
                    | "dandelion"
                    | "poppy"
                    | "blue_orchid"
                    | "allium"
                    | "azure_bluet"
                    | "oxeye_daisy"
                    | "cornflower"
                    | "lily_of_the_valley"
                    | "wither_rose"
                    | "sunflower"
                    | "lilac"
                    | "rose_bush"
                    | "peony"
            )
        }
        Some(_) => false,
    }
}

/// Return the local bottom collision height (`0.0..1.0`) of an overhead block inside a voxel
/// above the spawn feet (`dy >= 1`), or `None` if the voxel is completely clear for spawning.
fn overhead_bottom_offset(block: Option<&Block>) -> Option<f64> {
    let blk = match block {
        None | Some(Block::Air) => return None,
        Some(b) => b,
    };
    if is_non_spawn_blocking_space(Some(blk)) {
        return None;
    }
    match blk {
        // Closed ceiling trapdoor occupies y = 13/16 .. 1.0 inside block y+1 -> bottom at 0.8125!
        Block::Trapdoor { open: false } => Some(0.8125),
        Block::Trapdoor { open: true } => Some(0.0),
        // Top slab occupies y = 0.5 .. 1.0 -> bottom at 0.5!
        Block::TopSlab => Some(0.5),
        Block::Custom { id, props, .. } => {
            let clean = clean_id(id);
            if clean.ends_with("_trapdoor") {
                let open = prop_is_true(props, "open", false);
                if open {
                    return Some(0.0);
                }
                // Default to "top" if half is omitted when placed as ceiling trapdoor
                return match props.get("half").map(String::as_str) {
                    Some("bottom") => Some(0.0),
                    _ => Some(0.8125),
                };
            }
            if clean.ends_with("_slab") {
                return match props.get("type").map(String::as_str) {
                    Some("top") => Some(0.5),
                    _ => Some(0.0),
                };
            }
            Some(0.0)
        }
        _ => Some(0.0),
    }
}

/// Exact vertical spawn clearance height above the floor at `pos` (in blocks, up to `4.0`).
///
/// Key Mojang farm values:
/// - `0.0`: feet voxel `pos` itself is blocked (solid, carpet, button, dust, water, slab, etc.).
/// - `1.0`: full block directly at `pos + Up` (only Spiders `0.9` could fit if 3×1×3 clear).
/// - `1.5`: `TopSlab` at `pos + Up`.
/// - `1.8125`: closed ceiling trapdoor at `pos + Up` -> **Creeper (`1.7`) YES, Zombie (`1.95`) & Skeleton (`1.99`) NO!**
/// - `2.0`: solid ceiling at `pos + 2*Up` (standard 2-high room: Creeper/Zombie/Skeleton/Witch YES; Wither Skeleton/Enderman NO).
/// - `2.5`: `TopSlab` ceiling at `pos + 2*Up` (Wither Skeleton `2.4` & Slime `2.04` YES; Enderman `2.9` NO).
/// - `3.0`: clear 3-high space (Enderman `2.9` & all standard hostile mobs fit).
/// - `4.0`: clear 4-high space (Nether Ghast `4.0` fits when 5×4×5 box is clear).
pub fn clearance_height_at(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> f64 {
    if !is_non_spawn_blocking_space(blocks.get(&pos)) {
        return 0.0;
    }
    if let Some(h1) = overhead_bottom_offset(blocks.get(&pos.add(0, 1, 0))) {
        return 1.0 + h1;
    }
    if let Some(h2) = overhead_bottom_offset(blocks.get(&pos.add(0, 2, 0))) {
        return 2.0 + h2;
    }
    if let Some(h3) = overhead_bottom_offset(blocks.get(&pos.add(0, 3, 0))) {
        return 3.0 + h3;
    }
    4.0
}

#[inline]
fn blocks_spider_neighbor(block: &Block) -> bool {
    if block.is_air() {
        return false;
    }
    if block.is_collidable() || block.is_fluid() {
        return true;
    }
    if let Block::Custom { id, .. } = block {
        let clean = clean_id(id);
        return clean == "carpet"
            || clean.ends_with("_carpet")
            || clean == "snow"
            || clean.ends_with("_trapdoor")
            || clean.ends_with("_slab")
            || clean.ends_with("_wall")
            || clean.ends_with("_fence");
    }
    false
}

/// Returns `true` if a Spider (`1.4 × 0.9 × 1.4` hitbox) is blocked from spawning at `pos`.
///
/// Centered at `(x + 0.5, z + 0.5)`, a Spider overlaps all 8 horizontal neighbors at `pos.y`.
/// Any solid block, carpet, slab, wall, fence, closed trapdoor, or fluid in any of those
/// 8 surrounding blocks (or at `pos` itself) completely blocks Spider spawns.
pub fn spider_blocked_at(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> bool {
    if !is_non_spawn_blocking_space(blocks.get(&pos)) {
        return true;
    }
    for dx in -1..=1 {
        for dz in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            if let Some(blk) = blocks.get(&pos.add(dx, 0, dz)) {
                if blocks_spider_neighbor(blk) {
                    return true;
                }
            }
        }
    }
    false
}

/// Compute all hostile/farm mob classes that can spawn at `pos` given surface, light,
/// vertical clearance, spider footprint, version, and environment.
pub fn spawn_classes_at(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    light: &LightGrid,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> (Vec<&'static str>, f64, bool) {
    // Wave 18 Gap #7: Overworld aquatic spawning (Squid Y=50..=64, GlowSquid Y<=30 & block_light==0, Ocean Monument Guardian)!
    if env.dimension == Dimension::Overworld && blocks.get(&pos).map(|b| b.is_water()).unwrap_or(false) {
        let mut aquatics: Vec<&'static str> = Vec::with_capacity(3);
        if env.ocean_monument && blocks.get(&pos.offset(Dir::Up)).map(|b| b.is_water()).unwrap_or(false) {
            aquatics.push("guardian");
        }
        if (50..=64).contains(&pos.y) {
            aquatics.push("squid");
        }
        if pos.y <= 30 && light.block_light_at(pos) == 0 {
            aquatics.push("glow_squid");
        }
        if !aquatics.is_empty() {
            return (aquatics, 1.0, true);
        }
    }
    let Some(below) = blocks.get(&pos.offset(Dir::Down)) else {
        return (Vec::new(), 0.0, true);
    };
    if !is_spawnable_surface(below) {
        return (Vec::new(), 0.0, true);
    }

    let clearance = clearance_height_at(blocks, pos);
    if clearance <= 0.0 {
        return (Vec::new(), 0.0, true);
    }

    let spider_blocked = spider_blocked_at(blocks, pos);
    let magma = is_magma_surface(below);
    let bl = light.block_light_at(pos);
    let sl = light.spawn_sky_light_at(pos);
    let max_bl = hostile_max_block_light(version);

    let mut classes: Vec<&'static str> = Vec::with_capacity(6);
    match env.dimension {
        Dimension::Overworld => {
            if !magma {
                if env.witch_hut {
                    if bl <= max_bl && sl <= 7 && clearance >= 1.95 {
                        classes.push("witch");
                    }
                    return (classes, clearance, spider_blocked);
                }
                if env.pillager_outpost {
                    if bl <= max_bl && sl <= 7 && clearance >= 1.95 {
                        classes.push("pillager");
                    }
                    return (classes, clearance, spider_blocked);
                }
                if matches!(env.biome, Biome::MushroomFields | Biome::DeepDark) {
                    return (classes, clearance, spider_blocked);
                }
                let open_sky = light.sky_light_at(pos) == 15;
                if bl <= max_bl && sl <= 7 {
                    if clearance >= 1.7 {
                        classes.push("creeper");
                    }
                    if clearance >= 1.95 {
                        classes.push("zombie");
                        if env.biome == Biome::Desert && open_sky {
                            classes.push("husk");
                        }
                        classes.push("witch");
                    }
                    if clearance >= 1.99 {
                        classes.push("skeleton");
                        if env.biome == Biome::SnowyPlains && open_sky {
                            classes.push("stray");
                        }
                    }
                    if clearance >= 2.9 {
                        classes.push("enderman");
                    }
                    if clearance >= 0.9 && !spider_blocked {
                        classes.push("spider");
                    }
                }
                // Slime chunk (y < 40, any light) OR Swamp Moon-Phase (Y=51..=69, bl<=7, moon_brightness>0):
                let wants_slime = clearance >= 2.04
                    && !spider_blocked
                    && ((pos.y < 40 && env.is_slime_chunk_at(pos, version))
                        || (env.biome == Biome::Swamp
                            && (51..=69).contains(&pos.y)
                            && bl <= 7
                            && env.moon_brightness() > 0.0));
                if wants_slime {
                    let slime_3x3x3_ok = (1..=2).all(|dy| {
                        (-1..=1).all(|dx| {
                            (-1..=1).all(|dz| {
                                is_non_spawn_blocking_space(blocks.get(&pos.add(dx, dy, dz)))
                            })
                        })
                    });
                    if slime_3x3x3_ok {
                        classes.push("slime");
                    }
                }
            }
        }
        Dimension::Nether => {
            if env.nether_fortress {
                if bl <= 11 && clearance >= 1.8 {
                    classes.push("blaze");
                }
                if bl <= 7 && clearance >= 2.4 {
                    classes.push("wither_skeleton");
                }
            }
            if bl <= 11 && clearance >= 1.95 {
                classes.push("zombified_piglin");
            }
            // Exact Mojang rule: Magma Cubes spawn in the Nether at ANY light level!
            if clearance >= 2.04 && !spider_blocked {
                classes.push("magma_cube");
            }
            if !magma && bl <= 7 {
                if clearance >= 1.95 {
                    classes.push("piglin");
                }
                if clearance >= 2.9 {
                    classes.push("enderman");
                }
                // Hoglin (Crimson Forest / Nether, 3x2x3 footprint)
                if clearance >= 1.4 && !spider_blocked
                    && matches!(below, Block::Custom { id, .. } if matches!(clean_id(id), "crimson_nylium" | "netherrack"))
                {
                    classes.push("hoglin");
                }
            }
            // Ghast (5x4x5 open Nether footprint, any light level!)
            if !magma && clearance >= 4.0 && !spider_blocked {
                let mut ghast_ok = true;
                'ghast: for dy in 0..4 {
                    for dx in -2..=2 {
                        for dz in -2..=2 {
                            if !is_non_spawn_blocking_space(blocks.get(&pos.add(dx, dy, dz))) {
                                ghast_ok = false;
                                break 'ghast;
                            }
                        }
                    }
                }
                if ghast_ok {
                    classes.push("ghast");
                }
            }
        }
        Dimension::End => {
            if !magma && bl <= max_bl && clearance >= 2.9 {
                classes.push("enderman");
            }
        }
    }

    // Exact Mojang Wither Rose spawn filter: ONLY Wither Skeletons can spawn inside a Wither Rose!
    if matches!(blocks.get(&pos), Some(Block::Custom { id, .. }) if clean_id(id) == "wither_rose") {
        classes.retain(|&c| c == "wither_skeleton");
    }

    (classes, clearance, !spider_blocked)
}

/// Detailed diagnostic record for a single spawnable voxel.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnCell {
    pub pos: Pos,
    pub block_light: u8,
    pub sky_light: u8,
    pub internal_sky_light: u8,
    pub spawn_classes: std::borrow::Cow<'static, [&'static str]>,
    pub clearance_h: f64,
    pub spider_allowed: bool,
    pub zone: SpawnSphereZone,
    pub is_leak: bool,
    pub heightmap_span: i32,
    pub suggested_fix: &'static str,
}

/// Relative Overworld biome weight fraction of Creepers among eligible classes at a cell.
fn creeper_weight_share(classes: &[&str]) -> f64 {
    let mut total = 0.0;
    let mut creeper = 0.0;
    for &c in classes {
        let w = match c {
            "creeper" => {
                creeper += 100.0;
                100.0
            }
            "zombie" => 100.0,
            "skeleton" => 100.0,
            "spider" => 100.0,
            "enderman" => 10.0,
            "witch" => 5.0,
            "slime" => 100.0,
            _ => 0.0,
        };
        total += w;
    }
    if total <= 0.0 {
        0.0
    } else {
        creeper / total
    }
}

// Fast zero-allocation bitmask & flat-grid encoding for inner-loop hill-climbing evaluators.
const MOB_CREEPER: u16 = 1 << 0;
const MOB_ZOMBIE: u16 = 1 << 1;
const MOB_WITCH: u16 = 1 << 2;
const MOB_SKELETON: u16 = 1 << 3;
const MOB_ENDERMAN: u16 = 1 << 4;
const MOB_SPIDER: u16 = 1 << 5;
const MOB_SLIME: u16 = 1 << 6;
const MOB_BLAZE: u16 = 1 << 7;
const MOB_WITHER_SKELETON: u16 = 1 << 8;
const MOB_ZOMBIFIED_PIGLIN: u16 = 1 << 9;
const MOB_MAGMA_CUBE: u16 = 1 << 10;
const MOB_PIGLIN: u16 = 1 << 11;
const MOB_GHAST: u16 = 1 << 12;
const MOB_HUSK: u16 = 1 << 13;
const MOB_STRAY: u16 = 1 << 14;
const MOB_PILLAGER: u16 = 1 << 15;

// Packed cell geometry flags (1 byte per padded LightGrid voxel):
// bits 0..1: overhead offset (0=clear, 1=0.0, 2=0.5 top_slab, 3=0.8125 ceiling_trapdoor)
// bit 2: blocks_spider_neighbor
// bit 3: is_non_spawn_blocking_space
// bit 4: is_spawnable_surface
// bit 5: is_magma_surface
const CF_OVERHEAD_MASK: u8 = 0b0000_0011;
const CF_SPIDER_BLOCK: u8 = 1 << 2;
const CF_NON_BLOCKING: u8 = 1 << 3;
const CF_SPAWN_SURF: u8 = 1 << 4;
const CF_MAGMA_SURF: u8 = 1 << 5;
const CF_WITHER_ROSE: u8 = 1 << 6;
const CF_AIR_DEFAULT: u8 = CF_NON_BLOCKING;

#[inline]
fn encode_cell_flags(blk: &Block) -> u8 {
    let mut f = 0u8;
    if is_non_spawn_blocking_space(Some(blk)) {
        f |= CF_NON_BLOCKING;
        if matches!(blk, Block::Custom { id, .. } if clean_id(id) == "wither_rose") {
            f |= CF_WITHER_ROSE;
        }
    } else {
        let oh = match overhead_bottom_offset(Some(blk)) {
            None => 0u8,
            Some(v) if (v - 0.8125).abs() < 1e-6 => 3u8,
            Some(v) if (v - 0.5).abs() < 1e-6 => 2u8,
            Some(_) => 1u8,
        };
        f |= oh;
    }
    if blocks_spider_neighbor(blk) {
        f |= CF_SPIDER_BLOCK;
    }
    if is_spawnable_surface(blk) {
        f |= CF_SPAWN_SURF;
        if is_magma_surface(blk) {
            f |= CF_MAGMA_SURF;
        }
    }
    f
}

/// Wave 19 Perf P1.3: Integer-16th vertical clearance LUT (exact `1/16 = 0.0625` in IEEE-754 f64, zero float branches!).
#[inline(always)]
fn clearance_16ths_at(flags: &[u8], idx0: usize, dy: usize, sy: usize, stride_y: usize) -> u8 {
    const OH16: [u8; 4] = [0, 0, 8, 13];
    if dy + 1 < sy {
        let c1 = flags[idx0 + stride_y] & CF_OVERHEAD_MASK;
        if c1 != 0 {
            return 16 + OH16[c1 as usize];
        }
        if dy + 2 < sy {
            let c2 = flags[idx0 + 2 * stride_y] & CF_OVERHEAD_MASK;
            if c2 != 0 {
                return 32 + OH16[c2 as usize];
            }
            if dy + 3 < sy {
                let c3 = flags[idx0 + 3 * stride_y] & CF_OVERHEAD_MASK;
                if c3 != 0 {
                    return 48 + OH16[c3 as usize];
                }
            }
        }
    }
    64
}

const PB_DAYLIGHT: u16 = 1 << 0;
const PB_CROPS: u16 = 1 << 1;
const PB_PLANTS: u16 = 1 << 2;
const PB_GRASS: u16 = 1 << 3;
const PB_ICE: u16 = 1 << 4;
const PB_LAVA: u16 = 1 << 5;
const PB_COPPER: u16 = 1 << 6;
const PB_BEACON: u16 = 1 << 7;
const PB_CONDUIT: u16 = 1 << 8;
const PB_ENCHANTING: u16 = 1 << 9;

/// Wave 20 Perf P0.1: Single-dispatch fused classifier returning `(op, emit, cf, presence_bits, occ_id)`.
/// Zero `BTreeMap::get` lookups on slabs (decoded directly from `MC_FLAG_CONDUCTIVE`/`MC_FLAG_STURDY_TOP`),
/// fixes `Material::TintedGlass` surface parity, and returns 1-byte `occ_id` directly!
#[inline]
fn classify_world_logic_block_ex(blk: &Block, water_opacity: u8) -> (u8, u8, u8, u16, u8) {
    match blk {
        Block::Solid { material } => match material {
            Material::MagmaBlock => (15, 3, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF | CF_MAGMA_SURF, 0, 0),
            Material::Bedrock | Material::TintedGlass => (15, 0, 1 | CF_SPIDER_BLOCK, 0, 0),
            Material::Ice => (1, 0, 1 | CF_SPIDER_BLOCK, PB_ICE, 0),
            Material::GrassBlock => (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, PB_GRASS, 0),
            Material::PackedIce | Material::BlueIce => (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, 0),
            Material::SoulSand => (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, 0),
            _ => (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, 0),
        },
        Block::Obsidian | Block::GlazedTerracotta | Block::Target { .. } => {
            (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, 0)
        }
        Block::TopSlab => (0, 0, 2 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, OCC_ID_TOP_SLAB),
        Block::Leaves { .. } => (1, 0, 1 | CF_SPIDER_BLOCK, 0, 0),
        Block::DaylightDetector { .. } => (0, 0, encode_cell_flags(blk), PB_DAYLIGHT, OCC_ID_BOTTOM_ONLY),
        Block::Fluid { kind: FluidKind::Water, .. } => (water_opacity, 0, 1 | CF_SPIDER_BLOCK, 0, 0),
        Block::Fluid { kind: FluidKind::Lava, .. } => (1, 15, 1 | CF_SPIDER_BLOCK, PB_LAVA, 0),
        Block::CopperBulb { .. }
        | Block::Container { kind: ContainerKind::CopperChest, .. } => {
            let pb = if unwaxed_copper_stage(blk).is_some() { PB_COPPER } else { 0 };
            (block_light_opacity(blk), block_light_emission(blk), encode_cell_flags(blk), pb, 0)
        }
        Block::Custom { id, props, flags }
            if (*flags & MC_FLAG_CONDUCTIVE) != 0
                && (*flags & MC_FLAG_TRANSPARENT) == 0
                && props.is_empty() =>
        {
            let clean = clean_id(id);
            let b0 = clean.as_bytes().first().copied().unwrap_or(0);
            if !matches!(b0, b'b' | b'c' | b'e' | b'f' | b'g' | b'i' | b'j' | b'l' | b'm' | b'o' | b'p' | b's' | b't' | b'v' | b'w') {
                return (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, 0);
            }
            if clean == "stone_bricks" || clean == "cobblestone" || clean == "deepslate_bricks" || clean == "polished_andesite" || clean == "netherrack" || clean == "stone" || clean == "dirt" {
                return (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, 0);
            }
            let op = if clean == "lava" { 1 } else { 15u8 };
            let mut pb = 0u16;
            let emit = match clean {
                "glowstone" | "sea_lantern" | "shroomlight" | "jack_o_lantern" | "beacon"
                | "ochre_froglight" | "verdant_froglight" | "pearlescent_froglight"
                | "lava" => {
                    if clean == "beacon" { pb |= PB_BEACON; }
                    else if clean == "lava" { pb |= PB_LAVA; }
                    15
                }
                "crying_obsidian" => 10,
                "magma_block" => 3,
                "brown_mushroom" => 1,
                "grass_block" => { pb |= PB_GRASS; 0 }
                _ => {
                    if clean.len() >= 12 && clean.contains("copper") && unwaxed_copper_stage(blk).is_some() {
                        pb |= PB_COPPER;
                    }
                    0
                }
            };
            let cf = match clean {
                "bedrock" | "barrier" | "spawner" | "trial_spawner" | "ice" | "frosted_ice" => {
                    if clean == "ice" { pb |= PB_ICE; }
                    1 | CF_SPIDER_BLOCK
                }
                "magma_block" => 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF | CF_MAGMA_SURF,
                _ => 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF,
            };
            (op, emit, cf, pb, 0)
        }
        Block::Custom { id, props, flags } => {
            let clean = clean_id(id);
            let last = clean.as_bytes().last().copied().unwrap_or(0);
            match last {
                b'r' if clean.ends_with("_trapdoor") => {
                    let open = (*flags & crate::types::MC_FLAG_COLLIDABLE) == 0;
                    let mut op = 0u8;
                    let mut is_bottom = false;
                    for (k, v) in props {
                        match k.as_bytes().first() {
                            Some(&b'w') if k == "waterlogged" && v == "true" => op = water_opacity.max(1),
                            Some(&b'h') if k == "half" && v == "bottom" => is_bottom = true,
                            _ => {}
                        }
                    }
                    let oh = if open || is_bottom { 1u8 } else { 3u8 };
                    return (op, 0, oh | CF_SPIDER_BLOCK, 0, 0);
                }
                b't' if clean == "carpet" || clean.ends_with("_carpet") => {
                    return (0, 0, 1 | CF_SPIDER_BLOCK, 0, 0);
                }
                b'b' if clean.ends_with("_slab") => {
                    let is_double = (*flags & crate::types::MC_FLAG_CONDUCTIVE) != 0;
                    if is_double {
                        return (15, 0, 1 | CF_SPIDER_BLOCK | CF_SPAWN_SURF, 0, 0);
                    }
                    let is_top = (*flags & crate::types::MC_FLAG_STURDY_TOP) != 0;
                    let oh = if is_top { 2u8 } else { 1u8 };
                    let surf = if is_top { CF_SPAWN_SURF } else { 0 };
                    let mut op = 0u8;
                    for (k, v) in props {
                        if k.as_bytes().first() == Some(&b'w') && k == "waterlogged" && v == "true" {
                            op = water_opacity.max(1);
                            break;
                        }
                    }
                    let oid = if is_top { OCC_ID_TOP_SLAB } else { OCC_ID_BOTTOM_SLAB };
                    return (op, 0, oh | CF_SPIDER_BLOCK | surf, 0, oid);
                }
                b's' if clean.ends_with("_leaves") => {
                    return (1, 0, 1 | CF_SPIDER_BLOCK, 0, 0);
                }
                b's' if clean == "tinted_glass" => {
                    return (15, 0, 1 | CF_SPIDER_BLOCK, 0, 0);
                }
                b's' if clean == "glass" || clean.ends_with("_stained_glass") => {
                    return (0, 0, 1 | CF_SPIDER_BLOCK, 0, 0);
                }
                _ => {}
            }
            let mut op = block_light_opacity(blk);
            if water_opacity > 1 && blk.is_water() && op < water_opacity {
                op = water_opacity;
            }
            let emit = block_light_emission(blk);
            let cf = encode_cell_flags(blk);
            let mut pb = 0u16;
            if !clean.ends_with("_bricks") {
                match clean {
                    "grass_block" => pb |= PB_GRASS,
                    "daylight_detector" => pb |= PB_DAYLIGHT,
                    "ice" => pb |= PB_ICE,
                    "lava" => pb |= PB_LAVA,
                    "beacon" => pb |= PB_BEACON,
                    "conduit" => pb |= PB_CONDUIT,
                    "enchanting_table" => pb |= PB_ENCHANTING,
                    "sugar_cane" | "bamboo" | "bamboo_sapling" | "cactus" => pb |= PB_PLANTS,
                    "wheat" | "carrots" | "potatoes" | "beetroots" | "melon_stem"
                    | "pumpkin_stem" | "attached_melon_stem" | "attached_pumpkin_stem"
                    | "torchflower_crop" | "pitcher_crop" | "nether_wart" | "cocoa" => pb |= PB_CROPS,
                    _ => {
                        if clean.contains("copper") && unwaxed_copper_stage(blk).is_some() {
                            pb |= PB_COPPER;
                        }
                    }
                }
            }
            let oid = if op < 15 { block_light_occlusion_id(blk) } else { 0 };
            (op, emit, cf, pb, oid)
        }
        _ => {
            let mut op = block_light_opacity(blk);
            if water_opacity > 1 && blk.is_water() && op < water_opacity {
                op = water_opacity;
            }
            let emit = block_light_emission(blk);
            let cf = encode_cell_flags(blk);
            let oid = if op < 15 { block_light_occlusion_id(blk) } else { 0 };
            (op, emit, cf, 0, oid)
        }
    }
}

/// Single-dispatch fused classifier for `evaluate_spawns_fast` returning `(op, emit, cf, occ_id)`.
#[inline]
fn classify_world_logic_block(blk: &Block, water_opacity: u8) -> (u8, u8, u8, u8) {
    let (op, emit, cf, _, oid) = classify_world_logic_block_ex(blk, water_opacity);
    (op, emit, cf, oid)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn spawn_mask_from_params(
    pos: Pos,
    magma: bool,
    clearance: f64,
    spider_blocked: bool,
    slime_3x3x3_ok: bool,
    bl: u8,
    sl: u8,
    open_sky: bool,
    max_bl: u8,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> u16 {
    let mut mask = 0u16;
    match env.dimension {
        Dimension::Overworld => {
            if !magma {
                if env.witch_hut {
                    if bl <= max_bl && sl <= 7 && clearance >= 1.95 {
                        mask |= MOB_WITCH;
                    }
                    return mask;
                }
                if env.pillager_outpost {
                    if bl <= max_bl && sl <= 7 && clearance >= 1.95 {
                        mask |= MOB_PILLAGER;
                    }
                    return mask;
                }
                if matches!(env.biome, Biome::MushroomFields | Biome::DeepDark) {
                    return 0;
                }
                if bl <= max_bl && sl <= 7 {
                    if clearance >= 1.7 {
                        mask |= MOB_CREEPER;
                    }
                    if clearance >= 1.95 {
                        mask |= MOB_ZOMBIE | MOB_WITCH;
                        if env.biome == Biome::Desert && open_sky {
                            mask |= MOB_HUSK;
                        }
                    }
                    if clearance >= 1.99 {
                        mask |= MOB_SKELETON;
                        if env.biome == Biome::SnowyPlains && open_sky {
                            mask |= MOB_STRAY;
                        }
                    }
                    if clearance >= 2.9 {
                        mask |= MOB_ENDERMAN;
                    }
                    if clearance >= 0.9 && !spider_blocked {
                        mask |= MOB_SPIDER;
                    }
                }
                if pos.y < 40 && clearance >= 2.04 && !spider_blocked && slime_3x3x3_ok && env.is_slime_chunk_at(pos, version) {
                    mask |= MOB_SLIME;
                }
                // Wave 20 Gap #6: Swamp Slime Moon-Phase spawning (`Y = 51..=69`, `bl <= 7`, `moon_brightness > 0.0`).
                if env.biome == Biome::Swamp
                    && (51..=69).contains(&pos.y)
                    && bl <= 7
                    && clearance >= 2.04
                    && !spider_blocked
                    && slime_3x3x3_ok
                    && env.moon_brightness() > 0.0
                {
                    mask |= MOB_SLIME;
                }
            }
        }
        Dimension::Nether => {
            if env.nether_fortress {
                if bl <= 11 && clearance >= 1.8 {
                    mask |= MOB_BLAZE;
                }
                if bl <= 7 && clearance >= 2.4 {
                    mask |= MOB_WITHER_SKELETON;
                }
            }
            if bl <= 11 && clearance >= 1.95 {
                mask |= MOB_ZOMBIFIED_PIGLIN;
            }
            // Magma Cubes spawn in the Nether regardless of light level!
            if clearance >= 2.04 && !spider_blocked {
                mask |= MOB_MAGMA_CUBE;
            }
            if !magma && bl <= 7 {
                if clearance >= 1.95 {
                    mask |= MOB_PIGLIN;
                }
                if clearance >= 2.9 {
                    mask |= MOB_ENDERMAN;
                }
            }
        }
        Dimension::End => {
            if !magma && bl <= max_bl && clearance >= 2.9 {
                mask |= MOB_ENDERMAN;
            }
        }
    }
    mask
}

#[inline]
fn creeper_weight_share_mask(mask: u16) -> f64 {
    if (mask & MOB_CREEPER) == 0 {
        return 0.0;
    }
    let mut total = 0.0;
    if (mask & MOB_CREEPER) != 0 {
        total += 100.0;
    }
    if (mask & MOB_ZOMBIE) != 0 {
        total += 100.0;
    }
    if (mask & MOB_SKELETON) != 0 {
        total += 100.0;
    }
    if (mask & MOB_SPIDER) != 0 {
        total += 100.0;
    }
    if (mask & MOB_ENDERMAN) != 0 {
        total += 10.0;
    }
    if (mask & MOB_WITCH) != 0 {
        total += 5.0;
    }
    if (mask & MOB_SLIME) != 0 {
        total += 100.0;
    }
    100.0 / total
}

struct FastSpawnStats {
    total_cells: usize,
    interior_cells: usize,
    leak_cells: usize,
    creeper_only_cells: usize,
    spider_allowed_cells: usize,
    interior_spawns_per_hour: f64,
    creeper_spawns_per_hour: f64,
    avg_interior_heightmap_span: f64,
    volume: u64,
    block_count: usize,
    proof_blocks_used: usize,
    light_sources_used: usize,
}

/// Zero-allocation, zero-BTreeMap-lookup flat-grid spawn & farm evaluator used by
/// `evaluate_spawn_proof` and `evaluate_mob_farm` for high-speed hill-climbing.
struct FastSpawnScratch {
    opacity: Vec<u8>,
    opacity_template: Vec<u8>,
    block_light: Vec<u8>,
    sky_light: Vec<u8>,
    grid_dims: (usize, usize, usize),
    bl_dims: (usize, usize, usize),
    sky_dims: (usize, usize, usize),
    heightmap: Vec<i32>,
    flags: Vec<u8>,
    buckets: [Vec<u32>; 16],
    col_sky: Vec<u8>,
    col_down: Vec<u8>,
    sky_15_layer: Vec<u8>,
    sky_15_dims: (usize, usize),
    touched_block_idx: Vec<u32>,
    touched_bl_idx: Vec<u32>,
    bl_full_dirty: bool,
    surfaces: Vec<(Pos, u32)>,
    surf_idx: Vec<u32>,
    surf_pos: Vec<Pos>,
    emitters: Vec<(Pos, u8)>,
    water_positions: Vec<Pos>,
    /// Packed `(pos, op, cf, occ_id)` — stays 16 bytes using the existing 1-byte struct padding!
    raw_blocks: Vec<(Pos, u8, u8, u8)>,
    /// Wave 20 Perf P0.1: 1-byte directional occlusion IDs (4× smaller than `Vec<u32>`).
    occ_id: Vec<u8>,
    partial_idx: Vec<u32>,
}

/// Zero the cells written to `occ_id`, keeping the buffer clean for the next build at any grid size.
#[inline]
fn clear_partial_ids(occ_id: &mut [u8], partial_idx: &mut Vec<u32>) {
    for i in partial_idx.drain(..) {
        occ_id[i as usize] = 0;
    }
}

impl Default for FastSpawnScratch {
    fn default() -> Self {
        Self {
            opacity: Vec::new(),
            opacity_template: Vec::new(),
            block_light: Vec::new(),
            sky_light: Vec::new(),
            grid_dims: (0, 0, 0),
            bl_dims: (0, 0, 0),
            sky_dims: (0, 0, 0),
            heightmap: Vec::new(),
            flags: Vec::new(),
            buckets: Default::default(),
            col_sky: Vec::new(),
            col_down: Vec::new(),
            sky_15_layer: Vec::new(),
            sky_15_dims: (0, 0),
            touched_block_idx: Vec::new(),
            touched_bl_idx: Vec::new(),
            bl_full_dirty: false,
            surfaces: Vec::new(),
            surf_idx: Vec::new(),
            surf_pos: Vec::new(),
            emitters: Vec::new(),
            water_positions: Vec::new(),
            raw_blocks: Vec::new(),
            occ_id: Vec::new(),
            partial_idx: Vec::new(),
        }
    }
}

thread_local! {
    static FAST_SPAWN_SCRATCH: std::cell::RefCell<FastSpawnScratch> =
        std::cell::RefCell::new(FastSpawnScratch::default());
}

fn evaluate_spawns_fast(
    blocks: &BTreeMap<Pos, Block>,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> FastSpawnStats {
    let water_opacity = version.rules().water_light_opacity;
    let has_sky_light = env.dimension.has_sky_light();
    let spawn_sky_darken = spawn_sky_darken_for_env(env);
    let max_bl = hostile_max_block_light(version);

    let mut bmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
    let mut bmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
    let mut block_count = 0usize;
    for (&p, blk) in blocks {
        if blk.is_air() {
            continue;
        }
        block_count += 1;
        bmin.x = bmin.x.min(p.x);
        bmin.y = bmin.y.min(p.y);
        bmin.z = bmin.z.min(p.z);
        bmax.x = bmax.x.max(p.x);
        bmax.y = bmax.y.max(p.y);
        bmax.z = bmax.z.max(p.z);
    }

    if block_count == 0 {
        return FastSpawnStats {
            total_cells: 0,
            interior_cells: 0,
            leak_cells: 0,
            creeper_only_cells: 0,
            spider_allowed_cells: 0,
            interior_spawns_per_hour: 0.0,
            creeper_spawns_per_hour: 0.0,
            avg_interior_heightmap_span: 0.0,
            volume: 0,
            block_count: 0,
            proof_blocks_used: 0,
            light_sources_used: 0,
        };
    }

    let floor_y = env.light_floor_y.unwrap_or(bmin.y);
    let pad_xz = if env.dimension == Dimension::Nether { 2 } else { 1 };
    let pad_y = if env.dimension == Dimension::Nether { 4 } else { 3 };
    let min = Pos::new(bmin.x - pad_xz, bmin.y.min(floor_y), bmin.z - pad_xz);
    let max = Pos::new(bmax.x + pad_xz, bmax.y + pad_y, bmax.z + pad_xz);
    let sx = (max.x - min.x + 1) as usize;
    let sy = (max.y - min.y + 1) as usize;
    let sz = (max.z - min.z + 1) as usize;
    let gx = sx + 2;
    let gy = sy + 2;
    let gz = sz + 2;
    let stride_z = gx;
    let stride_y = gx * gz;
    let total = gy * stride_y;
    let volume = ((bmax.x - bmin.x + 1) as u64)
        * ((bmax.y - bmin.y + 1) as u64)
        * ((bmax.z - bmin.z + 1) as u64);

    FAST_SPAWN_SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        let sc = &mut *sc;
        let use_sparse_clear = total > 8192 && blocks.len().saturating_mul(12) < total;
        if sc.grid_dims == (gx, gy, gz) && sc.opacity.len() == total && sc.flags.len() == total && sc.opacity_template.len() == total {
            if !sc.touched_block_idx.is_empty() {
                for &ti in &sc.touched_block_idx {
                    let u = ti as usize;
                    sc.opacity[u] = 0;
                    sc.flags[u] = CF_AIR_DEFAULT;
                }
                sc.touched_block_idx.clear();
            } else {
                sc.opacity.copy_from_slice(&sc.opacity_template);
                sc.flags.fill(CF_AIR_DEFAULT);
            }
        } else {
            sc.opacity_template.clear();
            sc.opacity_template.resize(total, 0);
            stamp_opacity_border(&mut sc.opacity_template, gx, gy, gz);
            sc.opacity.clear();
            sc.opacity.resize(total, 0);
            sc.opacity.copy_from_slice(&sc.opacity_template);
            sc.flags.clear();
            sc.flags.resize(total, CF_AIR_DEFAULT);
            sc.grid_dims = (gx, gy, gz);
            sc.touched_block_idx.clear();
        }
        if sc.bl_dims == (gx, gy, gz) && sc.block_light.len() == total && !sc.bl_full_dirty {
            for &ti in &sc.touched_bl_idx {
                sc.block_light[ti as usize] = 0;
            }
            sc.touched_bl_idx.clear();
        } else {
            sc.block_light.clear();
            sc.block_light.resize(total, 0);
            sc.bl_dims = (gx, gy, gz);
            sc.touched_bl_idx.clear();
            sc.bl_full_dirty = false;
        }
        if sc.sky_dims != (gx, gy, gz) {
            sc.sky_light.clear();
            sc.sky_light.resize(total, 0);
            sc.sky_dims = (gx, gy, gz);
        }
        if sc.heightmap.len() == sx * sz {
            sc.heightmap.fill(floor_y);
        } else {
            sc.heightmap.clear();
            sc.heightmap.resize(sx * sz, floor_y);
        }
        sc.surfaces.clear();
        sc.water_positions.clear();
        sc.partial_idx.clear();

        let mut proof_blocks_used = 0usize;
        let mut light_sources_used = 0usize;
        let mut bl_active_mask: u16 = 0;
        let want_ocean = env.ocean_monument && env.dimension == Dimension::Overworld;
        let mut top_non_air_ly: usize = 0;
        let mut pmin_ly: usize = usize::MAX;
        let mut pmax_ly: usize = 0;
        let mut pmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut pmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
        let mut emin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut emax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
        let mut max_emit: u8 = 0;

        for (&p, blk) in blocks {
            if blk.is_air() {
                continue;
            }
            let dx = (p.x - min.x) as usize;
            let dy = (p.y - min.y) as usize;
            let dz = (p.z - min.z) as usize;
            let ly = dy + 1;
            let idx = ly * stride_y + (dz + 1) * stride_z + (dx + 1);
            if ly > top_non_air_ly {
                top_non_air_ly = ly;
            }

            let (op, emit, cf, oid) = classify_world_logic_block(blk, water_opacity);
            if oid != 0 {
                if sc.occ_id.len() < total {
                    sc.occ_id.resize(total, 0);
                }
                sc.occ_id[idx] = oid;
                sc.partial_idx.push(idx as u32);
                pmin_ly = pmin_ly.min(ly);
                pmax_ly = pmax_ly.max(ly);
                pmin.x = pmin.x.min(p.x);
                pmin.y = pmin.y.min(p.y);
                pmin.z = pmin.z.min(p.z);
                pmax.x = pmax.x.max(p.x);
                pmax.y = pmax.y.max(p.y);
                pmax.z = pmax.z.max(p.z);
            }
            sc.opacity[idx] = op;
            sc.flags[idx] = cf;
            if use_sparse_clear {
                sc.touched_block_idx.push(idx as u32);
            }

            let col = dz * sx + dx;
            let top_y = p.y + 1;
            if top_y > sc.heightmap[col] {
                sc.heightmap[col] = top_y;
            }

            if emit > 0 {
                if sc.block_light[idx] == 0 {
                    sc.touched_bl_idx.push(idx as u32);
                }
                sc.block_light[idx] = emit;
                if emit > max_emit {
                    max_emit = emit;
                }
                emin.x = emin.x.min(p.x);
                emin.y = emin.y.min(p.y);
                emin.z = emin.z.min(p.z);
                emax.x = emax.x.max(p.x);
                emax.y = emax.y.max(p.y);
                emax.z = emax.z.max(p.z);
                if emit > 1 {
                    bl_active_mask |= 1u16 << emit;
                    sc.buckets[emit as usize].push(idx as u32);
                }
            }
            if emit >= 7 {
                light_sources_used += 1;
                proof_blocks_used += 1;
            } else if is_spawn_proofing_fixture(blk) {
                proof_blocks_used += 1;
            }

            if (cf & CF_SPAWN_SURF) != 0 {
                let packed = (idx as u32) | (if (cf & CF_MAGMA_SURF) != 0 { 1u32 << 31 } else { 0 });
                sc.surfaces.push((p, packed));
            }
            if want_ocean && blk.is_water() {
                sc.water_positions.push(p);
            }
        }

        let FastSpawnScratch {
            opacity,
            block_light,
            sky_light,
            heightmap,
            flags,
            buckets,
            col_sky,
            col_down,
            sky_15_layer,
            sky_15_dims,
            touched_bl_idx,
            surfaces,
            water_positions,
            occ_id,
            partial_idx,
            ..
        } = &mut *sc;
        let directional = !partial_idx.is_empty();
        let reach = max_emit.saturating_sub(1) as i32;
        let bl_directional = directional
            && bl_active_mask != 0
            && !(emax.x + reach < pmin.x
                || emin.x - reach > pmax.x
                || emax.y + reach < pmin.y
                || emin.y - reach > pmax.y
                || emax.z + reach < pmin.z
                || emin.z - reach > pmax.z);

        if bl_active_mask != 0 && bl_directional {
            run_light_bfs_padded_directional_inner::<true>(
                block_light,
                opacity,
                occ_id,
                buckets,
                gx,
                stride_y,
                bl_active_mask,
                Some(touched_bl_idx),
            );
        } else if bl_active_mask != 0 {
            run_light_bfs_padded_mask(
                block_light,
                opacity,
                buckets,
                gx,
                stride_y,
                bl_active_mask,
                Some(touched_bl_idx),
            );
        }

        if has_sky_light && directional {
            fill_sky_light_and_bfs_padded_directional(
                sky_light,
                opacity,
                occ_id,
                buckets,
                col_sky,
                col_down,
                sky_15_layer,
                sky_15_dims,
                min.y,
                env.light_floor_y,
                top_non_air_ly,
                pmin_ly,
                pmax_ly,
                sx,
                sy,
                sz,
            );
        } else if has_sky_light {
            fill_sky_light_and_bfs_padded(
                sky_light,
                opacity,
                buckets,
                col_sky,
                sky_15_layer,
                sky_15_dims,
                min.y,
                env.light_floor_y,
                top_non_air_ly,
                sx,
                sy,
                sz,
            );
        }
        if directional {
            clear_partial_ids(occ_id, partial_idx);
        }

        const BASE_FACTOR: f64 = (72_000.0 / 256.0) * 2.5;
        let mut total_cells = 0usize;
        let mut interior_cells = 0usize;
        let mut leak_cells = 0usize;
        let mut creeper_only_cells = 0usize;
        let mut spider_allowed_cells = 0usize;
        let mut hm_sum = 0i64;
        let mut raw_total = 0.0;
        let mut raw_creeper = 0.0;

        for &(surf_pos, packed_idx) in surfaces.iter() {
            let surf_idx = (packed_idx & 0x7FFF_FFFF) as usize;
            let magma = (packed_idx & 0x8000_0000) != 0;
            let pos = surf_pos.offset(Dir::Up);
            let dy = (pos.y - min.y) as usize;
            if dy >= sy {
                continue;
            }
            let idx0 = surf_idx + stride_y;
            if (flags[idx0] & CF_NON_BLOCKING) == 0 {
                continue;
            }

            let clearance = (clearance_16ths_at(flags, idx0, dy, sy, stride_y) as f64) * 0.0625;

            let spider_blocked = (flags[idx0 - 1]
                | flags[idx0 + 1]
                | flags[idx0 - stride_z]
                | flags[idx0 + stride_z]
                | flags[idx0 - stride_z - 1]
                | flags[idx0 - stride_z + 1]
                | flags[idx0 + stride_z - 1]
                | flags[idx0 + stride_z + 1])
                & CF_SPIDER_BLOCK
                != 0;

            let bl = block_light[idx0];
            let sl_raw = sky_light[idx0];
            let sl_spawn = sl_raw.saturating_sub(spawn_sky_darken);
            let slime_3x3x3_ok = if env.dimension == Dimension::Overworld
                && !magma
                && clearance >= 2.04
                && !spider_blocked
                && ((pos.y < 40 && (env.slime_chunk || env.world_seed.is_some()))
                    || (env.biome == Biome::Swamp && (51..=69).contains(&pos.y) && bl <= 7 && env.moon_brightness() > 0.0))
            {
                let mut ok = true;
                for sdy in 1..=2usize {
                    if dy + sdy >= sy {
                        continue;
                    }
                    let ybase = idx0 + sdy * stride_y;
                    let any_blk = (flags[ybase]
                        & flags[ybase - 1]
                        & flags[ybase + 1]
                        & flags[ybase - stride_z]
                        & flags[ybase + stride_z]
                        & flags[ybase - stride_z - 1]
                        & flags[ybase - stride_z + 1]
                        & flags[ybase + stride_z - 1]
                        & flags[ybase + stride_z + 1])
                        & CF_NON_BLOCKING
                        == 0;
                    if any_blk {
                        ok = false;
                        break;
                    }
                }
                ok
            } else {
                true
            };

            let mut mask = spawn_mask_from_params(
                pos,
                magma,
                clearance,
                spider_blocked,
                slime_3x3x3_ok,
                bl,
                sl_spawn,
                sl_raw == 15,
                max_bl,
                version,
                env,
            );
            if env.dimension == Dimension::Nether && !magma && clearance >= 4.0 && !spider_blocked {
                let dx_p = (pos.x - min.x) as usize;
                let dz_p = (pos.z - min.z) as usize;
                if dx_p >= 2 && dx_p + 2 < sx && dz_p >= 2 && dz_p + 2 < sz && dy + 3 < sy {
                    let mut ghast_ok = true;
                    'ghast_f: for gdy in 0..4usize {
                        let gy_base = idx0 + gdy * stride_y;
                        for gdz in -2isize..=2 {
                            let gz_base = (gy_base as isize + gdz * (stride_z as isize)) as usize;
                            for gdx in -2isize..=2 {
                                if (flags[(gz_base as isize + gdx) as usize] & CF_NON_BLOCKING) == 0 {
                                    ghast_ok = false;
                                    break 'ghast_f;
                                }
                            }
                        }
                    }
                    if ghast_ok {
                        mask |= MOB_GHAST;
                    }
                }
            }
            if (flags[idx0] & CF_WITHER_ROSE) != 0 {
                mask &= MOB_WITHER_SKELETON;
            }
            if mask == 0 {
                continue;
            }

            total_cells += 1;
            let col = ((pos.z - min.z) as usize) * sx + ((pos.x - min.x) as usize);
            let hm_y = heightmap[col];
            let heightmap_span = (hm_y - floor_y + 1).max(1);

            let on_top_surface = pos.y >= hm_y;
            let on_outer_edge =
                pos.x == bmin.x || pos.x == bmax.x || pos.z == bmin.z || pos.z == bmax.z;
            let is_leak = on_top_surface || (on_outer_edge && sl_raw >= 12);

            if is_leak {
                leak_cells += 1;
            } else {
                interior_cells += 1;
                hm_sum += heightmap_span as i64;
                if mask == MOB_CREEPER {
                    creeper_only_cells += 1;
                }
                if !spider_blocked {
                    spider_allowed_cells += 1;
                }
                let zf = spawn_sphere_zone(pos, env.player_pos).rate_factor();
                if zf > 0.0 {
                    let cell_rate = BASE_FACTOR * zf / (heightmap_span as f64);
                    raw_total += cell_rate;
                    raw_creeper += cell_rate * creeper_weight_share_mask(mask);
                }
            }
        }

        if want_ocean {
            for &wpos in water_positions.iter() {
                if !blocks.get(&wpos.offset(Dir::Up)).map(|b| b.is_water()).unwrap_or(false) {
                    continue;
                }
                let zf = spawn_sphere_zone(wpos, env.player_pos).rate_factor();
                if zf <= 0.0 {
                    continue;
                }
                let open_sky = ((wpos.y + 1)..=max.y).all(|yy| {
                    blocks
                        .get(&Pos::new(wpos.x, yy, wpos.z))
                        .map(|b| b.is_air() || b.is_water())
                        .unwrap_or(true)
                });
                let sky_mult = if open_sky { 0.05 } else { 1.0 };
                let col = ((wpos.z - min.z) as usize) * sx + ((wpos.x - min.x) as usize);
                let hm_y = heightmap[col];
                let heightmap_span = (hm_y - floor_y + 1).max(1);
                total_cells += 1;
                interior_cells += 1;
                hm_sum += heightmap_span as i64;
                raw_total += BASE_FACTOR * zf * sky_mult / (heightmap_span as f64);
            }
        }

        let avg_interior_heightmap_span = if interior_cells == 0 {
            0.0
        } else {
            hm_sum as f64 / interior_cells as f64
        };

        FastSpawnStats {
            total_cells,
            interior_cells,
            leak_cells,
            creeper_only_cells,
            spider_allowed_cells,
            interior_spawns_per_hour: apply_mobcap_saturation(raw_total),
            creeper_spawns_per_hour: apply_mobcap_saturation(raw_creeper),
            avg_interior_heightmap_span,
            volume,
            block_count,
            proof_blocks_used,
            light_sources_used,
        }
    })
}

/// Apply strictly monotonic asymptotic mob-cap saturation (`C * raw / (C + raw)`).
/// Always strictly increasing with `raw` so lowering roofs or adding platforms strictly improves rates.
#[inline]
fn apply_mobcap_saturation(raw_spawns_per_hour: f64) -> f64 {
    if raw_spawns_per_hour <= 0.0 {
        return 0.0;
    }
    const MOBCAP_CEILING_PER_HOUR: f64 = 63_000.0; // ~70 mob cap / ~4.0s kill cycle
    (MOBCAP_CEILING_PER_HOUR * raw_spawns_per_hour) / (MOBCAP_CEILING_PER_HOUR + raw_spawns_per_hour)
}

/// Scan all spawnable voxels in `blocks`, classifying interior vs roof/exterior leaks.
pub fn scan_spawn_cells(
    blocks: &BTreeMap<Pos, Block>,
    light: &LightGrid,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> Vec<SpawnCell> {
    let mut bmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
    let mut bmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
    for (&p, blk) in blocks {
        if blk.is_air() {
            continue;
        }
        bmin.x = bmin.x.min(p.x);
        bmin.y = bmin.y.min(p.y);
        bmin.z = bmin.z.min(p.z);
        bmax.x = bmax.x.max(p.x);
        bmax.y = bmax.y.max(p.y);
        bmax.z = bmax.z.max(p.z);
    }

    let mut out = Vec::new();
    for (&surf_pos, blk) in blocks {
        if !is_spawnable_surface(blk) {
            continue;
        }
        let pos = surf_pos.offset(Dir::Up);
        let (classes, clearance_h, spider_allowed) =
            spawn_classes_at(blocks, pos, light, version, env);
        if classes.is_empty() {
            continue;
        }

        let bl = light.block_light_at(pos);
        let sl = light.sky_light_at(pos);
        let isl = light.internal_sky_light_at(pos);
        let zone = spawn_sphere_zone(pos, env.player_pos);
        let hm_y = light.heightmap_y(pos.x, pos.z);
        let heightmap_span = (hm_y - light.floor_y + 1).max(1);

        let on_top_surface = pos.y >= hm_y;
        let on_outer_edge =
            pos.x == bmin.x || pos.x == bmax.x || pos.z == bmin.z || pos.z == bmax.z;
        let is_leak = on_top_surface || (on_outer_edge && sl >= 12);

        let suggested_fix = if is_leak && sl >= 12 {
            "Place bottom_slab, carpet, button, or torch on exposed roof/surface"
        } else if classes.iter().any(|&c| c == "slime") {
            "Replace floor with non-spawnable block (bottom_slab, glass, or leaves) to block slimes"
        } else if hostile_max_block_light(version) == 0 && bl == 0 {
            "Add light source within 14 blocks (block_light >= 1 blocks 1.18+ spawns) or place carpet/bottom_slab"
        } else {
            "Raise block_light >= 8 (or >= 12 for Blazes/Piglins) or place carpet/bottom_slab"
        };

        out.push(SpawnCell {
            pos,
            block_light: bl,
            sky_light: sl,
            internal_sky_light: isl,
            spawn_classes: std::borrow::Cow::Owned(classes),
            clearance_h,
            spider_allowed,
            zone,
            is_leak,
            heightmap_span,
            suggested_fix,
        });
    }
    if env.ocean_monument && env.dimension == Dimension::Overworld {
        for (&wpos, blk) in blocks {
            if !blk.is_water() || !blocks.get(&wpos.offset(Dir::Up)).map(|b| b.is_water()).unwrap_or(false) {
                continue;
            }
            let sl = light.sky_light_at(wpos);
            let open_sky = ((wpos.y + 1)..=light.max.y).all(|yy| {
                blocks
                    .get(&Pos::new(wpos.x, yy, wpos.z))
                    .map(|b| b.is_air() || b.is_water())
                    .unwrap_or(true)
            });
            let hm_y = light.heightmap_y(wpos.x, wpos.z);
            let heightmap_span = (hm_y - light.floor_y + 1).max(1);
            out.push(SpawnCell {
                pos: wpos,
                block_light: light.block_light_at(wpos),
                sky_light: sl,
                internal_sky_light: light.internal_sky_light_at(wpos),
                spawn_classes: std::borrow::Cow::Borrowed(&["guardian"]),
                clearance_h: 2.0,
                spider_allowed: false,
                zone: spawn_sphere_zone(wpos, env.player_pos),
                is_leak: false,
                heightmap_span,
                suggested_fix: if open_sky {
                    "Add solid roof above monument water to avoid 95% sky-access Guardian spawn failure"
                } else {
                    ""
                },
            });
        }
    }
    out
}

/// Analytical Mojang heightmap (`LC`) spawns-per-hour estimator over a slice of `SpawnCell`s.
/// Returns `(total_spawns_per_hour, creeper_spawns_per_hour)`.
pub fn estimate_spawns_per_hour(cells: &[SpawnCell], interior_only: bool) -> (f64, f64) {
    // 72,000 GT/hr * (1 / 256 chunk columns) * 2.5 avg pack mobs * (1 / lc_span) * zone_factor
    const BASE_FACTOR: f64 = (72_000.0 / 256.0) * 2.5;
    let mut raw_total = 0.0;
    let mut raw_creeper = 0.0;

    for c in cells {
        if interior_only && c.is_leak {
            continue;
        }
        let zf = c.zone.rate_factor();
        if zf <= 0.0 {
            continue;
        }
        let open_guardian = c.spawn_classes.len() == 1
            && c.spawn_classes[0] == "guardian"
            && !c.suggested_fix.is_empty();
        let sky_mult = if open_guardian { 0.05 } else { 1.0 };
        let cell_rate = BASE_FACTOR * zf * sky_mult / (c.heightmap_span.max(1) as f64);
        raw_total += cell_rate;
        raw_creeper += cell_rate * creeper_weight_share(&c.spawn_classes);
    }

    (
        apply_mobcap_saturation(raw_total),
        apply_mobcap_saturation(raw_creeper),
    )
}

// ============================================================================
// 4. CROPS, PLANTS, GRASS SPREAD, ICE MELT, UNDEAD BURN, FLUID GENS, COPPER
// ============================================================================

#[inline]
fn is_farmland(block: &Block) -> bool {
    matches!(block, Block::Custom { id, .. } if clean_id(id) == "farmland")
}

#[inline]
fn is_water_source_or_waterlogged(block: &Block) -> bool {
    if block.is_water() {
        return true;
    }
    match block {
        Block::Custom { id, props, .. } => {
            let clean = clean_id(id);
            clean == "water"
                || clean == "bubble_column"
                || prop_is_true(props, "waterlogged", false)
        }
        _ => false,
    }
}

/// Exact Mojang farmland hydration check: water within `dx in -4..=4, dy in 0..=1, dz in -4..=4`
/// (or explicit `moisture > 0` blockstate property on the farmland block).
pub fn is_farmland_hydrated(blocks: &BTreeMap<Pos, Block>, farmland_pos: Pos) -> bool {
    if let Some(Block::Custom { props, .. }) = blocks.get(&farmland_pos) {
        if let Some(m) = props.get("moisture").and_then(|s| s.parse::<u8>().ok()) {
            if m > 0 {
                return true;
            }
        }
    }
    for dy in 0..=1 {
        for dx in -4..=4 {
            for dz in -4..=4 {
                if let Some(b) = blocks.get(&farmland_pos.add(dx, dy, dz)) {
                    if is_water_source_or_waterlogged(b) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn crop_kind_id(block: &Block) -> Option<&str> {
    if let Block::Custom { id, .. } = block {
        let clean = clean_id(id);
        if matches!(
            clean,
            "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "melon_stem"
                | "pumpkin_stem"
                | "torchflower_crop"
                | "pitcher_crop"
        ) {
            return Some(clean);
        }
    }
    None
}

/// Exact Mojang `CropBlock.getGrowthSpeed` diagnostic report for a single crop block.
#[derive(Debug, Clone, PartialEq)]
pub struct CropCheck {
    pub pos: Pos,
    pub crop: String,
    pub on_farmland: bool,
    pub hydrated: bool,
    pub light_level: u8,
    pub can_grow: bool,
    /// True if same-crop neighbors on both N/S & E/W or diagonally halve the growth speed!
    pub row_penalty_applied: bool,
    /// Raw Mojang `CropBlock.getGrowthSpeed` points (up to `10.0` for alternating hydrated rows,
    /// `5.0` for solid hydrated monoculture, `0.0` if missing farmland or too dark).
    pub growth_speed: f64,
    /// Exact per-random-tick stage advance probability `1.0 / (floor(25.0 / growth_speed) + 1.0)`.
    pub growth_chance_per_rtick: f64,
    pub note: String,
}

/// Evaluate exact Mojang `CropBlock.getGrowthSpeed` at `pos` (farmland hydration, 3×3 farmland
/// bonus, alternating-row 2× bonus vs solid/diagonal halving penalty, and `light >= 9`).
pub fn crop_growth_speed(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    light: &LightGrid,
) -> CropCheck {
    let crop_name = blocks
        .get(&pos)
        .and_then(crop_kind_id)
        .unwrap_or("unknown_crop");
    let light_level = light.effective_light_at(pos);
    let below = pos.offset(Dir::Down);
    let on_farmland = blocks.get(&below).map(is_farmland).unwrap_or(false);

    if !on_farmland {
        return CropCheck {
            pos,
            crop: crop_name.to_string(),
            on_farmland: false,
            hydrated: false,
            light_level,
            can_grow: false,
            row_penalty_applied: false,
            growth_speed: 0.0,
            growth_chance_per_rtick: 0.0,
            note: "Crop requires farmland directly underneath".to_string(),
        };
    }

    let center_hydrated = is_farmland_hydrated(blocks, below);
    let mut f = 1.0_f64;

    for dx in -1..=1 {
        for dz in -1..=1 {
            let np = below.add(dx, 0, dz);
            let mut g = 0.0_f64;
            if blocks.get(&np).map(is_farmland).unwrap_or(false) {
                g = if is_farmland_hydrated(blocks, np) {
                    3.0
                } else {
                    1.0
                };
            }
            if dx != 0 || dz != 0 {
                g /= 4.0;
            }
            f += g;
        }
    }

    let same_at = |dx: i32, dz: i32| -> bool {
        blocks
            .get(&pos.add(dx, 0, dz))
            .and_then(crop_kind_id)
            .map(|k| k == crop_name)
            .unwrap_or(false)
    };

    let same_ew = same_at(-1, 0) || same_at(1, 0);
    let same_ns = same_at(0, -1) || same_at(0, 1);
    let same_diag = same_at(-1, -1) || same_at(1, -1) || same_at(1, 1) || same_at(-1, 1);
    let row_penalty_applied = (same_ew && same_ns) || same_diag;
    if row_penalty_applied {
        f /= 2.0;
    }

    let can_grow = light_level >= 9;
    let effective_speed = if can_grow { f } else { 0.0 };
    let chance = if can_grow && effective_speed > 0.0 {
        1.0 / ((25.0 / effective_speed).floor() + 1.0)
    } else {
        0.0
    };

    let note = if !can_grow {
        format!("Too dark (light {} < 9 required for crop growth)", light_level)
    } else if !center_hydrated {
        "Dry farmland: add water within 4 horizontal blocks for 3x moisture bonus".to_string()
    } else if row_penalty_applied {
        "Solid/diagonal same-crop planting halves speed: plant in alternating rows for 2x rate"
            .to_string()
    } else {
        "Optimal hydrated crop configuration".to_string()
    };

    CropCheck {
        pos,
        crop: crop_name.to_string(),
        on_farmland: true,
        hydrated: center_hydrated,
        light_level,
        can_grow,
        row_penalty_applied,
        growth_speed: effective_speed,
        growth_chance_per_rtick: chance,
        note,
    }
}

/// Diagnostic record for Sugar Cane, Bamboo, and Cactus placement / harvesting mechanics.
#[derive(Debug, Clone, PartialEq)]
pub struct PlantCheck {
    pub pos: Pos,
    pub plant: String,
    pub valid_placement: bool,
    pub can_grow: bool,
    pub auto_harvester_detected: bool,
    pub note: String,
}

fn is_soil_for_sugarcane(block: &Block) -> bool {
    match block {
        Block::Solid {
            material: Material::Dirt | Material::GrassBlock,
        } => true,
        Block::Falling {
            kind: GravityKind::Sand | GravityKind::RedSand,
        } => true,
        Block::Custom { id, .. } => matches!(
            clean_id(id),
            "dirt"
                | "grass_block"
                | "coarse_dirt"
                | "rooted_dirt"
                | "podzol"
                | "mycelium"
                | "mud"
                | "moss_block"
                | "sand"
                | "red_sand"
                | "suspicious_sand"
        ),
        _ => false,
    }
}

fn is_sand(block: &Block) -> bool {
    matches!(
        block,
        Block::Falling {
            kind: GravityKind::Sand | GravityKind::RedSand
        }
    ) || matches!(block, Block::Custom { id, .. } if matches!(clean_id(id), "sand" | "red_sand"))
}

/// Analyze Sugar Cane (water adjacency), Bamboo (light >= 9 & height), and Cactus (horizontal
/// collision check + fence/solid auto-harvester detection).
pub fn analyze_plants(blocks: &BTreeMap<Pos, Block>, light: &LightGrid) -> Vec<PlantCheck> {
    let mut results = Vec::new();

    for (&pos, blk) in blocks {
        let Block::Custom { id, .. } = blk else {
            continue;
        };
        let clean = clean_id(id);
        match clean {
            "sugar_cane" => {
                // Only emit once per column (at base)
                if matches!(blocks.get(&pos.offset(Dir::Down)), Some(Block::Custom { id: bid, .. }) if clean_id(bid) == "sugar_cane")
                {
                    continue;
                }
                let below = pos.offset(Dir::Down);
                let soil_ok = blocks.get(&below).map(is_soil_for_sugarcane).unwrap_or(false);
                let has_water = Dir::HORIZONTAL.iter().any(|&d| {
                    blocks
                        .get(&below.offset(d))
                        .map(|b| {
                            is_water_source_or_waterlogged(b)
                                || matches!(b, Block::Custom { id: wid, .. } if clean_id(wid) == "frosted_ice")
                        })
                        .unwrap_or(false)
                });
                let mut height = 1;
                while matches!(blocks.get(&pos.add(0, height, 0)), Some(Block::Custom { id: uid, .. }) if clean_id(uid) == "sugar_cane")
                {
                    height += 1;
                }
                let air_above = blocks
                    .get(&pos.add(0, height, 0))
                    .map(|b| b.is_air())
                    .unwrap_or(true);
                let valid = soil_ok && has_water;
                let can_grow = valid && height < 3 && air_above;
                let note = if !soil_ok {
                    "Sugar cane requires dirt, grass, sand, or mud underneath".to_string()
                } else if !has_water {
                    "Sugar cane requires horizontally adjacent water next to its base soil"
                        .to_string()
                } else if height >= 3 {
                    "Sugar cane reached natural max height (3)".to_string()
                } else if !air_above {
                    "Growth blocked by overhead block".to_string()
                } else {
                    "Valid hydrated sugar cane (can grow)".to_string()
                };
                results.push(PlantCheck {
                    pos,
                    plant: "sugar_cane".to_string(),
                    valid_placement: valid,
                    can_grow,
                    auto_harvester_detected: false,
                    note,
                });
            }
            "bamboo" | "bamboo_sapling" => {
                if matches!(blocks.get(&pos.offset(Dir::Down)), Some(Block::Custom { id: bid, .. }) if matches!(clean_id(bid), "bamboo" | "bamboo_sapling"))
                {
                    continue;
                }
                let below = pos.offset(Dir::Down);
                let soil_ok = blocks
                    .get(&below)
                    .map(|b| {
                        is_soil_for_sugarcane(b)
                            || matches!(
                                b,
                                Block::Falling {
                                    kind: GravityKind::Gravel
                                }
                            )
                    })
                    .unwrap_or(false);
                let mut height = 1;
                while matches!(blocks.get(&pos.add(0, height, 0)), Some(Block::Custom { id: uid, .. }) if clean_id(uid) == "bamboo")
                {
                    height += 1;
                }
                let tip_above = pos.add(0, height, 0);
                let air_above = blocks.get(&tip_above).map(|b| b.is_air()).unwrap_or(true);
                let light_lvl = light.effective_light_at(tip_above);
                let can_grow = soil_ok && air_above && height < 16 && light_lvl >= 9;
                let note = if !soil_ok {
                    "Bamboo requires dirt, grass, sand, gravel, or mud underneath".to_string()
                } else if light_lvl < 9 {
                    format!("Bamboo needs effective light >= 9 above tip (got {})", light_lvl)
                } else if !air_above {
                    "Bamboo growth blocked overhead".to_string()
                } else {
                    format!("Valid bamboo column (height {}, light {})", height, light_lvl)
                };
                results.push(PlantCheck {
                    pos,
                    plant: "bamboo".to_string(),
                    valid_placement: soil_ok,
                    can_grow,
                    auto_harvester_detected: false,
                    note,
                });
            }
            "cactus" => {
                if matches!(blocks.get(&pos.offset(Dir::Down)), Some(Block::Custom { id: bid, .. }) if clean_id(bid) == "cactus")
                {
                    continue;
                }
                let soil_ok = blocks
                    .get(&pos.offset(Dir::Down))
                    .map(is_sand)
                    .unwrap_or(false);
                let has_cactus_breaking_neighbor = |p: Pos| -> bool {
                    Dir::HORIZONTAL.iter().any(|&d| {
                        blocks
                            .get(&p.offset(d))
                            .map(|b| {
                                b.is_collidable()
                                    || matches!(
                                        b,
                                        Block::Fluid {
                                            kind: FluidKind::Lava,
                                            ..
                                        }
                                    )
                            })
                            .unwrap_or(false)
                    })
                };
                let base_blocked = has_cactus_breaking_neighbor(pos);
                let mut height = 1;
                let mut upper_blocked = false;
                while matches!(blocks.get(&pos.add(0, height, 0)), Some(Block::Custom { id: uid, .. }) if clean_id(uid) == "cactus")
                {
                    if has_cactus_breaking_neighbor(pos.add(0, height, 0)) {
                        upper_blocked = true;
                    }
                    height += 1;
                }
                let growth_pos = pos.add(0, height, 0);
                let air_above = blocks.get(&growth_pos).map(|b| b.is_air()).unwrap_or(true);
                let harvester_post =
                    soil_ok && !base_blocked && height < 3 && air_above && has_cactus_breaking_neighbor(growth_pos);
                let valid = soil_ok && !base_blocked && !upper_blocked;
                let can_grow = valid && height < 3 && air_above;
                let note = if !soil_ok {
                    "Cactus requires sand or red_sand underneath".to_string()
                } else if base_blocked || upper_blocked {
                    "Cactus immediately breaks due to adjacent horizontal solid/lava block"
                        .to_string()
                } else if harvester_post {
                    "Auto-break cactus harvester detected (horizontal post at growth level!)"
                        .to_string()
                } else if height >= 3 {
                    "Cactus reached natural max height (3)".to_string()
                } else {
                    "Valid cactus (can grow)".to_string()
                };
                results.push(PlantCheck {
                    pos,
                    plant: "cactus".to_string(),
                    valid_placement: valid,
                    can_grow,
                    auto_harvester_detected: harvester_post,
                    note,
                });
            }
            _ => {}
        }
    }

    results
}

/// Summary of Grass Block -> Dirt spread opportunities (`3×5×3` box: source light >= 9, target >= 4)
/// and dying grass blocks covered by opaque blocks or water.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GrassSpreadSummary {
    pub active_grass_sources: usize,
    pub reachable_dirt_targets: usize,
    pub dying_grass_positions: Vec<Pos>,
}

/// Exact Mojang `SpreadingSnowyDirtBlock` grass spread analyzer.
pub fn analyze_grass_spread(
    blocks: &BTreeMap<Pos, Block>,
    light: &LightGrid,
) -> GrassSpreadSummary {
    let mut active_sources = 0usize;
    let mut dying = Vec::new();
    let mut reachable_dirt = BTreeMap::<Pos, ()>::new();

    for (&pos, blk) in blocks {
        if !blk.is_grass_block() {
            continue;
        }
        let above_pos = pos.offset(Dir::Up);
        let above_blk = blocks.get(&above_pos);
        let suffocated = above_blk.map(block_suffocates_grass).unwrap_or(false);
        if suffocated {
            dying.push(pos);
            continue;
        }
        if light.effective_light_at(above_pos) < 9 {
            continue;
        }
        active_sources += 1;

        // Exact Mojang 3x5x3 box: dx in -1..=1, dy in -3..=1, dz in -1..=1
        for dx in -1..=1 {
            for dy in -3..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let tp = pos.add(dx, dy, dz);
                    if let Some(tb) = blocks.get(&tp) {
                        if !tb.is_dirt() {
                            continue;
                        }
                        let t_above = tp.offset(Dir::Up);
                        let t_blocked = blocks
                            .get(&t_above)
                            .map(|b| block_suffocates_grass(b) || b.is_fluid())
                            .unwrap_or(false);
                        if !t_blocked && light.effective_light_at(t_above) >= 4 {
                            reachable_dirt.insert(tp, ());
                        }
                    }
                }
            }
        }
    }

    GrassSpreadSummary {
        active_grass_sources: active_sources,
        reachable_dirt_targets: reachable_dirt.len(),
        dying_grass_positions: dying,
    }
}

/// Ice block at risk of melting due to `block_light >= 11` (note: Packed/Blue Ice never melt).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IceMeltRisk {
    pub pos: Pos,
    pub block_light: u8,
}

/// Detect all regular `Ice` blocks that will melt under Mojang's `block_light >= 11` rule.
pub fn analyze_ice_melt(blocks: &BTreeMap<Pos, Block>, light: &LightGrid) -> Vec<IceMeltRisk> {
    let mut risks = Vec::new();
    for (&pos, blk) in blocks {
        let is_meltable_ice = matches!(
            blk,
            Block::Solid {
                material: Material::Ice
            }
        ) || matches!(blk, Block::Custom { id, .. } if clean_id(id) == "ice");
        if !is_meltable_ice {
            continue;
        }
        let bl = light.block_light_at(pos);
        if bl >= 11 {
            risks.push(IceMeltRisk {
                pos,
                block_light: bl,
            });
        }
    }
    risks
}

/// Exact Mojang `Mob.isSunBurnTick()` check for an undead mob standing at `pos`.
///
/// Burns iff:
/// - `Overworld`, `Weather::Clear` (not rain/thunder), daytime (`sky_darken < 4`)
/// - Direct unobstructed sky access (`sky_light == 15`, matching `LevelReader.canSeeSky`)
/// - Not submerged in water
pub fn undead_burns_in_sunlight(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    light: &LightGrid,
    env: &WorldEnvironment,
) -> bool {
    if !env.dimension.has_sky_light() || env.weather != Weather::Clear {
        return false;
    }
    if sky_darken_for_time(env) >= 4 {
        return false;
    }
    // Exact Mojang `LevelReader.canSeeSky(pos)`: direct unobstructed sky light 15
    if light.sky_light_at(pos) < 15 {
        return false;
    }
    // In water prevents burning
    if blocks.get(&pos).map(|b| b.is_water()).unwrap_or(false)
        || blocks
            .get(&pos.offset(Dir::Up))
            .map(|b| b.is_water())
            .unwrap_or(false)
    {
        return false;
    }
    true
}

/// Diagnostic record for an undead mob entity's sunlight burn status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndeadBurnCheck {
    pub entity_id: u32,
    pub mob: String,
    pub pos: Pos,
    pub burns: bool,
}

/// Fluid interaction generator product kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FluidGeneratorKind {
    Cobblestone,
    Stone,
    Obsidian,
    Basalt,
}

impl FluidGeneratorKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            FluidGeneratorKind::Cobblestone => "cobblestone",
            FluidGeneratorKind::Stone => "stone",
            FluidGeneratorKind::Obsidian => "obsidian",
            FluidGeneratorKind::Basalt => "basalt",
        }
    }
}

/// Detected fluid interaction voxel (Cobblestone, Stone, Obsidian, or Basalt generator).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidGeneratorCheck {
    pub pos: Pos,
    pub product: FluidGeneratorKind,
    pub consumes_lava_source: bool,
    pub note: String,
}

fn lava_level(block: &Block) -> Option<u8> {
    match block {
        Block::Fluid {
            kind: FluidKind::Lava,
            level,
        } => Some(*level),
        Block::Custom { id, props, .. } if clean_id(id) == "lava" => Some(
            props
                .get("level")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0),
        ),
        _ => None,
    }
}

fn is_blue_ice(block: &Block) -> bool {
    matches!(
        block,
        Block::Solid {
            material: Material::BlueIce
        }
    ) || matches!(block, Block::Custom { id, .. } if clean_id(id) == "blue_ice")
}

fn is_soul_soil(block: &Block) -> bool {
    matches!(block, Block::Custom { id, .. } if clean_id(id) == "soul_soil")
}

/// Detect all Cobblestone, Stone, Obsidian, and Basalt fluid-interaction generator voxels.
pub fn detect_fluid_generators(
    blocks: &BTreeMap<Pos, Block>,
    env: &WorldEnvironment,
) -> Vec<FluidGeneratorCheck> {
    let mut candidates = BTreeMap::<Pos, ()>::new();
    let max_lava_spread: u8 = if env.dimension == Dimension::Nether { 7 } else { 3 };

    // Collect every lava block and its immediate neighbors as candidate reaction voxels
    for (&p, blk) in blocks {
        if lava_level(blk).is_some() {
            candidates.insert(p, ());
            for d in Dir::ALL {
                candidates.insert(p.offset(d), ());
            }
        }
    }

    let mut out = Vec::new();

    for p in candidates.keys().copied() {
        let cur = blocks.get(&p);
        let below_soul_soil = blocks
            .get(&p.offset(Dir::Down))
            .map(is_soul_soil)
            .unwrap_or(false);
        let adj_blue_ice = Dir::HORIZONTAL
            .iter()
            .any(|&d| blocks.get(&p.offset(d)).map(is_blue_ice).unwrap_or(false));
        let above_water = blocks
            .get(&p.offset(Dir::Up))
            .map(is_water_source_or_waterlogged)
            .unwrap_or(false);
        let horiz_water = Dir::HORIZONTAL.iter().any(|&d| {
            blocks
                .get(&p.offset(d))
                .map(is_water_source_or_waterlogged)
                .unwrap_or(false)
        });
        let above_lava = blocks
            .get(&p.offset(Dir::Up))
            .and_then(lava_level)
            .is_some();
        let horiz_flowing_lava_source = Dir::HORIZONTAL.iter().any(|&d| {
            blocks
                .get(&p.offset(d))
                .and_then(lava_level)
                .map(|lvl| lvl < max_lava_spread)
                .unwrap_or(false)
        });

        // Case 1: Current voxel already contains Lava
        if let Some(lvl) = cur.and_then(lava_level) {
            if lvl == 0 {
                // Lava source touching water on Up/N/S/E/W -> Obsidian!
                if above_water || horiz_water {
                    out.push(FluidGeneratorCheck {
                        pos: p,
                        product: FluidGeneratorKind::Obsidian,
                        consumes_lava_source: true,
                        note: "Lava source adjacent to water turns into Obsidian (consumes source!)"
                            .to_string(),
                    });
                    continue;
                }
                // Lava source on Soul Soil touching Blue Ice -> Basalt!
                if below_soul_soil && adj_blue_ice {
                    out.push(FluidGeneratorCheck {
                        pos: p,
                        product: FluidGeneratorKind::Basalt,
                        consumes_lava_source: true,
                        note: "Lava source on soul_soil adjacent to blue_ice turns into Basalt"
                            .to_string(),
                    });
                    continue;
                }
            } else {
                // Exact vanilla Mojang: Water touching flowing lava from ANY side (incl. above!) turns lava into Cobblestone!
                // ONLY Lava flowing DOWN onto Water creates Stone (handled in Case 2 & Case 3 below)!
                if above_water || horiz_water {
                    out.push(FluidGeneratorCheck {
                        pos: p,
                        product: FluidGeneratorKind::Cobblestone,
                        consumes_lava_source: false,
                        note: "Water meeting flowing lava generates Cobblestone".to_string(),
                    });
                    continue;
                }
                if below_soul_soil && adj_blue_ice {
                    out.push(FluidGeneratorCheck {
                        pos: p,
                        product: FluidGeneratorKind::Basalt,
                        consumes_lava_source: false,
                        note: "Flowing lava on soul_soil adjacent to blue_ice generates Basalt"
                            .to_string(),
                    });
                    continue;
                }
            }
            continue;
        }

        // Case 2: Current voxel is Water with Lava directly above -> Lava flows DOWN into Water -> Stone!
        if cur.map(is_water_source_or_waterlogged).unwrap_or(false) && above_lava {
            out.push(FluidGeneratorCheck {
                pos: p,
                product: FluidGeneratorKind::Stone,
                consumes_lava_source: false,
                note: "Lava flowing downward onto water generates Stone".to_string(),
            });
            continue;
        }

        // Case 3: Current voxel is Air (empty target gap in a generator!)
        let is_air = cur.map(|b| b.is_air()).unwrap_or(true);
        if !is_air {
            continue;
        }

        // Basalt generator gap: air above soul_soil, touching blue_ice and flowable lava
        if below_soul_soil && adj_blue_ice && (horiz_flowing_lava_source || above_lava) {
            out.push(FluidGeneratorCheck {
                pos: p,
                product: FluidGeneratorKind::Basalt,
                consumes_lava_source: false,
                note: "Lava flowing over soul_soil next to blue_ice generates Basalt".to_string(),
            });
            continue;
        }

        // Stone generator gap: lava directly above + water horizontally flowing underneath
        if above_lava && horiz_water {
            out.push(FluidGeneratorCheck {
                pos: p,
                product: FluidGeneratorKind::Stone,
                consumes_lava_source: false,
                note: "Lava falling onto flowing water generates Stone".to_string(),
            });
            continue;
        }

        // Cobblestone generator gap: both flowable lava and water horizontally adjacent (or water above + flowing lava side)
        if horiz_flowing_lava_source && (horiz_water || above_water) {
            out.push(FluidGeneratorCheck {
                pos: p,
                product: FluidGeneratorKind::Cobblestone,
                consumes_lava_source: false,
                note: "Water & flowing lava meeting in air gap generates Cobblestone".to_string(),
            });
        }
    }

    out
}

/// Copper oxidation stage (`0`=unaffected, `1`=exposed, `2`=weathered, `3`=oxidized).
/// Returns `None` for non-copper or waxed copper blocks.
pub fn unwaxed_copper_stage(block: &Block) -> Option<u8> {
    match block {
        Block::CopperBulb { .. } => Some(0),
        Block::Custom { id, .. } => {
            let clean = clean_id(id);
            if clean.starts_with("waxed_") || !clean.contains("copper") {
                return None;
            }
            // Ignore non-oxidizing copper ore / raw copper
            if matches!(clean, "copper_ore" | "deepslate_copper_ore" | "raw_copper_block") {
                return None;
            }
            if clean.starts_with("oxidized_") {
                Some(3)
            } else if clean.starts_with("weathered_") {
                Some(2)
            } else if clean.starts_with("exposed_") {
                Some(1)
            } else {
                Some(0)
            }
        }
        _ => None,
    }
}

/// Exact Mojang 4-block Manhattan copper oxidation spacing diagnostic.
#[derive(Debug, Clone, PartialEq)]
pub struct CopperOxidationCheck {
    pub pos: Pos,
    pub stage: u8,
    pub lower_stage_within_4: usize,
    pub same_stage_within_4: usize,
    pub higher_stage_within_4: usize,
    /// Relative oxidation speed multiplier in `[0.0, 1.0]` (`0.0` = stalled by less-oxidized neighbor
    /// within 4 Manhattan blocks, `1.0` = optimal 4-block spacing).
    pub speed_multiplier: f64,
    pub optimally_spaced: bool,
}

/// Analyze all unwaxed, non-fully-oxidized copper blocks against Mojang's 4-block Manhattan rule.
pub fn analyze_copper_oxidation(blocks: &BTreeMap<Pos, Block>) -> Vec<CopperOxidationCheck> {
    let copper: Vec<(Pos, u8)> = blocks
        .iter()
        .filter_map(|(&p, b)| unwaxed_copper_stage(b).map(|st| (p, st)))
        .collect();

    let mut out = Vec::new();
    for &(pos, stage) in &copper {
        if stage >= 3 {
            continue; // Already fully oxidized
        }
        let mut lower = 0usize;
        let mut same = 0usize;
        let mut higher = 0usize;
        for &(other_pos, other_stage) in &copper {
            if other_pos == pos {
                continue;
            }
            if pos.manhattan(other_pos) <= 4 {
                if other_stage < stage {
                    lower += 1;
                } else if other_stage == stage {
                    same += 1;
                } else {
                    higher += 1;
                }
            }
        }

        let speed_multiplier = if lower > 0 {
            0.0
        } else {
            let f = (higher + 1) as f64 / (higher + same + 1) as f64;
            f * f
        };

        out.push(CopperOxidationCheck {
            pos,
            stage,
            lower_stage_within_4: lower,
            same_stage_within_4: same,
            higher_stage_within_4: higher,
            speed_multiplier,
            optimally_spaced: lower == 0 && same == 0,
        });
    }

    out
}

// ============================================================================
// 5. FULL WORLD LOGIC REPORT & FORMAL OPTIMIZATION OBJECTIVE HELPERS
// ============================================================================

/// Diagnostic entry for a `Block::DaylightDetector` in the build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaylightCheck {
    pub pos: Pos,
    pub inverted: bool,
    pub sky_light: u8,
    pub expected_signal: u8,
    pub current_power: u8,
}

/// Diagnostic entry for a vanilla Beacon pyramid (`1..=4` mineral layers + sky-beam check + Nether bedrock bypass).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeaconCheck {
    pub pos: Pos,
    pub level: u8,
    pub beam_clear: bool,
    pub tint: Option<String>,
    pub range: i32,
    pub effect_duration_gt: u32,
    pub valid_base_blocks: usize,
}

/// Diagnostic entry for a vanilla Conduit (`3x3x3` water + `16..=42` prismarine frame rings + hostile attack at 42).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConduitCheck {
    pub pos: Pos,
    pub water_cube_ok: bool,
    pub frame_blocks: usize,
    pub active: bool,
    pub range: i32,
    pub attacks_hostiles: bool,
}

#[inline]
pub fn is_beacon_base_block(blk: &Block, version: MinecraftVersion) -> bool {
    let allow_netherite = !matches!(
        version,
        MinecraftVersion::JavaBeta1_7
            | MinecraftVersion::Java1_5
            | MinecraftVersion::Java1_8
            | MinecraftVersion::Java1_11
            | MinecraftVersion::Java1_13
    );
    match blk {
        Block::Solid { material } => match material {
            Material::IronBlock | Material::GoldBlock | Material::EmeraldBlock | Material::DiamondBlock => true,
            Material::NetheriteBlock => allow_netherite,
            _ => false,
        },
        Block::Custom { id, .. } => match clean_id(id) {
            "iron_block" | "gold_block" | "emerald_block" | "diamond_block" => true,
            "netherite_block" => allow_netherite,
            _ => false,
        },
        _ => false,
    }
}

#[inline]
pub fn is_conduit_frame_block(blk: &Block) -> bool {
    match blk {
        Block::Solid { material: Material::SeaLantern } => true,
        Block::Custom { id, .. } => matches!(
            clean_id(id),
            "prismarine" | "prismarine_bricks" | "dark_prismarine" | "sea_lantern"
        ),
        _ => false,
    }
}

/// Analyze all Beacons in `blocks` using exact Mojang `BeaconBlockEntity` 1–4 pyramid + sky-beam rules
/// (Bedrock passes beams for Nether-roof beacons; stained glass tints without blocking; Tinted Glass blocks!).
pub fn analyze_beacons(blocks: &BTreeMap<Pos, Block>, version: MinecraftVersion) -> Vec<BeaconCheck> {
    let rules = version.rules();
    let max_y = blocks.keys().map(|p| p.y).max().unwrap_or(0);
    let mut out = Vec::new();
    for (&pos, blk) in blocks {
        if !matches!(blk, Block::Custom { id, .. } if clean_id(id) == "beacon") {
            continue;
        }
        if !rules.has_beacon {
            out.push(BeaconCheck {
                pos,
                level: 0,
                beam_clear: false,
                tint: None,
                range: 0,
                effect_duration_gt: 0,
                valid_base_blocks: 0,
            });
            continue;
        }
        let mut level = 0u8;
        let mut valid_base_blocks = 0usize;
        for layer in 1..=4i32 {
            let y = pos.y - layer;
            let mut layer_ok = true;
            let mut layer_cnt = 0usize;
            'lcheck: for dx in -layer..=layer {
                for dz in -layer..=layer {
                    let b = blocks.get(&Pos::new(pos.x + dx, y, pos.z + dz));
                    if b.map(|bb| is_beacon_base_block(bb, version)).unwrap_or(false) {
                        layer_cnt += 1;
                    } else {
                        layer_ok = false;
                        break 'lcheck;
                    }
                }
            }
            if layer_ok {
                level = layer as u8;
                valid_base_blocks += layer_cnt;
            } else {
                break;
            }
        }
        let mut beam_clear = true;
        let mut tint: Option<String> = None;
        for yy in (pos.y + 1)..=max_y {
            if let Some(ab) = blocks.get(&Pos::new(pos.x, yy, pos.z)) {
                if ab.is_air() {
                    continue;
                }
                let is_bedrock = matches!(ab, Block::Solid { material: Material::Bedrock })
                    || matches!(ab, Block::Custom { id, .. } if clean_id(id) == "bedrock");
                if is_bedrock {
                    continue;
                }
                if block_light_opacity(ab) >= 15 {
                    beam_clear = false;
                    break;
                }
                if let Block::Custom { id, .. } = ab {
                    let c = clean_id(id);
                    if let Some(color) = c.strip_suffix("_stained_glass").or_else(|| c.strip_suffix("_stained_glass_pane")) {
                        tint = Some(color.to_string());
                    }
                }
            }
        }
        let active = level > 0 && beam_clear;
        out.push(BeaconCheck {
            pos,
            level,
            beam_clear,
            tint,
            range: if active { 10 + 10 * (level as i32) } else { 0 },
            effect_duration_gt: if active { (9 + 2 * (level as u32)) * 20 } else { 0 },
            valid_base_blocks,
        });
    }
    out
}

/// Analyze all Conduits using exact Mojang `ConduitBlockEntity` 3x3x3 water + 16..=42 prismarine ring rules.
pub fn analyze_conduits(
    blocks: &BTreeMap<Pos, Block>,
    waterlogged: &std::collections::BTreeSet<Pos>,
    version: MinecraftVersion,
) -> Vec<ConduitCheck> {
    let rules = version.rules();
    let mut out = Vec::new();
    for (&pos, blk) in blocks {
        if !matches!(blk, Block::Custom { id, .. } if clean_id(id) == "conduit") {
            continue;
        }
        let mut water_cube_ok = true;
        'wc: for dy in -1..=1i32 {
            for dx in -1..=1i32 {
                for dz in -1..=1i32 {
                    let p = pos.add(dx, dy, dz);
                    if dx == 0 && dy == 0 && dz == 0 {
                        if let Block::Custom { props, .. } = blk {
                            if props.get("waterlogged").map(String::as_str) == Some("false") && !waterlogged.contains(&p) {
                                water_cube_ok = false;
                                break 'wc;
                            }
                        }
                        continue;
                    }
                    let is_w = waterlogged.contains(&p)
                        || blocks.get(&p).map(|b| {
                            b.is_water()
                                || matches!(b, Block::BubbleColumn { .. })
                                || matches!(b, Block::Custom { id, props, .. } if matches!(id.as_str(), "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass") || props.get("waterlogged").map(String::as_str) == Some("true"))
                        }).unwrap_or(false);
                    if !is_w {
                        water_cube_ok = false;
                        break 'wc;
                    }
                }
            }
        }
        let mut frame_blocks = 0usize;
        for dy in -2..=2i32 {
            for dx in -2..=2i32 {
                for dz in -2..=2i32 {
                    let cheb = dx.abs().max(dy.abs()).max(dz.abs());
                    if cheb == 2 && (dx == 0 || dy == 0 || dz == 0) {
                        if blocks.get(&pos.add(dx, dy, dz)).map(is_conduit_frame_block).unwrap_or(false) {
                            frame_blocks += 1;
                        }
                    }
                }
            }
        }
        let active = rules.has_conduit && water_cube_ok && frame_blocks >= 16;
        let range = if active { ((frame_blocks / 7) as i32) * 16 } else { 0 };
        out.push(ConduitCheck {
            pos,
            water_cube_ok,
            frame_blocks,
            active,
            range,
            attacks_hostiles: active && frame_blocks >= 42,
        });
    }
    out
}

/// Wave 15 (Gap #7): Exact vanilla Mojang `EnchantmentTableBlock.isValidBookShelf` & `EnchantmentHelper.getEnchantmentCost` analysis!
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnchantingTableCheck {
    pub pos: Pos,
    pub valid_bookshelves: usize,
    pub effective_bookshelves: u8,
    pub max_level: u8,
    pub slot_max_levels: [u8; 3],
    pub blocked_bookshelves: Vec<Pos>,
    pub blocking_positions: Vec<Pos>,
}

fn is_enchant_power_transmitter(blk: Option<&Block>, version: MinecraftVersion) -> bool {
    let Some(b) = blk else { return true; };
    if b.is_air() {
        return true;
    }
    // Pre-1.20 (Java 1.5..1.16): strict air only; Java 1.18+/1.20+/Bedrock: `#minecraft:replaceable`
    // (Torches, carpets, redstone dust, buttons, plates, signs, glass, pistons ALWAYS block!).
    if matches!(
        version,
        MinecraftVersion::JavaBeta1_7
            | MinecraftVersion::Java1_5
            | MinecraftVersion::Java1_8
            | MinecraftVersion::Java1_11
            | MinecraftVersion::Java1_13
            | MinecraftVersion::Java1_16
    ) {
        return false;
    }
    match b {
        Block::Fluid { .. } => true,
        Block::Custom { id, props, .. } => match clean_id(id) {
            "air" | "cave_air" | "void_air" | "short_grass" | "grass" | "tall_grass"
            | "fern" | "large_fern" | "dead_bush" | "vine" | "glow_lichen"
            | "water" | "lava" | "bubble_column" => true,
            "snow" => props.get("layers").map(String::as_str).unwrap_or("1") == "1",
            _ => false,
        },
        _ => false,
    }
}

pub fn analyze_enchanting_tables(
    blocks: &BTreeMap<Pos, Block>,
    version: MinecraftVersion,
) -> Vec<EnchantingTableCheck> {
    if version == MinecraftVersion::JavaBeta1_7 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (&pos, blk) in blocks {
        let is_et = matches!(blk, Block::Custom { id, .. } if clean_id(id) == "enchanting_table");
        if !is_et {
            continue;
        }
        let mut valid_bookshelves = 0usize;
        let mut blocked_bookshelves = Vec::new();
        let mut blocking_positions = Vec::new();
        for dy in 0..=1i32 {
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    if dx.abs().max(dz.abs()) != 2 {
                        continue;
                    }
                    let sp = pos.add(dx, dy, dz);
                    let is_shelf = matches!(blocks.get(&sp), Some(Block::Custom { id, .. }) if clean_id(id) == "bookshelf");
                    if !is_shelf {
                        continue;
                    }
                    // Exact Mojang integer truncation toward 0 (`dx / 2, dy, dz / 2`)
                    let gap = pos.add(dx / 2, dy, dz / 2);
                    if is_enchant_power_transmitter(blocks.get(&gap), version) {
                        valid_bookshelves += 1;
                    } else {
                        blocked_bookshelves.push(sp);
                        if !blocking_positions.contains(&gap) {
                            blocking_positions.push(gap);
                        }
                    }
                }
            }
        }
        let b = valid_bookshelves.min(15) as u8;
        let base_max = 8u8 + b + (b / 2);
        let slot1 = (base_max / 3).max(1);
        let slot2 = ((base_max as u16 * 2) / 3 + 1) as u8;
        let slot3 = base_max.max(b * 2);
        out.push(EnchantingTableCheck {
            pos,
            valid_bookshelves,
            effective_bookshelves: b,
            max_level: slot3,
            slot_max_levels: [slot1, slot2, slot3],
            blocked_bookshelves,
            blocking_positions,
        });
    }
    out
}

/// Complete world-logic analysis report returned by `analyze_world_logic`.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldLogicReport {
    pub version: MinecraftVersion,
    pub env: WorldEnvironment,
    pub sky_darken: u8,
    pub spawn_sky_darken: u8,
    pub hostile_max_block_light: u8,
    pub total_spawnable_cells: usize,
    pub interior_spawn_cells: usize,
    pub leak_spawn_cells: usize,
    pub creeper_only_cells: usize,
    pub spider_allowed_cells: usize,
    pub estimated_spawns_per_hour: f64,
    pub interior_spawns_per_hour: f64,
    pub creeper_spawns_per_hour: f64,
    pub avg_heightmap_span: f64,
    pub spawn_cells: Vec<SpawnCell>,
    pub daylight_detectors: Vec<DaylightCheck>,
    pub crops: Vec<CropCheck>,
    pub plants: Vec<PlantCheck>,
    pub grass_spread: GrassSpreadSummary,
    pub ice_melt_risks: Vec<IceMeltRisk>,
    pub undead_burn: Vec<UndeadBurnCheck>,
    pub fluid_generators: Vec<FluidGeneratorCheck>,
    pub copper_oxidation: Vec<CopperOxidationCheck>,
    pub beacons: Vec<BeaconCheck>,
    pub conduits: Vec<ConduitCheck>,
    pub enchanting_tables: Vec<EnchantingTableCheck>,
    pub warnings: Vec<String>,
}

/// Run complete lighting, mob spawning, heightmap LC, daylight, crop/plant, grass, ice,
/// undead sunlight, fluid generator, and copper oxidation analysis on a `Circuit`.
///
/// Uses thread-local `FAST_SPAWN_SCRATCH` for single-pass block classification, zero-allocation
/// radix-BFS lighting, and flat-grid spawn scanning, only materializing `LightGrid` or invoking
/// auxiliary analyzers when relevant blocks/entities are present.
pub fn analyze_world_logic(
    circuit: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> WorldLogicReport {
    let blocks = &circuit.blocks;
    let water_opacity = version.rules().water_light_opacity;
    let has_sky_light = env.dimension.has_sky_light();
    let sky_darken = sky_darken_for_time(env);
    let spawn_sky_darken = spawn_sky_darken_for_env(env);
    let max_bl = hostile_max_block_light(version);

    let mut bmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
    let mut bmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
    let want_ocean = env.ocean_monument && env.dimension == Dimension::Overworld;
    let has_undead = circuit.entities.iter().any(|e| {
        matches!(e.kind, EntityKind::Mob { mob_type, .. } if mob_type.is_undead_sun_burn())
    });

    let (
        spawn_cells,
        leak_spawn_cells,
        creeper_only_cells,
        spider_allowed_cells,
        hm_sum_all,
        raw_total_all,
        raw_total_int,
        raw_creeper_all,
        raw_creeper_int,
        presence_bits,
        opt_light,
        any_non_air,
    ) = FAST_SPAWN_SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        sc.raw_blocks.clear();
        sc.emitters.clear();
        sc.water_positions.clear();
        sc.partial_idx.clear();
        let mut presence_bits = 0u16;
        for (&p, blk) in blocks {
            if blk.is_air() {
                continue;
            }
            bmin.x = bmin.x.min(p.x);
            bmin.y = bmin.y.min(p.y);
            bmin.z = bmin.z.min(p.z);
            bmax.x = bmax.x.max(p.x);
            bmax.y = bmax.y.max(p.y);
            bmax.z = bmax.z.max(p.z);
            let (op, emit, cf, pb, oid) = classify_world_logic_block_ex(blk, water_opacity);
            if emit > 0 {
                sc.emitters.push((p, emit));
            }
            presence_bits |= pb;
            sc.raw_blocks.push((p, op, cf, oid));
            if want_ocean && blk.is_water() {
                sc.water_positions.push(p);
            }
        }
        if sc.raw_blocks.is_empty() {
            return (Vec::new(), 0, 0, 0, 0i64, 0.0, 0.0, 0.0, 0.0, 0u16, None, false);
        }
        let any_block_emit = !sc.emitters.is_empty();

        let floor_y = env.light_floor_y.unwrap_or(bmin.y);
        let pad_xz = if env.dimension == Dimension::Nether { 2 } else { 1 };
        let pad_y = if env.dimension == Dimension::Nether { 4 } else { 3 };
        let min = Pos::new(bmin.x - pad_xz, bmin.y.min(floor_y), bmin.z - pad_xz);
        let max = Pos::new(bmax.x + pad_xz, bmax.y + pad_y, bmax.z + pad_xz);
        let sx = (max.x - min.x + 1) as usize;
        let sy = (max.y - min.y + 1) as usize;
        let sz = (max.z - min.z + 1) as usize;
        let gx = sx + 2;
        let gy = sy + 2;
        let gz = sz + 2;
        let stride_z = gx;
        let stride_y = gx * gz;
        let total = gy * stride_y;

        // Wave 18 Perf P4.1: Sparse-clear ONLY large sparse grids (> 8 KB); small L1-resident grids use single SIMD fill!
        let sc = &mut *sc;
        let use_sparse_clear = total > 8192 && sc.raw_blocks.len().saturating_mul(12) < total;
        if sc.grid_dims == (gx, gy, gz) && sc.opacity.len() == total && sc.flags.len() == total && sc.opacity_template.len() == total {
            if !sc.touched_block_idx.is_empty() {
                for &ti in &sc.touched_block_idx {
                    let u = ti as usize;
                    sc.opacity[u] = 0;
                    sc.flags[u] = CF_AIR_DEFAULT;
                }
                sc.touched_block_idx.clear();
            } else {
                sc.opacity.copy_from_slice(&sc.opacity_template);
                sc.flags.fill(CF_AIR_DEFAULT);
            }
        } else {
            sc.opacity_template.clear();
            sc.opacity_template.resize(total, 0);
            stamp_opacity_border(&mut sc.opacity_template, gx, gy, gz);
            sc.opacity.clear();
            sc.opacity.resize(total, 0);
            sc.opacity.copy_from_slice(&sc.opacity_template);
            sc.flags.clear();
            sc.flags.resize(total, CF_AIR_DEFAULT);
            sc.grid_dims = (gx, gy, gz);
            sc.touched_block_idx.clear();
        }
        if any_block_emit {
            if sc.bl_dims == (gx, gy, gz) && sc.block_light.len() == total && !sc.bl_full_dirty {
                for &ti in &sc.touched_bl_idx {
                    sc.block_light[ti as usize] = 0;
                }
                sc.touched_bl_idx.clear();
            } else {
                sc.block_light.clear();
                sc.block_light.resize(total, 0);
                sc.bl_dims = (gx, gy, gz);
                sc.touched_bl_idx.clear();
                sc.bl_full_dirty = false;
            }
        }
        if has_sky_light && sc.sky_dims != (gx, gy, gz) {
            sc.sky_light.clear();
            sc.sky_light.resize(total, 0);
            sc.sky_dims = (gx, gy, gz);
        }
        if sc.heightmap.len() == sx * sz {
            sc.heightmap.fill(floor_y);
        } else {
            sc.heightmap.clear();
            sc.heightmap.resize(sx * sz, floor_y);
        }
        sc.surf_idx.clear();
        sc.surf_pos.clear();

        let FastSpawnScratch {
            opacity,
            block_light,
            sky_light,
            heightmap,
            flags,
            buckets,
            col_sky,
            col_down,
            sky_15_layer,
            sky_15_dims,
            touched_block_idx,
            touched_bl_idx,
            surf_idx,
            surf_pos,
            emitters,
            water_positions,
            raw_blocks,
            occ_id,
            partial_idx,
            ..
        } = &mut *sc;

        let mut top_non_air_ly: usize = 0;
        let mut pmin_ly: usize = usize::MAX;
        let mut pmax_ly: usize = 0;
        let mut pmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut pmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);

        for &(p, op, cf, oid) in raw_blocks.iter() {
            let dx = (p.x - min.x) as usize;
            let dy = (p.y - min.y) as usize;
            let dz = (p.z - min.z) as usize;
            let ly = dy + 1;
            let idx = ly * stride_y + (dz + 1) * stride_z + (dx + 1);
            if ly > top_non_air_ly {
                top_non_air_ly = ly;
            }

            opacity[idx] = op;
            flags[idx] = cf;
            if oid != 0 {
                if occ_id.len() < total {
                    occ_id.resize(total, 0);
                }
                occ_id[idx] = oid;
                partial_idx.push(idx as u32);
                pmin_ly = pmin_ly.min(ly);
                pmax_ly = pmax_ly.max(ly);
                pmin.x = pmin.x.min(p.x);
                pmin.y = pmin.y.min(p.y);
                pmin.z = pmin.z.min(p.z);
                pmax.x = pmax.x.max(p.x);
                pmax.y = pmax.y.max(p.y);
                pmax.z = pmax.z.max(p.z);
            }
            if use_sparse_clear {
                touched_block_idx.push(idx as u32);
            }
            let col = dz * sx + dx;
            let top_y = p.y + 1;
            if top_y > heightmap[col] {
                heightmap[col] = top_y;
            }
            if (cf & CF_SPAWN_SURF) != 0 {
                let packed = (idx as u32) | (if (cf & CF_MAGMA_SURF) != 0 { 1u32 << 31 } else { 0 });
                surf_idx.push(packed);
                surf_pos.push(p);
            }
        }
        let directional = !partial_idx.is_empty();

        if any_block_emit {
            let mut max_emit = 0u8;
            let mut emin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
            let mut emax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
            for &(p, e) in emitters.iter() {
                if e > max_emit {
                    max_emit = e;
                }
                emin.x = emin.x.min(p.x);
                emin.y = emin.y.min(p.y);
                emin.z = emin.z.min(p.z);
                emax.x = emax.x.max(p.x);
                emax.y = emax.y.max(p.y);
                emax.z = emax.z.max(p.z);
            }
            let reach = max_emit.saturating_sub(1) as i32;
            let bl_directional = directional
                && !(emax.x + reach < pmin.x
                    || emin.x - reach > pmax.x
                    || emax.y + reach < pmin.y
                    || emin.y - reach > pmax.y
                    || emax.z + reach < pmin.z
                    || emin.z - reach > pmax.z);
            // Wave 20 Perf P0.3: Disjoint-BBox bypass restores stack-only 2-hop fast path when emitters cannot reach partial blocks!
            if max_emit <= 3 && emitters.len() <= 8 && !bl_directional {
                let mut lvl2_buf = [0usize; 48];
                let mut lvl2_n = 0usize;
                for &(p, emit) in emitters.iter() {
                    let dx = (p.x - min.x) as usize;
                    let dy = (p.y - min.y) as usize;
                    let dz = (p.z - min.z) as usize;
                    let idx = (dy + 1) * stride_y + (dz + 1) * stride_z + (dx + 1);
                    if emit > block_light[idx] {
                        if block_light[idx] == 0 {
                            touched_bl_idx.push(idx as u32);
                        }
                        block_light[idx] = emit;
                    }
                    if emit > 1 {
                        for vi in [idx - 1, idx + 1, idx - gx, idx + gx, idx - stride_y, idx + stride_y] {
                            let op = opacity[vi];
                            if op < 15 {
                                let nl = emit.saturating_sub(if op == 0 { 1 } else { op });
                                if nl > block_light[vi] {
                                    if block_light[vi] == 0 {
                                        touched_bl_idx.push(vi as u32);
                                    }
                                    block_light[vi] = nl;
                                    if nl == 2 && lvl2_n < 48 {
                                        lvl2_buf[lvl2_n] = vi;
                                        lvl2_n += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                for &u in &lvl2_buf[..lvl2_n] {
                    if block_light[u] != 2 {
                        continue;
                    }
                    for vi in [u - 1, u + 1, u - gx, u + gx, u - stride_y, u + stride_y] {
                        let op = opacity[vi];
                        if op < 2 && block_light[vi] == 0 {
                            block_light[vi] = 1;
                            touched_bl_idx.push(vi as u32);
                        }
                    }
                }
            } else {
                let mut bl_active_mask: u16 = 0;
                for &(p, emit) in emitters.iter() {
                    let dx = (p.x - min.x) as usize;
                    let dy = (p.y - min.y) as usize;
                    let dz = (p.z - min.z) as usize;
                    let idx = (dy + 1) * stride_y + (dz + 1) * stride_z + (dx + 1);
                    if emit > block_light[idx] {
                        if block_light[idx] == 0 {
                            touched_bl_idx.push(idx as u32);
                        }
                        block_light[idx] = emit;
                        if emit > 1 {
                            bl_active_mask |= 1u16 << emit;
                            buckets[emit as usize].push(idx as u32);
                        }
                    }
                }
                if bl_active_mask != 0 && bl_directional {
                    run_light_bfs_padded_directional_inner::<true>(
                        block_light,
                        opacity,
                        occ_id,
                        buckets,
                        gx,
                        stride_y,
                        bl_active_mask,
                        Some(touched_bl_idx),
                    );
                } else if bl_active_mask != 0 {
                    run_light_bfs_padded_mask(
                        block_light,
                        opacity,
                        buckets,
                        gx,
                        stride_y,
                        bl_active_mask,
                        Some(touched_bl_idx),
                    );
                }
            }
        }

        if has_sky_light && directional {
            fill_sky_light_and_bfs_padded_directional(
                sky_light,
                opacity,
                occ_id,
                buckets,
                col_sky,
                col_down,
                sky_15_layer,
                sky_15_dims,
                min.y,
                env.light_floor_y,
                top_non_air_ly,
                pmin_ly,
                pmax_ly,
                sx,
                sy,
                sz,
            );
        } else if has_sky_light {
            fill_sky_light_and_bfs_padded(
                sky_light,
                opacity,
                buckets,
                col_sky,
                sky_15_layer,
                sky_15_dims,
                min.y,
                env.light_floor_y,
                top_non_air_ly,
                sx,
                sy,
                sz,
            );
        }
        if directional {
            clear_partial_ids(occ_id, partial_idx);
        }

        const BASE_FACTOR: f64 = (72_000.0 / 256.0) * 2.5;
        let mut spawn_cells = Vec::with_capacity(surf_idx.len().min(64));
        let mut leak_spawn_cells = 0usize;
        let mut creeper_only_cells = 0usize;
        let mut spider_allowed_cells = 0usize;
        let mut hm_sum_all = 0i64;
        let mut raw_total_all = 0.0f64;
        let mut raw_total_int = 0.0f64;
        let mut raw_creeper_all = 0.0f64;
        let mut raw_creeper_int = 0.0f64;
        let is_overworld_std = env.dimension == Dimension::Overworld
            && !env.slime_chunk
            && env.world_seed.is_none()
            && env.biome != Biome::Swamp;
        // Wave 18 Perf P4.4: SoA `surf_idx` prefilter skips ~90% buried/lit surfaces before loading `surf_pos`!
        for (si, &packed_idx) in surf_idx.iter().enumerate() {
            let s_idx = (packed_idx & 0x7FFF_FFFF) as usize;
            let magma = (packed_idx & 0x8000_0000) != 0;
            let idx0 = s_idx + stride_y;
            if (flags[idx0] & CF_NON_BLOCKING) == 0 {
                continue;
            }
            let bl = if any_block_emit { block_light[idx0] } else { 0 };
            let sl_raw = if has_sky_light { sky_light[idx0] } else { 0 };
            let sl_spawn = sl_raw.saturating_sub(spawn_sky_darken);
            if is_overworld_std && (magma || bl > max_bl || sl_spawn > 7) {
                continue;
            }
            let pos = surf_pos[si].offset(Dir::Up);
            let dy = (pos.y - min.y) as usize;
            if dy >= sy {
                continue;
            }

            let clearance = (clearance_16ths_at(flags, idx0, dy, sy, stride_y) as f64) * 0.0625;

            let spider_blocked = (flags[idx0 - 1]
                | flags[idx0 + 1]
                | flags[idx0 - stride_z]
                | flags[idx0 + stride_z]
                | flags[idx0 - stride_z - 1]
                | flags[idx0 - stride_z + 1]
                | flags[idx0 + stride_z - 1]
                | flags[idx0 + stride_z + 1])
                & CF_SPIDER_BLOCK
                != 0;

            let slime_3x3x3_ok = if env.dimension == Dimension::Overworld
                && !magma
                && clearance >= 2.04
                && !spider_blocked
                && ((pos.y < 40 && (env.slime_chunk || env.world_seed.is_some()))
                    || (env.biome == Biome::Swamp && (51..=69).contains(&pos.y) && bl <= 7 && env.moon_brightness() > 0.0))
            {
                let mut ok = true;
                for sdy in 1..=2usize {
                    if dy + sdy >= sy {
                        continue;
                    }
                    let ybase = idx0 + sdy * stride_y;
                    let any_blk = (flags[ybase]
                        & flags[ybase - 1]
                        & flags[ybase + 1]
                        & flags[ybase - stride_z]
                        & flags[ybase + stride_z]
                        & flags[ybase - stride_z - 1]
                        & flags[ybase - stride_z + 1]
                        & flags[ybase + stride_z - 1]
                        & flags[ybase + stride_z + 1])
                        & CF_NON_BLOCKING
                        == 0;
                    if any_blk {
                        ok = false;
                        break;
                    }
                }
                ok
            } else {
                true
            };

            let mut mask = spawn_mask_from_params(
                pos,
                magma,
                clearance,
                spider_blocked,
                slime_3x3x3_ok,
                bl,
                sl_spawn,
                sl_raw == 15,
                max_bl,
                version,
                env,
            );
            let mut has_hoglin = false;
            if env.dimension == Dimension::Nether && !magma && bl <= 7 && clearance >= 1.4 && !spider_blocked {
                if matches!(blocks.get(&surf_pos[si]), Some(Block::Custom { id, .. }) if matches!(clean_id(id), "crimson_nylium" | "netherrack")) {
                    has_hoglin = true;
                }
            }
            if env.dimension == Dimension::Nether && !magma && clearance >= 4.0 && !spider_blocked {
                let dx_p = (pos.x - min.x) as usize;
                let dz_p = (pos.z - min.z) as usize;
                if dx_p >= 2 && dx_p + 2 < sx && dz_p >= 2 && dz_p + 2 < sz && dy + 3 < sy {
                    let mut ghast_ok = true;
                    'ghast_a: for gdy in 0..4usize {
                        let gy_base = idx0 + gdy * stride_y;
                        for gdz in -2isize..=2 {
                            let gz_base = (gy_base as isize + gdz * (stride_z as isize)) as usize;
                            for gdx in -2isize..=2 {
                                if (flags[(gz_base as isize + gdx) as usize] & CF_NON_BLOCKING) == 0 {
                                    ghast_ok = false;
                                    break 'ghast_a;
                                }
                            }
                        }
                    }
                    if ghast_ok {
                        mask |= MOB_GHAST;
                    }
                }
            }
            if (flags[idx0] & CF_WITHER_ROSE) != 0 {
                mask &= MOB_WITHER_SKELETON;
                has_hoglin = false;
            }
            if mask == 0 && !has_hoglin {
                continue;
            }

            const OW_NO_SPIDER: &[&str] = &["creeper", "zombie", "witch", "skeleton"];
            const OW_STD: &[&str] = &["creeper", "zombie", "witch", "skeleton", "spider"];
            const OW_ALL: &[&str] = &["creeper", "zombie", "witch", "skeleton", "enderman", "spider"];
            const OW_TALL_NO_SPIDER: &[&str] = &["creeper", "zombie", "witch", "skeleton", "enderman"];
            let classes: std::borrow::Cow<'static, [&'static str]> = if !has_hoglin {
                match mask {
                    MOB_CREEPER => std::borrow::Cow::Borrowed(&["creeper"]),
                    m if m == (MOB_CREEPER | MOB_ZOMBIE | MOB_WITCH | MOB_SKELETON) => {
                        std::borrow::Cow::Borrowed(OW_NO_SPIDER)
                    }
                    m if m == (MOB_CREEPER | MOB_ZOMBIE | MOB_WITCH | MOB_SKELETON | MOB_SPIDER) => {
                        std::borrow::Cow::Borrowed(OW_STD)
                    }
                    m if m == (MOB_CREEPER | MOB_ZOMBIE | MOB_WITCH | MOB_SKELETON | MOB_ENDERMAN | MOB_SPIDER)
                        && env.dimension == Dimension::Overworld =>
                    {
                        std::borrow::Cow::Borrowed(OW_ALL)
                    }
                    m if m == (MOB_CREEPER | MOB_ZOMBIE | MOB_WITCH | MOB_SKELETON | MOB_ENDERMAN)
                        && env.dimension == Dimension::Overworld =>
                    {
                        std::borrow::Cow::Borrowed(OW_TALL_NO_SPIDER)
                    }
                    MOB_ENDERMAN => std::borrow::Cow::Borrowed(&["enderman"]),
                    MOB_SLIME => std::borrow::Cow::Borrowed(&["slime"]),
                    MOB_WITCH => std::borrow::Cow::Borrowed(&["witch"]),
                    MOB_PILLAGER => std::borrow::Cow::Borrowed(&["pillager"]),
                    MOB_WITHER_SKELETON => std::borrow::Cow::Borrowed(&["wither_skeleton"]),
                    MOB_BLAZE => std::borrow::Cow::Borrowed(&["blaze"]),
                    _ => {
                        let mut c = Vec::with_capacity(mask.count_ones() as usize);
                        if (mask & MOB_CREEPER) != 0 { c.push("creeper"); }
                        if (mask & MOB_ZOMBIE) != 0 { c.push("zombie"); }
                        if (mask & MOB_HUSK) != 0 { c.push("husk"); }
                        if (mask & MOB_WITCH) != 0 { c.push("witch"); }
                        if (mask & MOB_PILLAGER) != 0 { c.push("pillager"); }
                        if (mask & MOB_SKELETON) != 0 { c.push("skeleton"); }
                        if (mask & MOB_STRAY) != 0 { c.push("stray"); }
                        if (mask & MOB_ENDERMAN) != 0 && env.dimension == Dimension::Overworld { c.push("enderman"); }
                        if (mask & MOB_SPIDER) != 0 { c.push("spider"); }
                        if (mask & MOB_SLIME) != 0 { c.push("slime"); }
                        if (mask & MOB_BLAZE) != 0 { c.push("blaze"); }
                        if (mask & MOB_WITHER_SKELETON) != 0 { c.push("wither_skeleton"); }
                        if (mask & MOB_ZOMBIFIED_PIGLIN) != 0 { c.push("zombified_piglin"); }
                        if (mask & MOB_MAGMA_CUBE) != 0 { c.push("magma_cube"); }
                        if (mask & MOB_PIGLIN) != 0 { c.push("piglin"); }
                        if (mask & MOB_ENDERMAN) != 0 && env.dimension != Dimension::Overworld { c.push("enderman"); }
                        if (mask & MOB_GHAST) != 0 { c.push("ghast"); }
                        std::borrow::Cow::Owned(c)
                    }
                }
            } else {
                let mut c = Vec::with_capacity(mask.count_ones() as usize + 1);
                if (mask & MOB_CREEPER) != 0 { c.push("creeper"); }
                if (mask & MOB_ZOMBIE) != 0 { c.push("zombie"); }
                if (mask & MOB_HUSK) != 0 { c.push("husk"); }
                if (mask & MOB_WITCH) != 0 { c.push("witch"); }
                if (mask & MOB_PILLAGER) != 0 { c.push("pillager"); }
                if (mask & MOB_SKELETON) != 0 { c.push("skeleton"); }
                if (mask & MOB_STRAY) != 0 { c.push("stray"); }
                if (mask & MOB_ENDERMAN) != 0 && env.dimension == Dimension::Overworld { c.push("enderman"); }
                if (mask & MOB_SPIDER) != 0 { c.push("spider"); }
                if (mask & MOB_SLIME) != 0 { c.push("slime"); }
                if (mask & MOB_BLAZE) != 0 { c.push("blaze"); }
                if (mask & MOB_WITHER_SKELETON) != 0 { c.push("wither_skeleton"); }
                if (mask & MOB_ZOMBIFIED_PIGLIN) != 0 { c.push("zombified_piglin"); }
                if (mask & MOB_MAGMA_CUBE) != 0 { c.push("magma_cube"); }
                if (mask & MOB_PIGLIN) != 0 { c.push("piglin"); }
                if (mask & MOB_ENDERMAN) != 0 && env.dimension != Dimension::Overworld { c.push("enderman"); }
                c.push("hoglin");
                if (mask & MOB_GHAST) != 0 { c.push("ghast"); }
                std::borrow::Cow::Owned(c)
            };

            let isl = sl_raw.saturating_sub(sky_darken);
            let zone = spawn_sphere_zone(pos, env.player_pos);
            let col = ((pos.z - min.z) as usize) * sx + ((pos.x - min.x) as usize);
            let hm_y = heightmap[col];
            let heightmap_span = (hm_y - floor_y + 1).max(1);

            let on_top_surface = pos.y >= hm_y;
            let on_outer_edge =
                pos.x == bmin.x || pos.x == bmax.x || pos.z == bmin.z || pos.z == bmax.z;
            let is_leak = on_top_surface || (on_outer_edge && sl_raw >= 12);

            hm_sum_all += heightmap_span as i64;
            let zf = zone.rate_factor();
            if zf > 0.0 {
                let cell_rate = BASE_FACTOR * zf / (heightmap_span as f64);
                let cshare = creeper_weight_share_mask(mask);
                raw_total_all += cell_rate;
                raw_creeper_all += cell_rate * cshare;
                if !is_leak {
                    raw_total_int += cell_rate;
                    raw_creeper_int += cell_rate * cshare;
                }
            }
            if is_leak {
                leak_spawn_cells += 1;
            } else {
                if mask == MOB_CREEPER && !has_hoglin {
                    creeper_only_cells += 1;
                }
                if !spider_blocked {
                    spider_allowed_cells += 1;
                }
            }

            let suggested_fix = if is_leak && sl_raw >= 12 {
                "Place bottom_slab, carpet, button, or torch on exposed roof/surface"
            } else if (mask & MOB_SLIME) != 0 {
                "Replace floor with non-spawnable block (bottom_slab, glass, or leaves) to block slimes"
            } else if max_bl == 0 && bl == 0 {
                "Add light source within 14 blocks (block_light >= 1 blocks 1.18+ spawns) or place carpet/bottom_slab"
            } else {
                "Raise block_light >= 8 (or >= 12 for Blazes/Piglins) or place carpet/bottom_slab"
            };

            spawn_cells.push(SpawnCell {
                pos,
                block_light: bl,
                sky_light: sl_raw,
                internal_sky_light: isl,
                spawn_classes: classes,
                clearance_h: clearance,
                spider_allowed: !spider_blocked,
                zone,
                is_leak,
                heightmap_span,
                suggested_fix,
            });
        }

        if want_ocean {
            for &wpos in water_positions.iter() {
                if !blocks.get(&wpos.offset(Dir::Up)).map(|b| b.is_water()).unwrap_or(false) {
                    continue;
                }
                let dx = (wpos.x - min.x) as usize;
                let dy = (wpos.y - min.y) as usize;
                let dz = (wpos.z - min.z) as usize;
                let widx = (dy + 1) * stride_y + (dz + 1) * stride_z + (dx + 1);
                let bl = if any_block_emit { block_light[widx] } else { 0 };
                let sl = sky_light[widx];
                let isl = sl.saturating_sub(sky_darken);
                let open_sky = ((wpos.y + 1)..=max.y).all(|yy| {
                    blocks
                        .get(&Pos::new(wpos.x, yy, wpos.z))
                        .map(|b| b.is_air() || b.is_water())
                        .unwrap_or(true)
                });
                let col = dz * sx + dx;
                let hm_y = heightmap[col];
                let heightmap_span = (hm_y - floor_y + 1).max(1);
                let zone = spawn_sphere_zone(wpos, env.player_pos);
                hm_sum_all += heightmap_span as i64;
                let zf = zone.rate_factor();
                if zf > 0.0 {
                    let sky_mult = if open_sky { 0.05 } else { 1.0 };
                    let cell_rate = BASE_FACTOR * zf * sky_mult / (heightmap_span as f64);
                    raw_total_all += cell_rate;
                    raw_total_int += cell_rate;
                }
                spawn_cells.push(SpawnCell {
                    pos: wpos,
                    block_light: bl,
                    sky_light: sl,
                    internal_sky_light: isl,
                    spawn_classes: std::borrow::Cow::Borrowed(&["guardian"]),
                    clearance_h: 2.0,
                    spider_allowed: false,
                    zone,
                    is_leak: false,
                    heightmap_span,
                    suggested_fix: if open_sky {
                        "Add solid roof above monument water to avoid 95% sky-access Guardian spawn failure"
                    } else {
                        ""
                    },
                });
            }
        }

        let need_light_grid = (presence_bits & (PB_DAYLIGHT | PB_CROPS | PB_PLANTS | PB_GRASS | PB_ICE)) != 0 || has_undead;
        let opt_light = if need_light_grid {
            let unpadded_total = sx * sy * sz;
            Some(LightGrid {
                min,
                max,
                size_x: sx,
                size_y: sy,
                size_z: sz,
                block_light: if any_block_emit {
                    unpad_grid_u8(block_light, sx, sy, sz)
                } else {
                    vec![0; unpadded_total]
                },
                sky_light: if has_sky_light {
                    unpad_grid_u8(sky_light, sx, sy, sz)
                } else {
                    vec![0; unpadded_total]
                },
                opacity: unpad_grid_u8(opacity, sx, sy, sz),
                heightmap: heightmap.clone(),
                floor_y,
                sky_darken,
                spawn_sky_darken,
                has_sky_light,
            })
        } else {
            None
        };

        (
            spawn_cells,
            leak_spawn_cells,
            creeper_only_cells,
            spider_allowed_cells,
            hm_sum_all,
            raw_total_all,
            raw_total_int,
            raw_creeper_all,
            raw_creeper_int,
            presence_bits,
            opt_light,
            true,
        )
    });

    if !any_non_air {
        let mut undead_burn = Vec::new();
        if has_undead {
            let light = compute_light_grid_with_water_opacity(blocks, env, water_opacity);
            for ent in &circuit.entities {
                if let EntityKind::Mob { mob_type, .. } = ent.kind {
                    if mob_type.is_undead_sun_burn() {
                        let bp = ent.block_pos();
                        undead_burn.push(UndeadBurnCheck {
                            entity_id: ent.id,
                            mob: mob_type.as_str().to_string(),
                            pos: bp,
                            burns: undead_burns_in_sunlight(blocks, bp, &light, env),
                        });
                    }
                }
            }
        }
        return WorldLogicReport {
            version,
            env: env.clone(),
            sky_darken,
            spawn_sky_darken,
            hostile_max_block_light: max_bl,
            total_spawnable_cells: 0,
            interior_spawn_cells: 0,
            leak_spawn_cells: 0,
            creeper_only_cells: 0,
            spider_allowed_cells: 0,
            estimated_spawns_per_hour: 0.0,
            interior_spawns_per_hour: 0.0,
            creeper_spawns_per_hour: 0.0,
            avg_heightmap_span: 0.0,
            spawn_cells: Vec::new(),
            daylight_detectors: Vec::new(),
            crops: Vec::new(),
            plants: Vec::new(),
            grass_spread: GrassSpreadSummary {
                active_grass_sources: 0,
                reachable_dirt_targets: 0,
                dying_grass_positions: Vec::new(),
            },
            ice_melt_risks: Vec::new(),
            undead_burn,
            fluid_generators: Vec::new(),
            copper_oxidation: Vec::new(),
            beacons: Vec::new(),
            conduits: Vec::new(),
            enchanting_tables: Vec::new(),
            warnings: Vec::new(),
        };
    }

    let has_daylight = (presence_bits & PB_DAYLIGHT) != 0;
    let has_crops = (presence_bits & PB_CROPS) != 0;
    let has_plants = (presence_bits & PB_PLANTS) != 0;
    let has_grass = (presence_bits & PB_GRASS) != 0;
    let has_ice = (presence_bits & PB_ICE) != 0;
    let has_lava = (presence_bits & PB_LAVA) != 0;
    let has_copper = (presence_bits & PB_COPPER) != 0;
    let has_beacon = (presence_bits & PB_BEACON) != 0;
    let has_conduit = (presence_bits & PB_CONDUIT) != 0;
    let has_enchanting = (presence_bits & PB_ENCHANTING) != 0;

    let total_spawnable_cells = spawn_cells.len();
    let interior_spawn_cells = total_spawnable_cells - leak_spawn_cells;

    let estimated_spawns_per_hour = apply_mobcap_saturation(raw_total_all);
    let (interior_spawns_per_hour, creeper_spawns_per_hour) = if interior_spawn_cells > 0 {
        (apply_mobcap_saturation(raw_total_int), apply_mobcap_saturation(raw_creeper_int))
    } else {
        (apply_mobcap_saturation(raw_total_all), apply_mobcap_saturation(raw_creeper_all))
    };

    let avg_heightmap_span = if total_spawnable_cells == 0 {
        0.0
    } else {
        hm_sum_all as f64 / total_spawnable_cells as f64
    };

    let mut daylight_detectors = Vec::new();
    let mut crops = Vec::new();
    let mut plants = Vec::new();
    let mut grass_spread = GrassSpreadSummary {
        active_grass_sources: 0,
        reachable_dirt_targets: 0,
        dying_grass_positions: Vec::new(),
    };
    let mut ice_melt_risks = Vec::new();
    let mut undead_burn = Vec::new();

    if let Some(ref light) = opt_light {
        if has_daylight {
            for (&pos, blk) in blocks {
                match blk {
                    Block::DaylightDetector { inverted, power } => {
                        let sl = light.sky_light_at(pos);
                        let expected = daylight_detector_signal(sl, env, *inverted);
                        daylight_detectors.push(DaylightCheck {
                            pos,
                            inverted: *inverted,
                            sky_light: sl,
                            expected_signal: expected,
                            current_power: *power,
                        });
                    }
                    Block::Custom { id, props, .. } if clean_id(id) == "daylight_detector" => {
                        let inverted = props.get("inverted").map(String::as_str) == Some("true");
                        let power = props
                            .get("power")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(0)
                            .min(15);
                        let sl = light.sky_light_at(pos);
                        let expected = daylight_detector_signal(sl, env, inverted);
                        daylight_detectors.push(DaylightCheck {
                            pos,
                            inverted,
                            sky_light: sl,
                            expected_signal: expected,
                            current_power: power,
                        });
                    }
                    _ => {}
                }
            }
        }
        if has_crops {
            for (&pos, blk) in blocks {
                if crop_kind_id(blk).is_some() {
                    crops.push(crop_growth_speed(blocks, pos, light));
                }
            }
        }
        if has_plants {
            plants = analyze_plants(blocks, light);
        }
        if has_grass {
            grass_spread = analyze_grass_spread(blocks, light);
        }
        if has_ice {
            ice_melt_risks = analyze_ice_melt(blocks, light);
        }
        if has_undead {
            for ent in &circuit.entities {
                if let EntityKind::Mob { mob_type, .. } = ent.kind {
                    if mob_type.is_undead_sun_burn() {
                        let bp = ent.block_pos();
                        let has_helmet = circuit
                            .entity_meta
                            .get(&ent.id)
                            .and_then(|m| m.helmet.as_ref())
                            .is_some();
                        undead_burn.push(UndeadBurnCheck {
                            entity_id: ent.id,
                            mob: mob_type.as_str().to_string(),
                            pos: bp,
                            burns: !has_helmet && undead_burns_in_sunlight(blocks, bp, light, env),
                        });
                    }
                }
            }
        }
    }

    let fluid_generators = if has_lava {
        detect_fluid_generators(blocks, env)
    } else {
        Vec::new()
    };
    let copper_oxidation = if has_copper {
        analyze_copper_oxidation(blocks)
    } else {
        Vec::new()
    };
    let beacons = if has_beacon {
        analyze_beacons(blocks, version)
    } else {
        Vec::new()
    };
    let conduits = if has_conduit {
        analyze_conduits(blocks, &circuit.waterlogged, version)
    } else {
        Vec::new()
    };
    let enchanting_tables = if has_enchanting {
        analyze_enchanting_tables(blocks, version)
    } else {
        Vec::new()
    };

    // Actionable summary warnings
    let mut warnings = Vec::new();
    if leak_spawn_cells > 0 {
        warnings.push(format!(
            "{} exterior/roof spawn leak cell(s) detected — spawn-proof with bottom slabs, carpets, buttons, or lights",
            leak_spawn_cells
        ));
    }
    if !ice_melt_risks.is_empty() {
        warnings.push(format!(
            "{} regular Ice block(s) have block_light >= 11 and will melt (swap to Packed/Blue Ice or move lights)",
            ice_melt_risks.len()
        ));
    }
    let bad_crops = crops.iter().filter(|c| !c.can_grow).count();
    if bad_crops > 0 {
        warnings.push(format!(
            "{} crop(s) cannot grow (missing farmland or effective light < 9)",
            bad_crops
        ));
    }
    let penalized_crops = crops.iter().filter(|c| c.can_grow && c.row_penalty_applied).count();
    if penalized_crops > 0 {
        warnings.push(format!(
            "{} crop(s) suffer 2x monoculture row/diagonal penalty (alternate crop rows to double growth speed)",
            penalized_crops
        ));
    }
    let obsidian_hazards = fluid_generators
        .iter()
        .filter(|g| g.consumes_lava_source)
        .count();
    if obsidian_hazards > 0 {
        warnings.push(format!(
            "{} fluid interaction(s) will consume a Lava source block (Obsidian/Basalt hazard)",
            obsidian_hazards
        ));
    }
    let stalled_copper = copper_oxidation
        .iter()
        .filter(|c| c.lower_stage_within_4 > 0)
        .count();
    if stalled_copper > 0 {
        warnings.push(format!(
            "{} copper block(s) stalled by less-oxidized copper within 4 Manhattan blocks",
            stalled_copper
        ));
    }
    if !grass_spread.dying_grass_positions.is_empty() {
        warnings.push(format!(
            "{} grass block(s) covered by opaque/water block and will revert to dirt",
            grass_spread.dying_grass_positions.len()
        ));
    }
    for bc in &beacons {
        if bc.level == 0 {
            warnings.push(format!(
                "Beacon at ({},{},{}) lacks a complete 3x3 mineral pyramid base (iron/gold/emerald/diamond/netherite)",
                bc.pos.x, bc.pos.y, bc.pos.z
            ));
        } else if !bc.beam_clear {
            warnings.push(format!(
                "Beacon at ({},{},{}) (level {}) has an opaque block obstructing its sky beam",
                bc.pos.x, bc.pos.y, bc.pos.z, bc.level
            ));
        }
    }
    for cd in &conduits {
        if !cd.active {
            warnings.push(format!(
                "Conduit at ({},{},{}) inactive (water_cube_ok={}, prismarine_frame={}/16+)",
                cd.pos.x, cd.pos.y, cd.pos.z, cd.water_cube_ok, cd.frame_blocks
            ));
        }
    }

    for et in &enchanting_tables {
        if !et.blocked_bookshelves.is_empty() {
            warnings.push(format!(
                "Enchanting Table at ({},{},{}) has {} bookshelf(ves) blocked by intervening gap block(s) (max_level={})",
                et.pos.x, et.pos.y, et.pos.z, et.blocked_bookshelves.len(), et.max_level
            ));
        }
    }

    WorldLogicReport {
        version,
        env: env.clone(),
        sky_darken,
        spawn_sky_darken,
        hostile_max_block_light: max_bl,
        total_spawnable_cells,
        interior_spawn_cells,
        leak_spawn_cells,
        creeper_only_cells,
        spider_allowed_cells,
        estimated_spawns_per_hour,
        interior_spawns_per_hour,
        creeper_spawns_per_hour,
        avg_heightmap_span,
        spawn_cells,
        daylight_detectors,
        crops,
        plants,
        grass_spread,
        ice_melt_risks,
        undead_burn,
        fluid_generators,
        copper_oxidation,
        beacons,
        conduits,
        enchanting_tables,
        warnings,
    }
}

/// Scalar & breakdown score for hill-climbing minimum-cost spawn-proofing (`optimize.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnProofScore {
    pub spawnable_dark_cells: usize,
    pub leak_cells: usize,
    pub proof_blocks_used: usize,
    pub light_sources_used: usize,
    /// Lower is strictly better: dark spawn cells dominate (`* 1000.0`), tie-broken by fewest proof blocks.
    pub scalar_cost: f64,
    pub is_spawn_proof: bool,
}

#[inline]
fn is_spawn_proofing_fixture(block: &Block) -> bool {
    if block_light_emission(block) >= 7 {
        return true;
    }
    match block {
        Block::Button { .. } | Block::PressurePlate { .. } => true,
        Block::Custom { id, props, .. } => {
            let clean = clean_id(id);
            clean == "carpet"
                || clean.ends_with("_carpet")
                || clean.ends_with("_button")
                || clean.ends_with("_pressure_plate")
                || (clean.ends_with("_slab")
                    && !matches!(
                        props.get("type").map(String::as_str),
                        Some("top") | Some("double")
                    ))
        }
        _ => false,
    }
}

/// Evaluate spawn-proofing completeness and minimal block cost for hill-climbing optimizers.
pub fn evaluate_spawn_proof(
    blocks: &BTreeMap<Pos, Block>,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> SpawnProofScore {
    let st = evaluate_spawns_fast(blocks, version, env);
    let scalar_cost = (st.total_cells as f64) * 1000.0
        + (st.proof_blocks_used as f64) * 2.0
        + (st.light_sources_used as f64);

    SpawnProofScore {
        spawnable_dark_cells: st.total_cells,
        leak_cells: st.leak_cells,
        proof_blocks_used: st.proof_blocks_used,
        light_sources_used: st.light_sources_used,
        scalar_cost,
        is_spawn_proof: st.total_cells == 0,
    }
}

/// Structured optimization score for mob farm & creeper-only farm synthesis/compaction.
#[derive(Debug, Clone, PartialEq)]
pub struct MobFarmScore {
    pub interior_spawn_cells: usize,
    pub creeper_only_cells: usize,
    pub spider_allowed_cells: usize,
    pub exterior_leak_cells: usize,
    pub estimated_spawns_per_hour: f64,
    pub creeper_spawns_per_hour: f64,
    pub avg_heightmap_span: f64,
    pub volume: u64,
    pub block_count: usize,
    /// Higher is strictly better for general mob farms.
    pub general_farm_score: f64,
    /// Higher is strictly better for creeper-only gunpowder farms.
    pub creeper_farm_score: f64,
}

/// Evaluate interior farm spawn rate, creeper-only rate, exterior roof leaks, heightmap `LC`
/// penalty, and build volume for hill-climbing mob farm optimizers.
pub fn evaluate_mob_farm(
    blocks: &BTreeMap<Pos, Block>,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> MobFarmScore {
    mob_farm_score_from_stats(&evaluate_spawns_fast(blocks, version, env))
}

fn mob_farm_score_from_stats(st: &FastSpawnStats) -> MobFarmScore {
    let general_farm_score = st.interior_spawns_per_hour
        - (st.leak_cells as f64) * 500.0
        - (st.volume as f64) * 0.05;
    let creeper_farm_score = st.creeper_spawns_per_hour
        - (st.leak_cells as f64) * 500.0
        - (st.spider_allowed_cells as f64) * 150.0
        - (st.volume as f64) * 0.05;

    MobFarmScore {
        interior_spawn_cells: st.interior_cells,
        creeper_only_cells: st.creeper_only_cells,
        spider_allowed_cells: st.spider_allowed_cells,
        exterior_leak_cells: st.leak_cells,
        estimated_spawns_per_hour: st.interior_spawns_per_hour,
        creeper_spawns_per_hour: st.creeper_spawns_per_hour,
        avg_heightmap_span: st.avg_interior_heightmap_span,
        volume: st.volume,
        block_count: st.block_count,
        general_farm_score,
        creeper_farm_score,
    }
}

/// Structured optimization score for crop plot layouts (`crop_layout` objective).
#[derive(Debug, Clone, PartialEq)]
pub struct CropLayoutScore {
    pub ripe_crops_per_hour: f64,
    pub planted_crops: usize,
    pub wheat_count: usize,
    pub carrot_count: usize,
    pub water_count: usize,
    pub empty_farmland_count: usize,
    pub hydrated_crops: usize,
    pub penalized_crops: usize,
}

/// Evaluate exact analytical ripe crops per hour using `crop_growth_speed` and `env.random_tick_speed`.
pub fn evaluate_crop_layout(
    blocks: &BTreeMap<Pos, Block>,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> CropLayoutScore {
    let light =
        compute_light_grid_with_water_opacity(blocks, env, version.rules().water_light_opacity);
    let rticks_per_hour = 72_000.0 * (env.random_tick_speed as f64) / 4096.0;

    let mut ripe_crops_per_hour = 0.0;
    let mut planted_crops = 0usize;
    let mut wheat_count = 0usize;
    let mut carrot_count = 0usize;
    let mut water_count = 0usize;
    let mut empty_farmland_count = 0usize;
    let mut hydrated_crops = 0usize;
    let mut penalized_crops = 0usize;

    for (&pos, blk) in blocks {
        if is_farmland(blk) {
            let above = pos.offset(Dir::Up);
            if blocks.get(&above).and_then(crop_kind_id).is_none()
                && blocks.get(&above).map(|b| b.is_air()).unwrap_or(true)
            {
                empty_farmland_count += 1;
            }
        } else if is_water_source_or_waterlogged(blk) {
            water_count += 1;
        }
        if let Some(kind) = crop_kind_id(blk) {
            let cc = crop_growth_speed(blocks, pos, &light);
            planted_crops += 1;
            if kind == "wheat" {
                wheat_count += 1;
            } else if kind == "carrots" {
                carrot_count += 1;
            }
            if cc.hydrated {
                hydrated_crops += 1;
            }
            if cc.row_penalty_applied {
                penalized_crops += 1;
            }
            let stages = if kind == "beetroots" { 3.0 } else { 7.0 };
            let beet_factor = if kind == "beetroots" { 2.0 / 3.0 } else { 1.0 };
            ripe_crops_per_hour +=
                cc.growth_chance_per_rtick * beet_factor * rticks_per_hour / stages;
        }
    }

    CropLayoutScore {
        ripe_crops_per_hour,
        planted_crops,
        wheat_count,
        carrot_count,
        water_count,
        empty_farmland_count,
        hydrated_crops,
        penalized_crops,
    }
}

/// Structured score for fewest-lanterns spawn-proofing (`min_lights` objective).
#[derive(Debug, Clone, PartialEq)]
pub struct MinLightsScore {
    pub spawnable_dark_cells: usize,
    pub lanterns_placed: usize,
    pub total_light_sources: usize,
    pub is_spawn_proof: bool,
}

/// Reusable, zero-allocation flat-grid incremental evaluator for `MobFarmScore`.
///
/// Updates per-voxel opacity, flags, column heightmap, active bounding box, and block counts
/// incrementally in O(1)/O(size_y) per block change, and floods light through the same padded
/// kernels as `evaluate_spawns_fast`. Matches `evaluate_mob_farm` on every configuration whose
/// blocks all satisfy `contains_pos`.
#[derive(Debug, Clone)]
pub struct IncrementalMobFarmEvaluator {
    min: Pos,
    max: Pos,
    size_x: usize,
    size_y: usize,
    size_z: usize,
    /// Strides of the grid with its 1-voxel sentinel border.
    stride_z: usize,
    stride_y: usize,
    env: WorldEnvironment,
    version: MinecraftVersion,
    water_opacity: u8,
    max_bl: u8,
    spawn_sky_darken: u8,
    has_sky_light: bool,
    want_ocean: bool,

    opacity: Vec<u8>,
    occ_id: Vec<u8>,
    emit: Vec<u8>,
    flags: Vec<u8>,
    non_air: Vec<u8>,
    is_water: Vec<u8>,
    col_highest_dy: Vec<i32>,
    count_x: Vec<usize>,
    count_y: Vec<usize>,
    count_z: Vec<usize>,
    partial_count_y: Vec<usize>,
    block_count: usize,
    emitter_count: usize,
    directional_count: usize,
    surfaces: Vec<usize>,
    surface_coords: Vec<Pos>,
    surface_pos: Vec<i32>, // index into `surfaces`, or -1 if not a surface

    block_light: Vec<u8>,
    sky_light: Vec<u8>,
    buckets: [Vec<u32>; 16],
    col_sky: Vec<u8>,
    col_down: Vec<u8>,
    sky_15_layer: Vec<u8>,
    sky_15_dims: (usize, usize),
    sky_dirty: bool,
    block_dirty: bool,
    /// Lowest layer the full evaluator would include. The empty layer right below is stamped opaque,
    /// because light cannot pass under the lowest layer of a build there either.
    bottom_dy: usize,
}

impl IncrementalMobFarmEvaluator {
    pub fn new(
        blocks: &BTreeMap<Pos, Block>,
        version: MinecraftVersion,
        env: &WorldEnvironment,
    ) -> Self {
        let mut bmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
        let mut bmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
        let mut any = false;
        for (&p, blk) in blocks {
            if blk.is_air() {
                continue;
            }
            any = true;
            bmin.x = bmin.x.min(p.x);
            bmin.y = bmin.y.min(p.y);
            bmin.z = bmin.z.min(p.z);
            bmax.x = bmax.x.max(p.x);
            bmax.y = bmax.y.max(p.y);
            bmax.z = bmax.z.max(p.z);
        }
        if !any {
            bmin = Pos::new(0, env.light_floor_y.unwrap_or(0), 0);
            bmax = bmin;
        }
        let fy = env.light_floor_y.unwrap_or(bmin.y);
        let min = Pos::new(bmin.x - 2, bmin.y.min(fy), bmin.z - 2);
        let max = Pos::new(bmax.x + 2, bmax.y + 4, bmax.z + 2);

        let size_x = (max.x - min.x + 1) as usize;
        let size_y = (max.y - min.y + 1) as usize;
        let size_z = (max.z - min.z + 1) as usize;
        let stride_z = size_x + 2;
        let stride_y = stride_z * (size_z + 2);
        let total = stride_y * (size_y + 2);
        let mut opacity = vec![0u8; total];
        stamp_opacity_border(&mut opacity, size_x + 2, size_y + 2, size_z + 2);

        let mut ev = Self {
            min,
            max,
            size_x,
            size_y,
            size_z,
            stride_z,
            stride_y,
            env: env.clone(),
            version,
            water_opacity: version.rules().water_light_opacity,
            max_bl: hostile_max_block_light(version),
            spawn_sky_darken: spawn_sky_darken_for_env(env),
            has_sky_light: env.dimension.has_sky_light(),
            want_ocean: env.ocean_monument && env.dimension == Dimension::Overworld,
            opacity,
            occ_id: vec![0u8; total],
            emit: vec![0u8; total],
            flags: vec![CF_AIR_DEFAULT; total],
            non_air: vec![0u8; total],
            is_water: vec![0u8; total],
            col_highest_dy: vec![-1i32; size_x * size_z],
            count_x: vec![0usize; size_x],
            count_y: vec![0usize; size_y],
            count_z: vec![0usize; size_z],
            partial_count_y: vec![0usize; size_y],
            block_count: 0,
            emitter_count: 0,
            directional_count: 0,
            surfaces: Vec::new(),
            surface_coords: Vec::new(),
            surface_pos: vec![-1i32; total],
            block_light: vec![0u8; total],
            sky_light: vec![0u8; total],
            buckets: Default::default(),
            col_sky: Vec::new(),
            col_down: Vec::new(),
            sky_15_layer: Vec::new(),
            sky_15_dims: (0, 0),
            sky_dirty: true,
            block_dirty: true,
            bottom_dy: 0,
        };

        for (&p, blk) in blocks {
            if !blk.is_air() {
                ev.set_block(p, blk);
            }
        }
        ev
    }

    /// May a block be placed here without leaving the room the spawn checks need around it?
    #[inline]
    pub fn contains_pos(&self, p: Pos) -> bool {
        p.x >= self.min.x + 2
            && p.x <= self.max.x - 2
            && p.y >= self.min.y
            && p.y <= self.max.y - 4
            && p.z >= self.min.z + 2
            && p.z <= self.max.z - 2
    }

    #[inline]
    fn idx_of(&self, p: Pos) -> usize {
        let dx = (p.x - self.min.x) as usize;
        let dy = (p.y - self.min.y) as usize;
        let dz = (p.z - self.min.z) as usize;
        (dy + 1) * self.stride_y + (dz + 1) * self.stride_z + (dx + 1)
    }

    #[inline]
    fn pos_of(&self, idx: usize) -> Pos {
        let ly = idx / self.stride_y;
        let rem = idx - ly * self.stride_y;
        let lz = rem / self.stride_z;
        let lx = rem - lz * self.stride_z;
        Pos::new(
            self.min.x + lx as i32 - 1,
            self.min.y + ly as i32 - 1,
            self.min.z + lz as i32 - 1,
        )
    }

    /// Update a single block cell incrementally. Positions outside `contains_pos` are ignored.
    pub fn set_block(&mut self, p: Pos, blk: &Block) {
        if !self.contains_pos(p) {
            debug_assert!(blk.is_air(), "{p:?} is outside the evaluator grid");
            return;
        }
        let idx = self.idx_of(p);
        let new_non_air: u8 = if blk.is_air() { 0 } else { 1 };
        let old_non_air = self.non_air[idx];
        if new_non_air == 0 && old_non_air == 0 {
            return;
        }
        let (new_op, new_oid, new_emit, new_flags, new_water) = if new_non_air == 0 {
            (0, 0, 0, CF_AIR_DEFAULT, 0)
        } else {
            let (op, emit, cf, oid) = classify_world_logic_block(blk, self.water_opacity);
            (op, oid, emit, cf, blk.is_water() as u8)
        };

        let dy_cell = (p.y - self.min.y) as usize;
        if old_non_air != new_non_air {
            self.non_air[idx] = new_non_air;
            let dx = (p.x - self.min.x) as usize;
            let dy = dy_cell;
            let dz = (p.z - self.min.z) as usize;
            let col = dz * self.size_x + dx;
            let dy_i = dy as i32;
            if new_non_air == 1 {
                self.block_count += 1;
                self.count_x[dx] += 1;
                self.count_y[dy] += 1;
                self.count_z[dz] += 1;
                if dy_i > self.col_highest_dy[col] {
                    self.col_highest_dy[col] = dy_i;
                }
            } else {
                self.block_count -= 1;
                self.count_x[dx] -= 1;
                self.count_y[dy] -= 1;
                self.count_z[dz] -= 1;
                if dy_i == self.col_highest_dy[col] {
                    self.col_highest_dy[col] = (0..dy)
                        .rev()
                        .find(|&yy| self.non_air[idx - (dy - yy) * self.stride_y] != 0)
                        .map_or(-1, |yy| yy as i32);
                }
            }
        }

        let old_emit = self.emit[idx];
        if old_emit != new_emit {
            self.emitter_count -= (old_emit > 0) as usize;
            self.emitter_count += (new_emit > 0) as usize;
            self.emit[idx] = new_emit;
            self.block_dirty = true;
        }
        let old_oid = self.occ_id[idx];
        if self.opacity[idx] != new_op || old_oid != new_oid {
            if (old_oid != 0) != (new_oid != 0) {
                if old_oid != 0 {
                    self.directional_count -= 1;
                    self.partial_count_y[dy_cell] -= 1;
                } else {
                    self.directional_count += 1;
                    self.partial_count_y[dy_cell] += 1;
                }
            }
            self.opacity[idx] = new_op;
            self.occ_id[idx] = new_oid;
            self.sky_dirty = true;
            self.block_dirty = true;
        }

        let old_surf = (self.flags[idx] & CF_SPAWN_SURF) != 0;
        let new_surf = (new_flags & CF_SPAWN_SURF) != 0;
        self.flags[idx] = new_flags;
        self.is_water[idx] = new_water;
        if old_surf != new_surf {
            if new_surf {
                self.surface_pos[idx] = self.surfaces.len() as i32;
                self.surfaces.push(idx);
                self.surface_coords.push(p.offset(Dir::Up));
            } else {
                let at = self.surface_pos[idx] as usize;
                let last_idx = self.surfaces.pop().unwrap();
                let last_pos = self.surface_coords.pop().unwrap();
                if at < self.surfaces.len() {
                    self.surfaces[at] = last_idx;
                    self.surface_coords[at] = last_pos;
                    self.surface_pos[last_idx] = at as i32;
                }
                self.surface_pos[idx] = -1;
            }
        }
    }

    fn active_bounds(&self) -> Option<(Pos, Pos)> {
        let span = |c: &[usize]| -> Option<(i32, i32)> {
            Some((
                c.iter().position(|&n| n > 0)? as i32,
                c.iter().rposition(|&n| n > 0)? as i32,
            ))
        };
        let (x0, x1) = span(&self.count_x)?;
        let (y0, y1) = span(&self.count_y)?;
        let (z0, z1) = span(&self.count_z)?;
        Some((self.min.add(x0, y0, z0), self.min.add(x1, y1, z1)))
    }

    /// Move the opaque layer under the build to just below `bottom_dy`.
    fn clip_bottom(&mut self, bottom_dy: usize) {
        if bottom_dy == self.bottom_dy {
            return;
        }
        for (layer, stamp) in [(self.bottom_dy, false), (bottom_dy, true)] {
            if layer == 0 {
                continue; // the grid's own border
            }
            for lz in 1..=self.size_z {
                for lx in 1..=self.size_x {
                    let idx = layer * self.stride_y + lz * self.stride_z + lx;
                    if self.non_air[idx] == 0 {
                        self.opacity[idx] = if stamp { 15 } else { 0 };
                    }
                }
            }
        }
        self.bottom_dy = bottom_dy;
        self.sky_dirty = true;
        self.block_dirty = true;
    }

    /// Bring both light grids up to date for a build whose lowest block is at `bmin_y`.
    fn refresh_light(&mut self, bmin_y: i32) {
        let bottom = self.env.light_floor_y.map_or(bmin_y, |fy| fy.min(bmin_y));
        self.clip_bottom((bottom - self.min.y).max(0) as usize);

        if self.block_dirty {
            self.block_light.fill(0);
            if self.emitter_count > 0 {
                let mut active = 0u16;
                for (idx, &em) in self.emit.iter().enumerate() {
                    if em > 0 {
                        self.block_light[idx] = em;
                        if em > 1 {
                            self.buckets[em as usize].push(idx as u32);
                            active |= 1u16 << em;
                        }
                    }
                }
                if self.directional_count > 0 {
                    run_light_bfs_padded_directional_inner::<false>(
                        &mut self.block_light,
                        &self.opacity,
                        &self.occ_id,
                        &mut self.buckets,
                        self.stride_z,
                        self.stride_y,
                        active,
                        None,
                    );
                } else {
                    run_light_bfs_padded_mask(
                        &mut self.block_light,
                        &self.opacity,
                        &mut self.buckets,
                        self.stride_z,
                        self.stride_y,
                        active,
                        None,
                    );
                }
            }
            self.block_dirty = false;
        }

        if self.sky_dirty {
            if self.has_sky_light {
                let top_non_air_ly = self.count_y.iter().rposition(|&c| c > 0).map_or(0, |dy| dy + 1);
                if self.directional_count > 0 {
                    let pmin_ly = self.partial_count_y.iter().position(|&c| c > 0).map_or(usize::MAX, |dy| dy + 1);
                    let pmax_ly = self.partial_count_y.iter().rposition(|&c| c > 0).map_or(0, |dy| dy + 1);
                    fill_sky_light_and_bfs_padded_directional(
                        &mut self.sky_light,
                        &self.opacity,
                        &self.occ_id,
                        &mut self.buckets,
                        &mut self.col_sky,
                        &mut self.col_down,
                        &mut self.sky_15_layer,
                        &mut self.sky_15_dims,
                        self.min.y,
                        self.env.light_floor_y,
                        top_non_air_ly,
                        pmin_ly,
                        pmax_ly,
                        self.size_x,
                        self.size_y,
                        self.size_z,
                    );
                } else {
                    fill_sky_light_and_bfs_padded(
                        &mut self.sky_light,
                        &self.opacity,
                        &mut self.buckets,
                        &mut self.col_sky,
                        &mut self.sky_15_layer,
                        &mut self.sky_15_dims,
                        self.min.y,
                        self.env.light_floor_y,
                        top_non_air_ly,
                        self.size_x,
                        self.size_y,
                        self.size_z,
                    );
                }
            }
            self.sky_dirty = false;
        }
    }

    /// Mobs that can spawn with their feet in cell `idx0` on top of surface `surf_idx` at block light
    /// `bl`, and whether the 3x3 ring around the feet stops spiders. Same rules as `evaluate_spawns_fast`.
    #[inline]
    fn spawn_mask_at_pos(&self, surf_idx: usize, pos: Pos, bl: u8) -> (u16, bool) {
        let idx0 = surf_idx + self.stride_y;
        let flags = &self.flags;
        if (flags[idx0] & CF_NON_BLOCKING) == 0 {
            return (0, false);
        }
        let magma = (flags[surf_idx] & CF_MAGMA_SURF) != 0;
        let sl_raw = self.sky_light[idx0];
        let sl_spawn = sl_raw.saturating_sub(self.spawn_sky_darken);
        let env = &self.env;
        if env.dimension == Dimension::Overworld
            && !env.slime_chunk
            && env.world_seed.is_none()
            && env.biome != Biome::Swamp
            && (magma || bl > self.max_bl || sl_spawn > 7)
        {
            return (0, false);
        }
        let (sy, sz) = (self.stride_y, self.stride_z);
        // `contains_pos` keeps four free layers above every block, so `idx0 + 3 * sy` is in the grid.
        let clearance = (clearance_16ths_at(flags, idx0, 0, 4, sy) as f64) * 0.0625;
        let ring = |base: usize| -> [u8; 8] {
            [
                flags[base - 1],
                flags[base + 1],
                flags[base - sz],
                flags[base + sz],
                flags[base - sz - 1],
                flags[base - sz + 1],
                flags[base + sz - 1],
                flags[base + sz + 1],
            ]
        };
        let spider_blocked = ring(idx0).iter().any(|f| f & CF_SPIDER_BLOCK != 0);
        let slime_3x3x3_ok = !(env.dimension == Dimension::Overworld
            && !magma
            && clearance >= 2.04
            && !spider_blocked
            && ((pos.y < 40 && (env.slime_chunk || env.world_seed.is_some()))
                || (env.biome == Biome::Swamp && (51..=69).contains(&pos.y) && bl <= 7 && env.moon_brightness() > 0.0)))
            || (1..=2usize).all(|k| {
                let base = idx0 + k * sy;
                (ring(base).iter().fold(flags[base], |a, f| a & f) & CF_NON_BLOCKING) != 0
            });
        let mut mask = spawn_mask_from_params(
            pos,
            magma,
            clearance,
            spider_blocked,
            slime_3x3x3_ok,
            bl,
            sl_spawn,
            sl_raw == 15,
            self.max_bl,
            self.version,
            env,
        );
        if env.dimension == Dimension::Nether && !magma && clearance >= 4.0 && !spider_blocked {
            let clear = (0..4usize).all(|k| {
                (0..5usize).all(|z| {
                    let row = idx0 + k * sy + z * sz - 2 * sz - 2;
                    flags[row..row + 5].iter().all(|f| f & CF_NON_BLOCKING != 0)
                })
            });
            if clear {
                mask |= MOB_GHAST;
            }
        }
        if (flags[idx0] & CF_WITHER_ROSE) != 0 {
            mask &= MOB_WITHER_SKELETON;
        }
        (mask, spider_blocked)
    }

    fn spawn_mask_at(&self, surf_idx: usize, bl: u8) -> (u16, bool) {
        let pos = self.pos_of(surf_idx + self.stride_y);
        self.spawn_mask_at_pos(surf_idx, pos, bl)
    }

    /// Water cells of an ocean monument that guardians spawn in: `(position, rate multiplier)`.
    fn ocean_spawn_cells(&self) -> Vec<(Pos, f64)> {
        if !self.want_ocean {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (idx, _) in self.is_water.iter().enumerate().filter(|(_, &w)| w != 0) {
            if self.is_water[idx + self.stride_y] == 0 {
                continue;
            }
            let pos = self.pos_of(idx);
            let zf = spawn_sphere_zone(pos, self.env.player_pos).rate_factor();
            if zf <= 0.0 {
                continue;
            }
            let open_sky = (idx + self.stride_y..self.non_air.len())
                .step_by(self.stride_y)
                .all(|i| self.non_air[i] == 0 || self.is_water[i] != 0);
            out.push((pos, zf * if open_sky { 0.05 } else { 1.0 }));
        }
        out
    }

    /// Evaluate exact `MobFarmScore` using incremental state and preallocated BFS buffers.
    pub fn evaluate(&mut self) -> MobFarmScore {
        let bounds = self.active_bounds();
        let (bmin, bmax) = bounds.unwrap_or((self.min, self.min));
        let volume = if bounds.is_some() {
            ((bmax.x - bmin.x + 1) as u64) * ((bmax.y - bmin.y + 1) as u64) * ((bmax.z - bmin.z + 1) as u64)
        } else {
            0
        };
        let floor_y = self.env.light_floor_y.unwrap_or(bmin.y);
        self.refresh_light(bmin.y);

        const BASE_FACTOR: f64 = (72_000.0 / 256.0) * 2.5;
        let mut interior_cells = 0usize;
        let mut leak_cells = 0usize;
        let mut creeper_only_cells = 0usize;
        let mut spider_allowed_cells = 0usize;
        let mut hm_sum = 0i64;
        let mut raw_total = 0.0;
        let mut raw_creeper = 0.0;

        for (si, &surf_idx) in self.surfaces.iter().enumerate() {
            let idx0 = surf_idx + self.stride_y;
            let pos = self.surface_coords[si];
            let (mask, spider_blocked) = self.spawn_mask_at_pos(surf_idx, pos, self.block_light[idx0]);
            if mask == 0 {
                continue;
            }
            let hm_y = self.heightmap_y(pos, floor_y);
            let heightmap_span = (hm_y - floor_y + 1).max(1);
            let on_outer_edge =
                pos.x == bmin.x || pos.x == bmax.x || pos.z == bmin.z || pos.z == bmax.z;
            if pos.y >= hm_y || (on_outer_edge && self.sky_light[idx0] >= 12) {
                leak_cells += 1;
                continue;
            }
            interior_cells += 1;
            hm_sum += heightmap_span as i64;
            creeper_only_cells += (mask == MOB_CREEPER) as usize;
            spider_allowed_cells += (!spider_blocked) as usize;
            let zf = spawn_sphere_zone(pos, self.env.player_pos).rate_factor();
            if zf > 0.0 {
                let cell_rate = BASE_FACTOR * zf / (heightmap_span as f64);
                raw_total += cell_rate;
                raw_creeper += cell_rate * creeper_weight_share_mask(mask);
            }
        }
        for (pos, rate) in self.ocean_spawn_cells() {
            let heightmap_span = (self.heightmap_y(pos, floor_y) - floor_y + 1).max(1);
            interior_cells += 1;
            hm_sum += heightmap_span as i64;
            raw_total += BASE_FACTOR * rate / (heightmap_span as f64);
        }

        mob_farm_score_from_stats(&FastSpawnStats {
            total_cells: interior_cells + leak_cells,
            interior_cells,
            leak_cells,
            creeper_only_cells,
            spider_allowed_cells,
            interior_spawns_per_hour: apply_mobcap_saturation(raw_total),
            creeper_spawns_per_hour: apply_mobcap_saturation(raw_creeper),
            avg_interior_heightmap_span: if interior_cells == 0 {
                0.0
            } else {
                hm_sum as f64 / interior_cells as f64
            },
            volume,
            block_count: self.block_count,
            proof_blocks_used: 0,
            light_sources_used: 0,
        })
    }

    #[inline]
    fn heightmap_y(&self, pos: Pos, floor_y: i32) -> i32 {
        let col = (pos.z - self.min.z) as usize * self.size_x + (pos.x - self.min.x) as usize;
        match self.col_highest_dy[col] {
            -1 => floor_y,
            top => (self.min.y + top + 1).max(floor_y),
        }
    }
}

/// Exact local-BFS light-superposition evaluator for `min_lights` (placing level-15, opacity-0
/// lanterns on air cells without modifying existing blocks).
///
/// A lantern has opacity 0, so any set of lanterns leaves the opacity grid and the sky light as they
/// are, and block light is the maximum over the lanterns. Mobs that ignore light (slimes, magma
/// cubes, ghasts) are only stopped by the space a lantern takes up, which is checked too.
#[derive(Debug, Clone)]
pub struct IncrementalLightCoverEvaluator {
    grid: IncrementalMobFarmEvaluator,
    dark_cells: Vec<Pos>,
    /// Surface below each dark cell. Ocean monument water cells come last and have none.
    dark_surf: Vec<u32>,
    dark_req_bl: Vec<u8>, // smallest block light that clears the cell, 16 if light alone never does
    dark_idx_at_voxel: Vec<i32>, // maps grid voxel index -> dark_cells index (or -1)
    min_req_bl: u8,
    lantern_flags: u8,
    // Reusable local-BFS scratch buffers (timestamped to avoid O(V) clears per lantern)
    stamp: Vec<u32>,
    cur_stamp: u32,
    local_light: Vec<u8>,
    buckets: [Vec<u32>; 16],
}

impl IncrementalLightCoverEvaluator {
    pub fn new(
        blocks: &BTreeMap<Pos, Block>,
        version: MinecraftVersion,
        env: &WorldEnvironment,
    ) -> Self {
        let mut grid = IncrementalMobFarmEvaluator::new(blocks, version, env);
        let bottom = grid.active_bounds().map_or(grid.min.y, |(bmin, _)| bmin.y);
        grid.refresh_light(bottom);
        let total = grid.flags.len();

        let mut dark_cells = Vec::new();
        let mut dark_surf = Vec::new();
        let mut dark_req_bl = Vec::new();
        let mut dark_idx_at_voxel = vec![-1i32; total];
        let mut min_req_bl = 15u8;
        for &surf in &grid.surfaces {
            let idx0 = surf + grid.stride_y;
            let bl = grid.block_light[idx0];
            let (mask, _) = grid.spawn_mask_at(surf, bl);
            if mask == 0 {
                continue;
            }
            let mut req = 16u8;
            let mut first_change = 15u8;
            for test_bl in (bl + 1..=15u8).rev() {
                let m = grid.spawn_mask_at(surf, test_bl).0;
                if m == 0 {
                    req = test_bl;
                }
                if m != mask {
                    first_change = test_bl;
                }
            }
            min_req_bl = min_req_bl.min(first_change);
            dark_idx_at_voxel[idx0] = dark_cells.len() as i32;
            dark_cells.push(grid.pos_of(idx0));
            dark_surf.push(surf as u32);
            dark_req_bl.push(req);
        }
        dark_cells.extend(grid.ocean_spawn_cells().into_iter().map(|(p, _)| p));
        dark_req_bl.resize(dark_cells.len(), 16);

        Self {
            grid,
            dark_cells,
            dark_surf,
            dark_req_bl,
            dark_idx_at_voxel,
            min_req_bl: min_req_bl.max(1),
            lantern_flags: encode_cell_flags(&Block::custom("lantern", BTreeMap::new())),
            stamp: vec![0u32; total],
            cur_stamp: 0,
            local_light: vec![0u8; total],
            buckets: Default::default(),
        }
    }

    pub fn dark_cell_count(&self) -> usize {
        self.dark_cells.len()
    }

    pub fn dark_cells(&self) -> &[Pos] {
        &self.dark_cells
    }

    /// Wave 20 Perf P0.4: Monomorphized local lantern BFS skipping `OCC_LUT` on non-partial builds
    /// and gating bucket pushes on `nl > min_req.max(1)` (~40% fewer pushes!).
    fn flood_lantern_inner<const DIRECTIONAL: bool>(&mut self, start: usize) -> Vec<u32> {
        self.cur_stamp = self.cur_stamp.wrapping_add(1);
        if self.cur_stamp == 0 {
            self.stamp.fill(0);
            self.cur_stamp = 1;
        }
        let st = self.cur_stamp;
        let (sz, sy) = (self.grid.stride_z, self.grid.stride_y);
        let min_req = self.min_req_bl;
        let push_min = min_req.max(1);
        for b in &mut self.buckets[(push_min as usize + 1)..=15] {
            b.clear();
        }
        self.stamp[start] = st;
        self.local_light[start] = 15;
        self.buckets[15].push(start as u32);
        let mut reached = Vec::new();
        if self.dark_idx_at_voxel[start] >= 0 {
            reached.push(self.dark_idx_at_voxel[start] as u32);
        }
        for level in ((push_min + 1)..=15u8).rev() {
            while let Some(u) = self.buckets[level as usize].pop() {
                let u = u as usize;
                if self.local_light[u] != level {
                    continue;
                }
                let oid_u = if DIRECTIONAL { self.grid.occ_id[u] } else { 0 };
                let occ_u = if DIRECTIONAL && oid_u != 0 { OCC_LUT[oid_u as usize] } else { 0 };
                for (v, su, sv) in [
                    (u - 1, OCC_WEST_SHIFT, OCC_EAST_SHIFT),
                    (u + 1, OCC_EAST_SHIFT, OCC_WEST_SHIFT),
                    (u - sz, OCC_NORTH_SHIFT, OCC_SOUTH_SHIFT),
                    (u + sz, OCC_SOUTH_SHIFT, OCC_NORTH_SHIFT),
                    (u - sy, OCC_DOWN_SHIFT, OCC_UP_SHIFT),
                    (u + sy, OCC_UP_SHIFT, OCC_DOWN_SHIFT),
                ] {
                    let op = self.grid.opacity[v];
                    let nl = level.saturating_sub(op.max(1));
                    let first = self.stamp[v] != st;
                    if nl < min_req || (!first && nl <= self.local_light[v]) {
                        continue;
                    }
                    if DIRECTIONAL {
                        let oid_v = self.grid.occ_id[v];
                        if (oid_u | oid_v) != 0
                            && (((occ_u >> su) | (OCC_LUT[oid_v as usize] >> sv)) & 0xF) == 0xF
                        {
                            continue;
                        }
                    }
                    self.stamp[v] = st;
                    self.local_light[v] = nl;
                    if first && self.dark_idx_at_voxel[v] >= 0 {
                        reached.push(self.dark_idx_at_voxel[v] as u32);
                    }
                    if nl > push_min {
                        self.buckets[nl as usize].push(v as u32);
                    }
                }
            }
        }
        reached
    }

    #[inline]
    fn flood_lantern(&mut self, start: usize) -> Vec<u32> {
        if self.grid.directional_count > 0 {
            self.flood_lantern_inner::<true>(start)
        } else {
            self.flood_lantern_inner::<false>(start)
        }
    }

    /// Dark cells so close to `spot` that a lantern there takes up space the mobs need.
    fn cells_near(&self, spot: Pos) -> Vec<u32> {
        let mut out = Vec::new();
        for dy in -3..=0 {
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let p = spot.add(dx, dy, dz);
                    if self.grid.contains_pos(p) || self.grid.contains_pos(p.offset(Dir::Down)) {
                        let d = self.dark_idx_at_voxel[self.grid.idx_of(p)];
                        if d >= 0 {
                            out.push(d as u32);
                        }
                    }
                }
            }
        }
        out
    }

    fn in_grid(&self, p: Pos) -> bool {
        let (a, b) = (self.grid.min, self.grid.max);
        p.x >= a.x && p.x <= b.x && p.y >= a.y && p.y <= b.y && p.z >= a.z && p.z <= b.z
    }

    /// Compute the exact list of dark cell indices covered by placing one level-15 lantern at `spot`.
    pub fn covered_by_lantern(&mut self, spot: Pos) -> Vec<u32> {
        if self.dark_cells.is_empty() || !self.in_grid(spot) {
            return Vec::new();
        }
        let start = self.grid.idx_of(spot);
        let mut covered = self.flood_lantern(start);
        covered.retain(|&d| {
            let v = self.dark_surf[d as usize] as usize + self.grid.stride_y;
            self.local_light[v] >= self.dark_req_bl[d as usize]
        });
        let near = self.cells_near(spot);
        if !near.is_empty() {
            let old = std::mem::replace(&mut self.grid.flags[start], self.lantern_flags);
            for d in near {
                let surf = self.dark_surf[d as usize] as usize;
                let v = surf + self.grid.stride_y;
                let own = if self.stamp[v] == self.cur_stamp { self.local_light[v] } else { 0 };
                let bl = own.max(self.grid.block_light[v]);
                if !covered.contains(&d) && self.grid.spawn_mask_at(surf, bl).0 == 0 {
                    covered.push(d);
                }
            }
            self.grid.flags[start] = old;
        }
        covered
    }

    /// Evaluate exact remaining dark spawnable cells when placing lanterns at `lanterns`
    /// (verified in tests against full `evaluate_spawn_proof` recompute).
    pub fn evaluate_lanterns(&mut self, lanterns: &[Pos]) -> usize {
        let sy = self.grid.stride_y;
        let mut bl: Vec<u8> =
            self.dark_surf.iter().map(|&s| self.grid.block_light[s as usize + sy]).collect();
        let mut old_flags = Vec::with_capacity(lanterns.len());
        for &p in lanterns {
            if !self.in_grid(p) {
                continue;
            }
            let start = self.grid.idx_of(p);
            for d in self.flood_lantern(start) {
                let v = self.dark_surf[d as usize] as usize + sy;
                bl[d as usize] = bl[d as usize].max(self.local_light[v]);
            }
            old_flags.push((start, self.grid.flags[start]));
            self.grid.flags[start] = self.lantern_flags;
        }
        let lit = (0..self.dark_surf.len())
            .filter(|&d| self.grid.spawn_mask_at(self.dark_surf[d] as usize, bl[d]).0 == 0)
            .count();
        for (i, f) in old_flags.into_iter().rev() {
            self.grid.flags[i] = f;
        }
        self.dark_cells.len() - lit
    }
}

// ============================================================================
// 6. ZERO-DEPENDENCY JSON SERIALIZATION (MATCHING engine/src/json.rs)
// ============================================================================

/// Parse `WorldEnvironment` from a JSON object (missing fields fall back to defaults).
pub fn env_from_json(j: &Json) -> WorldEnvironment {
    let mut env = WorldEnvironment::default();
    if let Some(t) = j.get("time_of_day").and_then(Json::as_u64) {
        env.time_of_day = (t % 24000) as u32;
    }
    if let Some(w) = j
        .get("weather")
        .and_then(Json::as_str)
        .and_then(Weather::from_str)
    {
        env.weather = w;
    }
    if let Some(d) = j
        .get("dimension")
        .and_then(Json::as_str)
        .and_then(Dimension::from_str)
    {
        env.dimension = d;
    }
    if let Some(pp) = j.get("player_pos") {
        if let Ok(v) = vec3_from_json(pp) {
            env.player_pos = Some(v);
        }
    }
    if let Some(sc) = j.get("slime_chunk").and_then(Json::as_bool) {
        env.slime_chunk = sc;
    }
    if let Some(nf) = j.get("nether_fortress").and_then(Json::as_bool) {
        env.nether_fortress = nf;
    }
    if let Some(om) = j.get("ocean_monument").and_then(Json::as_bool) {
        env.ocean_monument = om;
    }
    if let Some(fy) = j.get("light_floor_y").and_then(Json::as_i64) {
        env.light_floor_y = Some(fy as i32);
    }
    if let Some(rts) = j.get("random_tick_speed").and_then(Json::as_u64) {
        env.random_tick_speed = rts.min(4096) as u32;
    }
    if let Some(ms) = j.get("minecart_max_speed").and_then(Json::as_f64) {
        env.minecart_max_speed = Some(ms.clamp(1.0, 1000.0));
    }
    if let Some(mbe) = j
        .get("movable_block_entities")
        .or_else(|| j.get("movableBlockEntities"))
        .and_then(Json::as_bool)
    {
        env.movable_block_entities = Some(mbe);
    }
    if let Some(ws) = j
        .get("world_seed")
        .or_else(|| j.get("worldSeed"))
        .and_then(Json::as_i64)
    {
        env.world_seed = Some(ws);
    }
    if let Some(sn) = j.get("snowy").and_then(Json::as_bool) {
        env.snowy = sn;
    }
    if let Some(diff) = j.get("difficulty").and_then(Json::as_str) {
        let d = diff.to_ascii_lowercase();
        if matches!(d.as_str(), "peaceful" | "easy" | "normal" | "hard") {
            env.difficulty = match d.as_str() {
                "peaceful" => std::borrow::Cow::Borrowed("peaceful"),
                "easy" => std::borrow::Cow::Borrowed("easy"),
                "normal" => std::borrow::Cow::Borrowed("normal"),
                _ => std::borrow::Cow::Borrowed("hard"),
            };
        }
    }
    if let Some(pga) = j.get("player_gold_armor").and_then(Json::as_bool) {
        env.player_gold_armor = pga;
    }
    if let Some(b) = j.get("biome").and_then(Json::as_str).and_then(Biome::from_str) {
        env.biome = b;
    }
    if let Some(mp) = j.get("moon_phase").and_then(Json::as_u64) {
        env.moon_phase = (mp & 7) as u8;
    }
    if let Some(wh) = j.get("witch_hut").and_then(Json::as_bool) {
        env.witch_hut = wh;
    }
    if let Some(po) = j.get("pillager_outpost").and_then(Json::as_bool) {
        env.pillager_outpost = po;
    }
    if let Some(ra) = j.get("raid_active").and_then(Json::as_bool) {
        env.raid_active = ra;
    }
    if let Some(ts) = j.get("trader_spawning").and_then(Json::as_bool) {
        env.trader_spawning = ts;
    }
    env
}

pub fn env_to_json(env: &WorldEnvironment) -> Json {
    let mut o = Json::obj();
    o.insert("time_of_day", Json::Num(env.time_of_day as f64));
    o.insert("weather", Json::Str(env.weather.as_str().to_string()));
    o.insert("dimension", Json::Str(env.dimension.as_str().to_string()));
    o.insert(
        "player_pos",
        match env.player_pos {
            Some(p) => vec3_to_json(p),
            None => Json::Null,
        },
    );
    o.insert("slime_chunk", Json::Bool(env.slime_chunk));
    o.insert("nether_fortress", Json::Bool(env.nether_fortress));
    o.insert("ocean_monument", Json::Bool(env.ocean_monument));
    o.insert(
        "light_floor_y",
        match env.light_floor_y {
            Some(y) => Json::Num(y as f64),
            None => Json::Null,
        },
    );
    o.insert("random_tick_speed", Json::Num(env.random_tick_speed as f64));
    if let Some(ms) = env.minecart_max_speed {
        o.insert("minecart_max_speed", Json::Num(ms));
    }
    if let Some(mbe) = env.movable_block_entities {
        o.insert("movable_block_entities", Json::Bool(mbe));
    }
    if let Some(ws) = env.world_seed {
        o.insert("world_seed", Json::Num(ws as f64));
    }
    if env.snowy {
        o.insert("snowy", Json::Bool(true));
    }
    if env.difficulty.as_ref() != "normal" {
        o.insert("difficulty", Json::Str(env.difficulty.to_string()));
    }
    if env.player_gold_armor {
        o.insert("player_gold_armor", Json::Bool(true));
    }
    if env.biome != Biome::Plains {
        o.insert("biome", Json::Str(env.biome.as_str().to_string()));
    }
    if env.moon_phase != 0 {
        o.insert("moon_phase", Json::Num(env.moon_phase as f64));
    }
    if env.witch_hut {
        o.insert("witch_hut", Json::Bool(true));
    }
    if env.pillager_outpost {
        o.insert("pillager_outpost", Json::Bool(true));
    }
    if env.raid_active {
        o.insert("raid_active", Json::Bool(true));
    }
    if env.trader_spawning {
        o.insert("trader_spawning", Json::Bool(true));
    }
    o
}

pub fn spawn_proof_score_to_json(score: &SpawnProofScore) -> Json {
    let mut o = Json::obj();
    o.insert(
        "spawnable_dark_cells",
        Json::Num(score.spawnable_dark_cells as f64),
    );
    o.insert("leak_cells", Json::Num(score.leak_cells as f64));
    o.insert(
        "proof_blocks_used",
        Json::Num(score.proof_blocks_used as f64),
    );
    o.insert(
        "light_sources_used",
        Json::Num(score.light_sources_used as f64),
    );
    o.insert("scalar_cost", Json::Num(score.scalar_cost));
    o.insert("is_spawn_proof", Json::Bool(score.is_spawn_proof));
    o
}

pub fn mob_farm_score_to_json(score: &MobFarmScore) -> Json {
    let mut o = Json::obj();
    o.insert(
        "interior_spawn_cells",
        Json::Num(score.interior_spawn_cells as f64),
    );
    o.insert(
        "creeper_only_cells",
        Json::Num(score.creeper_only_cells as f64),
    );
    o.insert(
        "spider_allowed_cells",
        Json::Num(score.spider_allowed_cells as f64),
    );
    o.insert(
        "exterior_leak_cells",
        Json::Num(score.exterior_leak_cells as f64),
    );
    o.insert(
        "estimated_spawns_per_hour",
        Json::Num(score.estimated_spawns_per_hour),
    );
    o.insert(
        "creeper_spawns_per_hour",
        Json::Num(score.creeper_spawns_per_hour),
    );
    o.insert("avg_heightmap_span", Json::Num(score.avg_heightmap_span));
    o.insert("volume", Json::Num(score.volume as f64));
    o.insert("block_count", Json::Num(score.block_count as f64));
    o.insert("general_farm_score", Json::Num(score.general_farm_score));
    o.insert("creeper_farm_score", Json::Num(score.creeper_farm_score));
    o
}

pub fn crop_layout_score_to_json(score: &CropLayoutScore) -> Json {
    let mut o = Json::obj();
    o.insert("ripe_crops_per_hour", Json::Num(score.ripe_crops_per_hour));
    o.insert("planted_crops", Json::Num(score.planted_crops as f64));
    o.insert("wheat_count", Json::Num(score.wheat_count as f64));
    o.insert("carrot_count", Json::Num(score.carrot_count as f64));
    o.insert("water_count", Json::Num(score.water_count as f64));
    o.insert(
        "empty_farmland_count",
        Json::Num(score.empty_farmland_count as f64),
    );
    o.insert("hydrated_crops", Json::Num(score.hydrated_crops as f64));
    o.insert("penalized_crops", Json::Num(score.penalized_crops as f64));
    o
}

pub fn min_lights_score_to_json(score: &MinLightsScore) -> Json {
    let mut o = Json::obj();
    o.insert(
        "spawnable_dark_cells",
        Json::Num(score.spawnable_dark_cells as f64),
    );
    o.insert("lanterns_placed", Json::Num(score.lanterns_placed as f64));
    o.insert(
        "total_light_sources",
        Json::Num(score.total_light_sources as f64),
    );
    o.insert("is_spawn_proof", Json::Bool(score.is_spawn_proof));
    o
}

/// Convert `WorldLogicReport` to a structured `crate::json::Json` tree (for direct `rpc.rs` responses).
pub fn report_to_json_value(report: &WorldLogicReport) -> Json {
    let mut o = Json::obj();
    o.insert("version", Json::Str(report.version.as_str().to_string()));
    o.insert("env", env_to_json(&report.env));
    o.insert("sky_darken", Json::Num(report.sky_darken as f64));
    o.insert("spawn_sky_darken", Json::Num(report.spawn_sky_darken as f64));
    o.insert(
        "hostile_max_block_light",
        Json::Num(report.hostile_max_block_light as f64),
    );
    o.insert(
        "total_spawnable_cells",
        Json::Num(report.total_spawnable_cells as f64),
    );
    o.insert(
        "interior_spawn_cells",
        Json::Num(report.interior_spawn_cells as f64),
    );
    o.insert("leak_spawn_cells", Json::Num(report.leak_spawn_cells as f64));
    o.insert(
        "creeper_only_cells",
        Json::Num(report.creeper_only_cells as f64),
    );
    o.insert(
        "spider_allowed_cells",
        Json::Num(report.spider_allowed_cells as f64),
    );
    o.insert(
        "estimated_spawns_per_hour",
        Json::Num(report.estimated_spawns_per_hour),
    );
    o.insert(
        "interior_spawns_per_hour",
        Json::Num(report.interior_spawns_per_hour),
    );
    o.insert(
        "creeper_spawns_per_hour",
        Json::Num(report.creeper_spawns_per_hour),
    );
    o.insert("avg_heightmap_span", Json::Num(report.avg_heightmap_span));

    o.insert(
        "spawn_cells",
        Json::Arr(
            report
                .spawn_cells
                .iter()
                .map(|c| {
                    let mut co = Json::obj();
                    co.insert("pos", pos_to_json(c.pos));
                    co.insert("block_light", Json::Num(c.block_light as f64));
                    co.insert("sky_light", Json::Num(c.sky_light as f64));
                    co.insert(
                        "internal_sky_light",
                        Json::Num(c.internal_sky_light as f64),
                    );
                    co.insert(
                        "spawn_classes",
                        Json::Arr(
                            c.spawn_classes
                                .iter()
                                .map(|&s| Json::Str(s.to_string()))
                                .collect(),
                        ),
                    );
                    co.insert("clearance_h", Json::Num(c.clearance_h));
                    co.insert("spider_allowed", Json::Bool(c.spider_allowed));
                    co.insert("zone", Json::Str(c.zone.as_str().to_string()));
                    co.insert("is_leak", Json::Bool(c.is_leak));
                    co.insert("heightmap_span", Json::Num(c.heightmap_span as f64));
                    co.insert("suggested_fix", Json::Str(c.suggested_fix.to_string()));
                    co
                })
                .collect(),
        ),
    );

    o.insert(
        "daylight_detectors",
        Json::Arr(
            report
                .daylight_detectors
                .iter()
                .map(|d| {
                    let mut dm = Json::obj();
                    dm.insert("pos", pos_to_json(d.pos));
                    dm.insert("inverted", Json::Bool(d.inverted));
                    dm.insert("sky_light", Json::Num(d.sky_light as f64));
                    dm.insert("expected_signal", Json::Num(d.expected_signal as f64));
                    dm.insert("current_power", Json::Num(d.current_power as f64));
                    dm
                })
                .collect(),
        ),
    );

    o.insert(
        "crops",
        Json::Arr(
            report
                .crops
                .iter()
                .map(|c| {
                    let mut cm = Json::obj();
                    cm.insert("pos", pos_to_json(c.pos));
                    cm.insert("crop", Json::Str(c.crop.clone()));
                    cm.insert("on_farmland", Json::Bool(c.on_farmland));
                    cm.insert("hydrated", Json::Bool(c.hydrated));
                    cm.insert("light_level", Json::Num(c.light_level as f64));
                    cm.insert("can_grow", Json::Bool(c.can_grow));
                    cm.insert("row_penalty_applied", Json::Bool(c.row_penalty_applied));
                    cm.insert("growth_speed", Json::Num(c.growth_speed));
                    cm.insert(
                        "growth_chance_per_rtick",
                        Json::Num(c.growth_chance_per_rtick),
                    );
                    cm.insert("note", Json::Str(c.note.clone()));
                    cm
                })
                .collect(),
        ),
    );

    o.insert(
        "plants",
        Json::Arr(
            report
                .plants
                .iter()
                .map(|p| {
                    let mut pm = Json::obj();
                    pm.insert("pos", pos_to_json(p.pos));
                    pm.insert("plant", Json::Str(p.plant.clone()));
                    pm.insert("valid_placement", Json::Bool(p.valid_placement));
                    pm.insert("can_grow", Json::Bool(p.can_grow));
                    pm.insert(
                        "auto_harvester_detected",
                        Json::Bool(p.auto_harvester_detected),
                    );
                    pm.insert("note", Json::Str(p.note.clone()));
                    pm
                })
                .collect(),
        ),
    );

    let mut gs = Json::obj();
    gs.insert(
        "active_grass_sources",
        Json::Num(report.grass_spread.active_grass_sources as f64),
    );
    gs.insert(
        "reachable_dirt_targets",
        Json::Num(report.grass_spread.reachable_dirt_targets as f64),
    );
    gs.insert(
        "dying_grass_positions",
        Json::Arr(
            report
                .grass_spread
                .dying_grass_positions
                .iter()
                .map(|&p| pos_to_json(p))
                .collect(),
        ),
    );
    o.insert("grass_spread", gs);

    o.insert(
        "ice_melt_risks",
        Json::Arr(
            report
                .ice_melt_risks
                .iter()
                .map(|r| {
                    let mut rm = Json::obj();
                    rm.insert("pos", pos_to_json(r.pos));
                    rm.insert("block_light", Json::Num(r.block_light as f64));
                    rm
                })
                .collect(),
        ),
    );

    o.insert(
        "undead_burn",
        Json::Arr(
            report
                .undead_burn
                .iter()
                .map(|u| {
                    let mut um = Json::obj();
                    um.insert("entity_id", Json::Num(u.entity_id as f64));
                    um.insert("mob", Json::Str(u.mob.clone()));
                    um.insert("pos", pos_to_json(u.pos));
                    um.insert("burns", Json::Bool(u.burns));
                    um
                })
                .collect(),
        ),
    );

    o.insert(
        "fluid_generators",
        Json::Arr(
            report
                .fluid_generators
                .iter()
                .map(|g| {
                    let mut gm = Json::obj();
                    gm.insert("pos", pos_to_json(g.pos));
                    gm.insert("product", Json::Str(g.product.as_str().to_string()));
                    gm.insert("consumes_lava_source", Json::Bool(g.consumes_lava_source));
                    gm.insert("note", Json::Str(g.note.clone()));
                    gm
                })
                .collect(),
        ),
    );

    o.insert(
        "copper_oxidation",
        Json::Arr(
            report
                .copper_oxidation
                .iter()
                .map(|c| {
                    let mut cm = Json::obj();
                    cm.insert("pos", pos_to_json(c.pos));
                    cm.insert("stage", Json::Num(c.stage as f64));
                    cm.insert(
                        "lower_stage_within_4",
                        Json::Num(c.lower_stage_within_4 as f64),
                    );
                    cm.insert(
                        "same_stage_within_4",
                        Json::Num(c.same_stage_within_4 as f64),
                    );
                    cm.insert(
                        "higher_stage_within_4",
                        Json::Num(c.higher_stage_within_4 as f64),
                    );
                    cm.insert("speed_multiplier", Json::Num(c.speed_multiplier));
                    cm.insert("optimally_spaced", Json::Bool(c.optimally_spaced));
                    cm
                })
                .collect(),
        ),
    );

    o.insert(
        "beacons",
        Json::Arr(
            report
                .beacons
                .iter()
                .map(|b| {
                    let mut bm = Json::obj();
                    bm.insert("pos", pos_to_json(b.pos));
                    bm.insert("level", Json::Num(b.level as f64));
                    bm.insert("beam_clear", Json::Bool(b.beam_clear));
                    if let Some(ref t) = b.tint {
                        bm.insert("tint", Json::Str(t.clone()));
                    }
                    bm.insert("range", Json::Num(b.range as f64));
                    bm.insert("effect_duration_gt", Json::Num(b.effect_duration_gt as f64));
                    bm.insert("valid_base_blocks", Json::Num(b.valid_base_blocks as f64));
                    bm
                })
                .collect(),
        ),
    );
    o.insert(
        "conduits",
        Json::Arr(
            report
                .conduits
                .iter()
                .map(|c| {
                    let mut cm = Json::obj();
                    cm.insert("pos", pos_to_json(c.pos));
                    cm.insert("water_cube_ok", Json::Bool(c.water_cube_ok));
                    cm.insert("frame_blocks", Json::Num(c.frame_blocks as f64));
                    cm.insert("active", Json::Bool(c.active));
                    cm.insert("range", Json::Num(c.range as f64));
                    cm.insert("attacks_hostiles", Json::Bool(c.attacks_hostiles));
                    cm
                })
                .collect(),
        ),
    );
    o.insert(
        "enchanting_tables",
        Json::Arr(
            report
                .enchanting_tables
                .iter()
                .map(|et| {
                    let mut em = Json::obj();
                    em.insert("pos", pos_to_json(et.pos));
                    em.insert("valid_bookshelves", Json::Num(et.valid_bookshelves as f64));
                    em.insert("effective_bookshelves", Json::Num(et.effective_bookshelves as f64));
                    em.insert("max_level", Json::Num(et.max_level as f64));
                    em.insert(
                        "slot_max_levels",
                        Json::Arr(et.slot_max_levels.iter().map(|&v| Json::Num(v as f64)).collect()),
                    );
                    em.insert(
                        "blocked_bookshelves",
                        Json::Arr(et.blocked_bookshelves.iter().map(|&p| pos_to_json(p)).collect()),
                    );
                    em.insert(
                        "blocking_positions",
                        Json::Arr(et.blocking_positions.iter().map(|&p| pos_to_json(p)).collect()),
                    );
                    em
                })
                .collect(),
        ),
    );
    o.insert(
        "warnings",
        Json::Arr(report.warnings.iter().map(|w| Json::Str(w.clone())).collect()),
    );

    o
}

/// Serialize `WorldLogicReport` directly to a compact JSON string.
pub fn report_to_json(report: &WorldLogicReport) -> String {
    report_to_json_value(report).to_json_string()
}

// ============================================================================
// 7. UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MobKind;

    fn custom_block(id: &str, pairs: &[(&str, &str)]) -> Block {
        let mut props = BTreeMap::new();
        for &(k, v) in pairs {
            props.insert(k.to_string(), v.to_string());
        }
        Block::custom(id, props)
    }

    /// Helper: build an enclosed dark room from `(0,0,0)` to `(w, roof_y, d)`
    /// with solid stone floor/walls and configurable roof block.
    fn build_dark_room(w: i32, roof_y: i32, d: i32, roof_block: Block) -> BTreeMap<Pos, Block> {
        let mut blocks = BTreeMap::new();
        for x in 0..=w {
            for z in 0..=d {
                blocks.insert(Pos::new(x, 0, z), Block::solid_mat(Material::Cobblestone));
                blocks.insert(Pos::new(x, roof_y, z), roof_block.clone());
            }
        }
        for y in 1..roof_y {
            for x in 0..=w {
                blocks.insert(Pos::new(x, y, 0), Block::solid_mat(Material::Cobblestone));
                blocks.insert(Pos::new(x, y, d), Block::solid_mat(Material::Cobblestone));
            }
            for z in 1..d {
                blocks.insert(Pos::new(0, y, z), Block::solid_mat(Material::Cobblestone));
                blocks.insert(Pos::new(w, y, z), Block::solid_mat(Material::Cobblestone));
            }
        }
        blocks
    }

    #[test]
    fn test_block_light_attenuation_tinted_glass_and_water_leaves() {
        // 1. Glowstone emits 15 and attenuates 15 -> 14 -> 13 -> ... -> 1 -> 0 along corridor
        let mut blocks = BTreeMap::new();
        for x in 0..=16 {
            blocks.insert(Pos::new(x, 0, 0), Block::solid());
        }
        blocks.insert(Pos::new(0, 1, 0), Block::Glowstone);

        let env = WorldEnvironment::default();
        let grid = compute_light_grid(&blocks, &env);
        assert_eq!(grid.block_light_at(Pos::new(0, 1, 0)), 15);
        for d in 1..=15 {
            assert_eq!(
                grid.block_light_at(Pos::new(d, 1, 0)),
                (15 - d) as u8,
                "Expected block light {} at distance {}",
                15 - d,
                d
            );
        }
        assert_eq!(grid.block_light_at(Pos::new(16, 1, 0)), 0);

        // 2. Tinted Glass (opacity 15) MUST completely block both block light AND sky light!
        let mut room = build_dark_room(4, 3, 4, Block::solid_mat(Material::TintedGlass));
        room.insert(Pos::new(0, 1, 2), Block::Glowstone);
        // Wall of tinted glass at x=1 separating Glowstone from interior x=2
        for y in 1..3 {
            for z in 1..4 {
                room.insert(Pos::new(1, y, z), Block::solid_mat(Material::TintedGlass));
            }
        }
        let tgrid = compute_light_grid(&room, &env);
        assert_eq!(block_light_opacity(&Block::solid_mat(Material::TintedGlass)), 15);
        assert_eq!(tgrid.block_light_at(Pos::new(2, 1, 2)), 0, "Tinted glass must block block light");
        assert_eq!(tgrid.sky_light_at(Pos::new(2, 1, 2)), 0, "Tinted glass roof must block sky light");

        // Regular Glass roof lets full sky light 15 straight down!
        let glass_room = build_dark_room(4, 3, 4, Block::Glass);
        let ggrid = compute_light_grid(&glass_room, &env);
        assert_eq!(ggrid.sky_light_at(Pos::new(2, 1, 2)), 15);

        // 3. Water & Leaves have opacity 1 (attenuating vertical sky light by 1 per layer!)
        let mut water_col = BTreeMap::new();
        for x in 0..=4 {
            for z in 0..=4 {
                water_col.insert(Pos::new(x, 0, z), Block::solid());
                water_col.insert(
                    Pos::new(x, 2, z),
                    Block::Fluid {
                        kind: FluidKind::Water,
                        level: 0,
                    },
                );
                water_col.insert(Pos::new(x, 3, z), custom_block("oak_leaves", &[]));
            }
        }
        let wgrid = compute_light_grid(&water_col, &env);
        assert_eq!(block_light_opacity(&custom_block("oak_leaves", &[])), 1);
        assert_eq!(wgrid.sky_light_at(Pos::new(2, 4, 2)), 15);
        assert_eq!(wgrid.sky_light_at(Pos::new(2, 3, 2)), 14); // 1 layer of leaves (-1)
        assert_eq!(wgrid.sky_light_at(Pos::new(2, 2, 2)), 13); // + 1 layer of water (-1)
    }

    #[test]
    fn test_sky_light_time_weather_and_daylight_detector_curve() {
        let noon_clear = WorldEnvironment {
            time_of_day: 6000,
            weather: Weather::Clear,
            ..Default::default()
        };
        let midnight_clear = WorldEnvironment {
            time_of_day: 18000,
            weather: Weather::Clear,
            ..Default::default()
        };
        let noon_rain = WorldEnvironment {
            time_of_day: 6000,
            weather: Weather::Rain,
            ..Default::default()
        };
        let noon_thunder = WorldEnvironment {
            time_of_day: 6000,
            weather: Weather::Thunder,
            ..Default::default()
        };

        assert_eq!(sky_darken_for_time(&noon_clear), 0);
        assert_eq!(sky_darken_for_time(&midnight_clear), 11);
        assert!(sky_darken_for_time(&noon_rain) >= 3);
        assert!(sky_darken_for_time(&noon_thunder) >= 5);
        // Thunder overrides mob-spawn sky darkening to >= 10 so open-sky internal light <= 5!
        assert!(15u8.saturating_sub(spawn_sky_darken_for_env(&noon_thunder)) <= 7);

        // Daylight Detector exact Mojang curve
        assert_eq!(daylight_detector_signal(15, &noon_clear, false), 15);
        assert_eq!(daylight_detector_signal(15, &noon_clear, true), 0);
        assert_eq!(daylight_detector_signal(15, &midnight_clear, false), 0);
        // Mojang Java exact: open-sky inverted at midnight = 15 - (15 - 11) = 11; shaded sky<=11 -> 15!
        assert_eq!(daylight_detector_signal(15, &midnight_clear, true), 11);
        assert_eq!(daylight_detector_signal(11, &midnight_clear, true), 15);
        assert_eq!(daylight_detector_signal(0, &midnight_clear, true), 15);
        // Rain/Thunder reduce noon signal
        assert_eq!(daylight_detector_signal(15, &noon_rain, false), 12);
        assert_eq!(daylight_detector_signal(15, &noon_thunder, false), 10);

        // Nether has zero sky light
        let nether_env = WorldEnvironment {
            dimension: Dimension::Nether,
            ..Default::default()
        };
        assert_eq!(daylight_detector_signal(15, &nether_env, false), 0);
    }

    #[test]
    fn test_java_1_18_plus_vs_1_16_hostile_spawning_threshold() {
        // Dark room with a redstone torch (light 7) at corner (1,1,1):
        // At (3,1,3) Manhattan distance 4 -> block_light = 7 - 4 = 3!
        let mut room = build_dark_room(6, 4, 6, custom_block("stone_slab", &[("type", "bottom")]));
        room.insert(
            Pos::new(1, 1, 1),
            Block::Torch {
                attached: Dir::Down,
                lit: true,
            },
        );
        let env = WorldEnvironment::default();
        let grid = compute_light_grid(&room, &env);
        let check_pos = Pos::new(3, 1, 3);
        assert_eq!(grid.block_light_at(check_pos), 3);
        assert_eq!(grid.sky_light_at(check_pos), 0);

        // Java 1.21 (1.18+): block_light == 0 required -> block_light 3 MUST NOT spawn!
        let (c_121, _, _) =
            spawn_classes_at(&room, check_pos, &grid, MinecraftVersion::Java1_21, &env);
        assert!(
            c_121.is_empty(),
            "Java 1.18+ requires block_light == 0, got {:?}",
            c_121
        );

        // Java 1.16 (pre-1.18): block_light <= 7 -> block_light 3 MUST spawn!
        let (c_116, _, _) =
            spawn_classes_at(&room, check_pos, &grid, MinecraftVersion::Java1_16, &env);
        assert!(
            c_116.contains(&"zombie") && c_116.contains(&"creeper"),
            "Java 1.16 allows block_light <= 7, got {:?}",
            c_116
        );
    }

    #[test]
    fn test_creeper_only_ceiling_trapdoor_and_spider_carpet_blocking() {
        // 7x7 dark room with bottom-slab roof at y=3 (2 blocks tall inside: y=1 air, y=2 ceiling trapdoors)
        let mut room = build_dark_room(6, 3, 6, custom_block("stone_slab", &[("type", "bottom")]));
        for x in 1..=5 {
            for z in 1..=5 {
                // Ceiling trapdoor at y=2 -> exact clearance = 1.8125 blocks!
                room.insert(Pos::new(x, 2, z), Block::Trapdoor { open: false });
            }
        }
        let env = WorldEnvironment::default();
        let grid = compute_light_grid(&room, &env);
        let center = Pos::new(3, 1, 3);

        // Before carpet: Creeper (1.7) & Spider (0.9) fit; Zombie (1.95) & Skeleton (1.99) blocked!
        let (classes_before, clearance, spider_ok) =
            spawn_classes_at(&room, center, &grid, MinecraftVersion::Java1_21, &env);
        assert!((clearance - 1.8125).abs() < 1e-9);
        assert!(spider_ok);
        assert!(classes_before.contains(&"creeper"));
        assert!(classes_before.contains(&"spider"));
        assert!(!classes_before.contains(&"zombie"));
        assert!(!classes_before.contains(&"skeleton"));

        // Place white carpet at (2, 1, 2) (diagonal neighbor of center) -> BLOCKS spiders at center!
        room.insert(Pos::new(2, 1, 2), custom_block("white_carpet", &[]));
        let (classes_after, _, spider_ok_after) =
            spawn_classes_at(&room, center, &grid, MinecraftVersion::Java1_21, &env);
        assert!(!spider_ok_after, "Carpet in 3x3 neighborhood must block Spiders!");
        assert_eq!(classes_after, vec!["creeper"]);

        // Verify exact parity between fast flat-grid `evaluate_mob_farm` and full `analyze_world_logic`!
        let mut circ = Circuit::new("creeper_parity");
        circ.blocks = room.clone();
        let rep = analyze_world_logic(&circ, MinecraftVersion::Java1_21, &env);
        let fast = evaluate_mob_farm(&room, MinecraftVersion::Java1_21, &env);
        assert_eq!(fast.interior_spawn_cells, rep.interior_spawn_cells);
        assert_eq!(fast.exterior_leak_cells, rep.leak_spawn_cells);
        assert_eq!(fast.creeper_only_cells, rep.creeper_only_cells);
        assert_eq!(fast.spider_allowed_cells, rep.spider_allowed_cells);
        assert!((fast.estimated_spawns_per_hour - rep.interior_spawns_per_hour).abs() < 1e-6);
        assert!((fast.creeper_spawns_per_hour - rep.creeper_spawns_per_hour).abs() < 1e-6);
    }

    #[test]
    fn test_player_despawn_sphere_zones() {
        let p = Pos::new(0, 64, 0);
        assert_eq!(
            spawn_sphere_zone(p, Some([10.0, 64.0, 0.0])),
            SpawnSphereZone::TooCloseNoSpawn
        );
        assert!(!spawn_sphere_zone(p, Some([10.0, 64.0, 0.0])).allows_spawn());

        assert_eq!(
            spawn_sphere_zone(p, Some([28.0, 64.0, 0.0])),
            SpawnSphereZone::ActiveOptimal
        );
        assert!(spawn_sphere_zone(p, Some([28.0, 64.0, 0.0])).allows_spawn());

        assert_eq!(
            spawn_sphere_zone(p, Some([80.0, 64.0, 0.0])),
            SpawnSphereZone::ActiveSoftDespawn
        );
        assert!(spawn_sphere_zone(p, Some([80.0, 64.0, 0.0])).allows_spawn());

        assert_eq!(
            spawn_sphere_zone(p, Some([140.0, 64.0, 0.0])),
            SpawnSphereZone::InstantDespawn
        );
        assert!(!spawn_sphere_zone(p, Some([140.0, 64.0, 0.0])).allows_spawn());
    }

    #[test]
    fn test_heightmap_lc_spawn_rate_improves_when_lowering_roof() {
        let env = WorldEnvironment {
            light_floor_y: Some(0),
            ..Default::default()
        };
        let low_farm = build_dark_room(6, 4, 6, custom_block("stone_slab", &[("type", "bottom")]));
        let mut high_farm = low_farm.clone();
        // Add a tall roof canopy at y = 24 above the exact same farm -> raises WORLD_SURFACE heightmap!
        for x in 0..=6 {
            for z in 0..=6 {
                high_farm.insert(Pos::new(x, 24, z), custom_block("stone_slab", &[("type", "bottom")]));
            }
        }

        let s_low = evaluate_mob_farm(&low_farm, MinecraftVersion::Java1_21, &env);
        let s_high = evaluate_mob_farm(&high_farm, MinecraftVersion::Java1_21, &env);

        assert_eq!(s_low.exterior_leak_cells, 0);
        assert_eq!(s_low.interior_spawn_cells, s_high.interior_spawn_cells);
        assert!(
            s_low.avg_heightmap_span < s_high.avg_heightmap_span,
            "Low roof LC ({}) should be smaller than high roof LC ({})",
            s_low.avg_heightmap_span,
            s_high.avg_heightmap_span
        );
        assert!(
            s_low.estimated_spawns_per_hour > s_high.estimated_spawns_per_hour * 3.0,
            "Lowering roof must dramatically boost spawns/hr: low={} vs high={}",
            s_low.estimated_spawns_per_hour,
            s_high.estimated_spawns_per_hour
        );
    }

    #[test]
    fn test_crop_hydration_and_alternating_rows_2x_bonus() {
        // 3x3 hydrated farmland patch with water at (4, 0, 1)
        let mut solid_field = BTreeMap::new();
        for x in 0..=2 {
            for z in 0..=2 {
                solid_field.insert(Pos::new(x, 0, z), custom_block("farmland", &[]));
                solid_field.insert(Pos::new(x, 1, z), custom_block("wheat", &[]));
            }
        }
        solid_field.insert(
            Pos::new(4, 0, 1),
            Block::Fluid {
                kind: FluidKind::Water,
                level: 0,
            },
        );

        // Alternating rows: wheat at z=0,2; carrots at z=1 (center row has wheat N/S = false, E/W = true, diag = false!)
        let mut alt_field = solid_field.clone();
        for x in 0..=2 {
            alt_field.insert(Pos::new(x, 1, 0), custom_block("carrots", &[]));
            alt_field.insert(Pos::new(x, 1, 1), custom_block("wheat", &[]));
            alt_field.insert(Pos::new(x, 1, 2), custom_block("carrots", &[]));
        }

        let env = WorldEnvironment::default(); // Noon, sky light 15 >= 9
        let g_solid = compute_light_grid(&solid_field, &env);
        let g_alt = compute_light_grid(&alt_field, &env);

        let c_solid = crop_growth_speed(&solid_field, Pos::new(1, 1, 1), &g_solid);
        let c_alt = crop_growth_speed(&alt_field, Pos::new(1, 1, 1), &g_alt);

        assert!(c_solid.hydrated && c_solid.can_grow && c_solid.row_penalty_applied);
        assert!(c_alt.hydrated && c_alt.can_grow && !c_alt.row_penalty_applied);
        assert!((c_solid.growth_speed - 5.0).abs() < 1e-9);
        assert!((c_alt.growth_speed - 10.0).abs() < 1e-9);
        assert!((c_alt.growth_speed / c_solid.growth_speed - 2.0).abs() < 1e-9);
    }

    #[test]
    fn test_fluid_generators_and_undead_sunlight_burn() {
        let env = WorldEnvironment::default(); // Overworld Clear Noon

        // 1. Cobblestone generator (Water at x=0, Air gap at x=1, Lava source at x=2)
        let mut cob = BTreeMap::new();
        cob.insert(
            Pos::new(0, 1, 0),
            Block::Fluid {
                kind: FluidKind::Water,
                level: 0,
            },
        );
        cob.insert(
            Pos::new(2, 1, 0),
            Block::Fluid {
                kind: FluidKind::Lava,
                level: 0,
            },
        );
        let gens_cob = detect_fluid_generators(&cob, &env);
        assert!(gens_cob
            .iter()
            .any(|g| g.pos == Pos::new(1, 1, 0) && g.product == FluidGeneratorKind::Cobblestone));

        // 2. Stone generator (Lava directly above Water)
        let mut st = BTreeMap::new();
        st.insert(
            Pos::new(0, 2, 0),
            Block::Fluid {
                kind: FluidKind::Lava,
                level: 0,
            },
        );
        st.insert(
            Pos::new(0, 1, 0),
            Block::Fluid {
                kind: FluidKind::Water,
                level: 0,
            },
        );
        let gens_st = detect_fluid_generators(&st, &env);
        assert!(gens_st
            .iter()
            .any(|g| g.pos == Pos::new(0, 1, 0) && g.product == FluidGeneratorKind::Stone));

        // 3. Obsidian hazard (Lava source directly adjacent to Water)
        let mut obs = BTreeMap::new();
        obs.insert(
            Pos::new(0, 1, 0),
            Block::Fluid {
                kind: FluidKind::Water,
                level: 0,
            },
        );
        obs.insert(
            Pos::new(1, 1, 0),
            Block::Fluid {
                kind: FluidKind::Lava,
                level: 0,
            },
        );
        let gens_obs = detect_fluid_generators(&obs, &env);
        assert!(gens_obs.iter().any(|g| {
            g.pos == Pos::new(1, 1, 0)
                && g.product == FluidGeneratorKind::Obsidian
                && g.consumes_lava_source
        }));

        // 4. Basalt generator (Soul Soil below, Blue Ice side, Lava source side)
        let mut bas = BTreeMap::new();
        bas.insert(Pos::new(1, 0, 0), custom_block("soul_soil", &[]));
        bas.insert(Pos::new(0, 1, 0), Block::solid_mat(Material::BlueIce));
        bas.insert(
            Pos::new(2, 1, 0),
            Block::Fluid {
                kind: FluidKind::Lava,
                level: 0,
            },
        );
        let gens_bas = detect_fluid_generators(&bas, &env);
        assert!(gens_bas
            .iter()
            .any(|g| g.pos == Pos::new(1, 1, 0) && g.product == FluidGeneratorKind::Basalt));

        // 5. Undead sunlight burn: exposed at clear noon = YES; rain = NO; midnight = NO; shaded = NO; water = NO
        let mut floor = BTreeMap::new();
        floor.insert(Pos::new(0, 0, 0), Block::solid());
        let g_day = compute_light_grid(&floor, &env);
        assert!(undead_burns_in_sunlight(&floor, Pos::new(0, 1, 0), &g_day, &env));

        let rain_env = WorldEnvironment {
            weather: Weather::Rain,
            ..env.clone()
        };
        assert!(!undead_burns_in_sunlight(&floor, Pos::new(0, 1, 0), &g_day, &rain_env));

        let night_env = WorldEnvironment {
            time_of_day: 18000,
            ..env.clone()
        };
        assert!(!undead_burns_in_sunlight(&floor, Pos::new(0, 1, 0), &g_day, &night_env));

        // Standing in water protects zombie from sunlight!
        let mut water_floor = floor.clone();
        water_floor.insert(
            Pos::new(0, 1, 0),
            Block::Fluid {
                kind: FluidKind::Water,
                level: 0,
            },
        );
        let g_water = compute_light_grid(&water_floor, &env);
        assert!(!undead_burns_in_sunlight(&water_floor, Pos::new(0, 1, 0), &g_water, &env));

        // Solid block overhead protects zombie from sunlight!
        let mut roof_floor = floor.clone();
        roof_floor.insert(Pos::new(0, 4, 0), Block::solid());
        let g_roof = compute_light_grid(&roof_floor, &env);
        assert!(!undead_burns_in_sunlight(&roof_floor, Pos::new(0, 1, 0), &g_roof, &env));
    }

    #[test]
    fn test_copper_oxidation_4block_spacing_and_spawn_proof_score() {
        // Two unwaxed copper blocks 1 block apart -> crowded (speed < 1.0); 5 blocks apart -> optimal (1.0)
        let mut crowded = BTreeMap::new();
        crowded.insert(Pos::new(0, 0, 0), Block::CopperBulb { lit: false, powered: false });
        crowded.insert(Pos::new(1, 0, 0), Block::CopperBulb { lit: false, powered: false });
        let c_res = analyze_copper_oxidation(&crowded);
        assert_eq!(c_res.len(), 2);
        assert!(!c_res[0].optimally_spaced);
        assert!((c_res[0].speed_multiplier - 0.25).abs() < 1e-9);

        let mut spaced = BTreeMap::new();
        spaced.insert(Pos::new(0, 0, 0), Block::CopperBulb { lit: false, powered: false });
        spaced.insert(Pos::new(5, 0, 0), Block::CopperBulb { lit: false, powered: false });
        let s_res = analyze_copper_oxidation(&spaced);
        assert!(s_res.iter().all(|r| r.optimally_spaced && (r.speed_multiplier - 1.0).abs() < 1e-9));

        // Spawn-proof score drops to 0 dark cells when Glowstone is placed inside a dark room
        let mut room = build_dark_room(4, 3, 4, custom_block("stone_slab", &[("type", "bottom")]));
        let env = WorldEnvironment::default();
        let before = evaluate_spawn_proof(&room, MinecraftVersion::Java1_21, &env);
        assert!(!before.is_spawn_proof);
        assert_eq!(before.spawnable_dark_cells, 9);

        room.insert(Pos::new(2, 1, 2), Block::Glowstone);
        let after = evaluate_spawn_proof(&room, MinecraftVersion::Java1_21, &env);
        assert!(after.is_spawn_proof);
        assert_eq!(after.spawnable_dark_cells, 0);
        assert!(after.scalar_cost < before.scalar_cost);
    }

    #[test]
    fn test_thunder_noon_slime_chunk_and_nether_fortress_spawning() {
        // 1. Thunderstorm at noon forces open-sky hostile spawning!
        let mut pad = BTreeMap::new();
        for x in 0..=4 {
            for z in 0..=4 {
                pad.insert(Pos::new(x, 0, z), Block::solid_mat(Material::Stone));
            }
        }
        let clear_noon = WorldEnvironment {
            time_of_day: 6000,
            weather: Weather::Clear,
            ..Default::default()
        };
        let thunder_noon = WorldEnvironment {
            time_of_day: 6000,
            weather: Weather::Thunder,
            ..Default::default()
        };
        let g_clear = compute_light_grid(&pad, &clear_noon);
        let g_thunder = compute_light_grid(&pad, &thunder_noon);
        let (c_clear, _, _) =
            spawn_classes_at(&pad, Pos::new(2, 1, 2), &g_clear, MinecraftVersion::Java1_21, &clear_noon);
        let (c_thunder, _, _) = spawn_classes_at(
            &pad,
            Pos::new(2, 1, 2),
            &g_thunder,
            MinecraftVersion::Java1_21,
            &thunder_noon,
        );
        assert!(c_clear.is_empty(), "Clear noon must not spawn hostile mobs");
        assert!(
            c_thunder.contains(&"creeper") && c_thunder.contains(&"zombie"),
            "Thunderstorm at noon must allow hostile spawns under open sky, got {:?}",
            c_thunder
        );

        // 2. Slime chunk spawns Slimes at y < 40 even in full daylight (light 15)!
        let slime_env = WorldEnvironment {
            slime_chunk: true,
            ..clear_noon.clone()
        };
        let (c_slime, _, _) =
            spawn_classes_at(&pad, Pos::new(2, 1, 2), &g_clear, MinecraftVersion::Java1_21, &slime_env);
        assert_eq!(c_slime, vec!["slime"]);

        // 3. Nether Fortress: Blaze up to block_light 11, Wither Skeleton up to block_light 7 & clearance >= 2.4
        let mut fort = BTreeMap::new();
        for x in 0..=8 {
            for z in 0..=4 {
                fort.insert(Pos::new(x, 0, z), custom_block("nether_bricks", &[]));
            }
        }
        // Glowstone (15) at (0,1,2): at (4,1,2) bl=11; at (8,1,2) bl=7; at (3,1,2) bl=12
        fort.insert(Pos::new(0, 1, 2), Block::Glowstone);
        let fort_env = WorldEnvironment {
            dimension: Dimension::Nether,
            nether_fortress: true,
            ..Default::default()
        };
        let g_fort = compute_light_grid(&fort, &fort_env);
        assert_eq!(g_fort.block_light_at(Pos::new(3, 1, 2)), 12);
        assert_eq!(g_fort.block_light_at(Pos::new(4, 1, 2)), 11);
        assert_eq!(g_fort.block_light_at(Pos::new(8, 1, 2)), 7);

        let (at_12, _, _) =
            spawn_classes_at(&fort, Pos::new(3, 1, 2), &g_fort, MinecraftVersion::Java1_21, &fort_env);
        let (at_11, _, _) =
            spawn_classes_at(&fort, Pos::new(4, 1, 2), &g_fort, MinecraftVersion::Java1_21, &fort_env);
        let (at_7, _, _) =
            spawn_classes_at(&fort, Pos::new(8, 1, 2), &g_fort, MinecraftVersion::Java1_21, &fort_env);
        assert!(!at_12.contains(&"blaze"));
        assert!(at_11.contains(&"blaze"));
        assert!(!at_11.contains(&"wither_skeleton"));
        assert!(at_7.contains(&"wither_skeleton"));
    }

    #[test]
    fn test_plants_grass_ice_melt_and_report_json_roundtrip() {
        let mut c = Circuit::new("world_logic_suite");
        // Sugar cane on sand next to water
        c.set(Pos::new(0, 0, 0), Block::Falling { kind: GravityKind::Sand });
        c.set(
            Pos::new(1, 0, 0),
            Block::Fluid {
                kind: FluidKind::Water,
                level: 0,
            },
        );
        c.set(Pos::new(0, 1, 0), custom_block("sugar_cane", &[]));

        // Cactus on sand with fence post at growth height (y=2, x=5) -> auto-harvester detected!
        c.set(Pos::new(4, 0, 0), Block::Falling { kind: GravityKind::Sand });
        c.set(Pos::new(4, 1, 0), custom_block("cactus", &[]));
        c.set(Pos::new(5, 2, 0), custom_block("oak_fence", &[]));

        // Grass spreading to nearby dirt + Ice next to Glowstone (block_light 14 >= 11 -> melts!)
        c.set(Pos::new(8, 0, 0), Block::solid_mat(Material::GrassBlock));
        c.set(Pos::new(9, 0, 0), Block::solid_mat(Material::Dirt));
        c.set(Pos::new(12, 0, 0), Block::Glowstone);
        c.set(Pos::new(13, 0, 0), Block::solid_mat(Material::Ice));
        c.set(Pos::new(14, 0, 0), Block::solid_mat(Material::BlueIce));

        // Undead Zombie standing in clear noon sunlight
        c.add_entity(
            [8.5, 1.0, 0.5],
            [0.0, 0.0, 0.0],
            EntityKind::Mob {
                mob_type: MobKind::Zombie,
                health: 20.0,
                max_health: 20.0,
                sheared: false,
                baby: false,
                ai_timer: 0,
                fall_distance: 0.0,
                hurt_cooldown: 0,
                on_fire: 0,
            },
        );

        let env = WorldEnvironment::from_circuit(&c);
        let rep = analyze_world_logic(&c, MinecraftVersion::Java1_21, &env);

        assert!(rep
            .plants
            .iter()
            .any(|p| p.plant == "sugar_cane" && p.valid_placement && p.can_grow));
        assert!(rep
            .plants
            .iter()
            .any(|p| p.plant == "cactus" && p.valid_placement && p.auto_harvester_detected));
        assert_eq!(rep.grass_spread.active_grass_sources, 1);
        assert_eq!(rep.grass_spread.reachable_dirt_targets, 1);
        // Only regular Ice melts (not BlueIce!)
        assert_eq!(rep.ice_melt_risks.len(), 1);
        assert_eq!(rep.ice_melt_risks[0].pos, Pos::new(13, 0, 0));
        assert_eq!(rep.undead_burn.len(), 1);
        assert!(rep.undead_burn[0].burns);

        // Verify JSON serialization round-trips cleanly via crate::json::Json::parse!
        let json_str = report_to_json(&rep);
        let parsed = Json::parse(&json_str).expect("report_to_json must emit valid JSON");
        assert_eq!(parsed.get("version").and_then(Json::as_str), Some("java_1_21"));
        assert_eq!(parsed.get("hostile_max_block_light").and_then(Json::as_u64), Some(0));
        let env_rt = env_from_json(parsed.get("env").unwrap());
        assert_eq!(env_rt, env);
    }

    #[test]
    fn test_directional_slab_stair_farmland_and_waterlogged_light_occlusion() {
        let env = WorldEnvironment::default(); // Overworld Clear Noon

        // 1. Bottom slab in a wall lets sky light in sideways!
        let mut wall_room = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        // Replace one wall block at (0, 2, 3) with a bottom slab
        wall_room.insert(Pos::new(0, 2, 3), custom_block("stone_brick_slab", &[("type", "bottom")]));
        let g_wall = compute_light_grid(&wall_room, &env);
        assert_eq!(g_wall.sky_light_at(Pos::new(-1, 2, 3)), 15);
        assert_eq!(
            g_wall.sky_light_at(Pos::new(0, 2, 3)),
            14,
            "Bottom slab in wall must receive sky light sideways (15 -> 14)"
        );
        assert_eq!(
            g_wall.sky_light_at(Pos::new(1, 2, 3)),
            13,
            "Bottom slab in wall must leak sky light into interior (14 -> 13)"
        );
        assert_eq!(
            g_wall.sky_light_at(Pos::new(1, 1, 3)),
            12,
            "Leaked sky light must spread down to floor (13 -> 12)"
        );

        // 2. Bottom slab roof is dark below (slab itself gets 15 from above, stops at lower face)
        let bslab_roof = build_dark_room(6, 4, 6, custom_block("stone_brick_slab", &[("type", "bottom")]));
        let g_broof = compute_light_grid(&bslab_roof, &env);
        assert_eq!(
            g_broof.sky_light_at(Pos::new(3, 4, 3)),
            15,
            "Bottom slab roof cell itself receives sky light 15 from above"
        );
        assert_eq!(
            g_broof.sky_light_at(Pos::new(3, 3, 3)),
            0,
            "Bottom slab roof must keep interior directly below dark"
        );
        assert_eq!(g_broof.sky_light_at(Pos::new(3, 1, 3)), 0);

        // 3. Top slab roof (inside full solid walls up to roof y) is dark below and stops sky at upper face!
        let mut tslab_roof = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        for x in 1..6 {
            for z in 1..6 {
                tslab_roof.insert(Pos::new(x, 4, z), custom_block("stone_brick_slab", &[("type", "top")]));
            }
        }
        let g_troof = compute_light_grid(&tslab_roof, &env);
        assert_eq!(
            g_troof.sky_light_at(Pos::new(3, 4, 3)),
            0,
            "Top slab stops sky light at its upper face"
        );
        assert_eq!(
            g_troof.sky_light_at(Pos::new(3, 3, 3)),
            0,
            "Top slab roof must keep interior below dark"
        );
        // Same with Block::TopSlab enum variant
        let mut tslab_enum = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        for x in 1..6 {
            for z in 1..6 {
                tslab_enum.insert(Pos::new(x, 4, z), Block::TopSlab);
            }
        }
        let g_tenum = compute_light_grid(&tslab_enum, &env);
        assert_eq!(g_tenum.sky_light_at(Pos::new(3, 4, 3)), 0);
        assert_eq!(g_tenum.sky_light_at(Pos::new(3, 3, 3)), 0);

        // 4. Top slab next to bottom slab at one shared horizontal face blocks light!
        // Build a dark room with a 2-thick wall at x=0 (bottom slab) and x=1 (top slab) at (x, 2, 3)
        let mut shared_room = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        // Add an inner solid wall at x=1, y=1..4 so only (0,2,3)-(1,2,3) connects outside to x>=2
        for y in 1..4 {
            for z in 0..=6 {
                shared_room.insert(Pos::new(1, y, z), Block::solid_mat(Material::Cobblestone));
            }
        }
        shared_room.insert(Pos::new(0, 2, 3), custom_block("stone_brick_slab", &[("type", "bottom")]));
        shared_room.insert(Pos::new(1, 2, 3), custom_block("stone_brick_slab", &[("type", "top")]));
        let g_shared = compute_light_grid(&shared_room, &env);
        assert_eq!(g_shared.sky_light_at(Pos::new(0, 2, 3)), 14);
        assert_eq!(
            g_shared.sky_light_at(Pos::new(1, 2, 3)),
            0,
            "Bottom slab next to top slab must cover the shared face and block light"
        );
        assert_eq!(g_shared.sky_light_at(Pos::new(2, 2, 3)), 0);
        // Flipping (1,2,3) to bottom slab allows light through!
        shared_room.insert(Pos::new(1, 2, 3), custom_block("stone_brick_slab", &[("type", "bottom")]));
        let g_same_half = compute_light_grid(&shared_room, &env);
        assert_eq!(g_same_half.sky_light_at(Pos::new(1, 2, 3)), 13);
        assert_eq!(g_same_half.sky_light_at(Pos::new(2, 2, 3)), 12);

        // 5. Double slab wall is dark (opacity 15)
        let mut dslab_room = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        dslab_room.insert(Pos::new(0, 2, 3), custom_block("stone_brick_slab", &[("type", "double")]));
        let g_dslab = compute_light_grid(&dslab_room, &env);
        assert_eq!(block_light_opacity(&custom_block("stone_brick_slab", &[("type", "double")])), 15);
        assert_eq!(g_dslab.sky_light_at(Pos::new(0, 2, 3)), 0);
        assert_eq!(g_dslab.sky_light_at(Pos::new(1, 2, 3)), 0);

        // 6. Stairs wall by facing:
        // Wall at x=0 separates exterior (-1, 2, 3) from interior (1, 2, 3).
        // Straight stairs at (0, 2, 3):
        // - facing=west (full back face on West, facing exterior) -> BLOCKS light entering from West!
        // - facing=east (full back face on East, facing interior) -> enters from West (14), BLOCKED going East into interior (0)!
        // - facing=north or facing=south -> both West and East faces are 3/4 (open upper/lower corner) -> LEAKS into interior (13)!
        for (facing, expect_at_stair, expect_interior) in [
            ("west", 0u8, 0u8),
            ("east", 14u8, 0u8),
            ("north", 14u8, 13u8),
            ("south", 14u8, 13u8),
        ] {
            let mut sroom = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
            sroom.insert(
                Pos::new(0, 2, 3),
                custom_block("oak_stairs", &[("facing", facing), ("half", "bottom"), ("shape", "straight")]),
            );
            let gs = compute_light_grid(&sroom, &env);
            assert_eq!(
                gs.sky_light_at(Pos::new(0, 2, 3)),
                expect_at_stair,
                "Stair facing={} at wall cell",
                facing
            );
            assert_eq!(
                gs.sky_light_at(Pos::new(1, 2, 3)),
                expect_interior,
                "Stair facing={} interior leak check",
                facing
            );
        }

        // Inner corner stair: facing=north, shape=inner_left has FULL North AND FULL West faces -> blocks from West!
        let mut s_inner = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        s_inner.insert(
            Pos::new(0, 2, 3),
            custom_block("oak_stairs", &[("facing", "north"), ("half", "bottom"), ("shape", "inner_left")]),
        );
        let g_inner = compute_light_grid(&s_inner, &env);
        assert_eq!(g_inner.sky_light_at(Pos::new(0, 2, 3)), 0);
        assert_eq!(g_inner.sky_light_at(Pos::new(1, 2, 3)), 0);

        // Outer corner stair: facing=west, shape=outer_left has NO full vertical face (only 3/4 on West/South) -> leaks!
        let mut s_outer = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        s_outer.insert(
            Pos::new(0, 2, 3),
            custom_block("oak_stairs", &[("facing", "west"), ("half", "bottom"), ("shape", "outer_left")]),
        );
        let g_outer = compute_light_grid(&s_outer, &env);
        assert_eq!(g_outer.sky_light_at(Pos::new(0, 2, 3)), 14);
        assert_eq!(g_outer.sky_light_at(Pos::new(1, 2, 3)), 13);

        // 7. Waterlogged slab: light block 1, still directional!
        // Open sky above waterlogged bottom slab at roof y=4 -> slab itself gets 14 (not 15!), interior stays 0!
        let wl_bslab = custom_block("stone_brick_slab", &[("type", "bottom"), ("waterlogged", "true")]);
        assert_eq!(block_light_opacity(&wl_bslab), 1);
        let wl_roof = build_dark_room(6, 4, 6, wl_bslab.clone());
        let g_wl = compute_light_grid(&wl_roof, &env);
        assert_eq!(
            g_wl.sky_light_at(Pos::new(3, 4, 3)),
            14,
            "Waterlogged bottom slab under open sky must attenuate 15 -> 14"
        );
        assert_eq!(
            g_wl.sky_light_at(Pos::new(3, 3, 3)),
            0,
            "Waterlogged bottom slab roof must still block sky light below"
        );
        // Waterlogged bottom slab in wall still lets light in sideways (15 -> 14 -> 13)
        let mut wl_wall = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        wl_wall.insert(Pos::new(0, 2, 3), wl_bslab);
        let g_wlw = compute_light_grid(&wl_wall, &env);
        assert_eq!(g_wlw.sky_light_at(Pos::new(0, 2, 3)), 14);
        assert_eq!(g_wlw.sky_light_at(Pos::new(1, 2, 3)), 13);

        // 8. Farmland / dirt_path: 15/16 tall -> bottom face full, sideways lets light in, blocks with adjacent top slab
        let mut fm_room = build_dark_room(6, 4, 6, Block::solid_mat(Material::Cobblestone));
        fm_room.insert(Pos::new(0, 2, 3), custom_block("farmland", &[]));
        let g_fm = compute_light_grid(&fm_room, &env);
        assert_eq!(g_fm.sky_light_at(Pos::new(0, 2, 3)), 14);
        assert_eq!(g_fm.sky_light_at(Pos::new(1, 2, 3)), 13);

        // Grass suffocation: bottom slab kills grass, top slab does NOT kill grass
        let mut grass_test = BTreeMap::new();
        grass_test.insert(Pos::new(0, 0, 0), Block::solid_mat(Material::GrassBlock));
        grass_test.insert(Pos::new(0, 1, 0), custom_block("stone_brick_slab", &[("type", "bottom")]));
        grass_test.insert(Pos::new(3, 0, 0), Block::solid_mat(Material::GrassBlock));
        grass_test.insert(Pos::new(3, 1, 0), custom_block("stone_brick_slab", &[("type", "top")]));
        let g_grass = compute_light_grid(&grass_test, &env);
        let gs = analyze_grass_spread(&grass_test, &g_grass);
        assert!(gs.dying_grass_positions.contains(&Pos::new(0, 0, 0)));
        assert!(!gs.dying_grass_positions.contains(&Pos::new(3, 0, 0)));

        // 9. can_see_sky (physics.rs) & DaylightDetector under bottom slab vs top slab vs glass
        let mut sky_test = BTreeMap::new();
        sky_test.insert(Pos::new(0, 0, 0), Block::solid());
        sky_test.insert(Pos::new(0, 3, 0), custom_block("stone_brick_slab", &[("type", "bottom")]));
        sky_test.insert(Pos::new(2, 0, 0), Block::solid());
        sky_test.insert(Pos::new(2, 3, 0), custom_block("stone_brick_slab", &[("type", "top")]));
        sky_test.insert(Pos::new(4, 0, 0), Block::solid());
        sky_test.insert(Pos::new(4, 3, 0), Block::Glass);
        assert!(!crate::physics::can_see_sky(&sky_test, Pos::new(0, 1, 0)), "Bottom slab overhead shields from sky");
        assert!(crate::physics::can_see_sky(&sky_test, Pos::new(0, 3, 0)), "Bottom slab cell itself sees sky");
        assert!(!crate::physics::can_see_sky(&sky_test, Pos::new(2, 1, 0)), "Top slab overhead shields from sky");
        assert!(!crate::physics::can_see_sky(&sky_test, Pos::new(2, 3, 0)), "Top slab stops sky at upper face");
        assert!(crate::physics::can_see_sky(&sky_test, Pos::new(4, 1, 0)), "Glass overhead allows sky light 15");

        // DaylightDetector in open sky gets 15 -> signal 15 at noon; under bottom-slab roof gets 0 -> signal 0
        let mut dd_room = build_dark_room(4, 3, 4, custom_block("stone_brick_slab", &[("type", "bottom")]));
        dd_room.insert(Pos::new(2, 1, 2), Block::DaylightDetector { inverted: false, power: 0 });
        dd_room.insert(Pos::new(2, 4, 2), Block::DaylightDetector { inverted: false, power: 0 });
        let g_dd = compute_light_grid(&dd_room, &env);
        assert_eq!(g_dd.sky_light_at(Pos::new(2, 1, 2)), 0);
        assert_eq!(daylight_detector_signal(g_dd.sky_light_at(Pos::new(2, 1, 2)), &env, false), 0);
        assert_eq!(g_dd.sky_light_at(Pos::new(2, 4, 2)), 15);
        assert_eq!(daylight_detector_signal(g_dd.sky_light_at(Pos::new(2, 4, 2)), &env, false), 15);
    }

    // Slow, completely independent 16x16 face-bitmap reference light engine for randomized differential testing.
    #[derive(Clone, Copy)]
    struct RefFaceBitmaps {
        use_shape: bool,
        light_block: u8,
        // Indexed by Dir: [West, East, North, South, Down, Up]
        faces: [[u16; 16]; 6],
    }

    fn ref_dir_idx(d: Dir) -> usize {
        match d {
            Dir::West => 0,
            Dir::East => 1,
            Dir::North => 2,
            Dir::South => 3,
            Dir::Down => 4,
            Dir::Up => 5,
        }
    }

    fn ref_rasterize_boxes(boxes: &[[usize; 6]]) -> [[u16; 16]; 6] {
        let mut faces = [[0u16; 16]; 6];
        for &[x0, y0, z0, x1, y1, z1] in boxes {
            if x0 == 0 {
                for y in y0..y1 {
                    for z in z0..z1 {
                        faces[0][y] |= 1u16 << z;
                    }
                }
            }
            if x1 == 16 {
                for y in y0..y1 {
                    for z in z0..z1 {
                        faces[1][y] |= 1u16 << z;
                    }
                }
            }
            if z0 == 0 {
                for y in y0..y1 {
                    for x in x0..x1 {
                        faces[2][y] |= 1u16 << x;
                    }
                }
            }
            if z1 == 16 {
                for y in y0..y1 {
                    for x in x0..x1 {
                        faces[3][y] |= 1u16 << x;
                    }
                }
            }
            if y0 == 0 {
                for z in z0..z1 {
                    for x in x0..x1 {
                        faces[4][z] |= 1u16 << x;
                    }
                }
            }
            if y1 == 16 {
                for z in z0..z1 {
                    for x in x0..x1 {
                        faces[5][z] |= 1u16 << x;
                    }
                }
            }
        }
        faces
    }

    fn ref_block_shape(blk: &Block) -> RefFaceBitmaps {
        let empty = [[0u16; 16]; 6];
        match blk {
            Block::Air | Block::Glass | Block::Trapdoor { .. } | Block::Torch { .. } => RefFaceBitmaps {
                use_shape: false,
                light_block: 0,
                faces: empty,
            },
            Block::Fluid { kind: FluidKind::Water, .. } | Block::Leaves { .. } => RefFaceBitmaps {
                use_shape: false,
                light_block: 1,
                faces: empty,
            },
            Block::TopSlab => RefFaceBitmaps {
                use_shape: true,
                light_block: 0,
                faces: ref_rasterize_boxes(&[[0, 8, 0, 16, 16, 16]]),
            },
            Block::DaylightDetector { .. } => RefFaceBitmaps {
                use_shape: true,
                light_block: 0,
                faces: ref_rasterize_boxes(&[[0, 0, 0, 16, 6, 16]]),
            },
            Block::Glowstone | Block::Solid { .. } => RefFaceBitmaps {
                use_shape: false,
                light_block: 15,
                faces: empty,
            },
            Block::Custom { id, props, .. } => {
                let clean = clean_id(id);
                let wl = if props.get("waterlogged").map(String::as_str) == Some("true") { 1 } else { 0 };
                if clean == "stone_bricks" || clean == "tinted_glass" {
                    return RefFaceBitmaps { use_shape: false, light_block: 15, faces: empty };
                }
                if clean == "oak_leaves" {
                    return RefFaceBitmaps { use_shape: false, light_block: 1, faces: empty };
                }
                if clean.ends_with("_trapdoor") || clean == "torch" || clean == "gray_carpet" {
                    return RefFaceBitmaps { use_shape: false, light_block: wl, faces: empty };
                }
                if clean.ends_with("_slab") {
                    return match props.get("type").map(String::as_str) {
                        Some("double") => RefFaceBitmaps { use_shape: false, light_block: 15, faces: empty },
                        Some("top") => RefFaceBitmaps {
                            use_shape: true,
                            light_block: wl,
                            faces: ref_rasterize_boxes(&[[0, 8, 0, 16, 16, 16]]),
                        },
                        _ => RefFaceBitmaps {
                            use_shape: true,
                            light_block: wl,
                            faces: ref_rasterize_boxes(&[[0, 0, 0, 16, 8, 16]]),
                        },
                    };
                }
                if clean.ends_with("_stairs") {
                    let facing = props
                        .get("facing")
                        .and_then(|s| Dir::from_str(s))
                        .unwrap_or(Dir::North);
                    let is_top = props.get("half").map(String::as_str) == Some("top");
                    let shape = props.get("shape").map(String::as_str).unwrap_or("straight");
                    let (base_y0, base_y1, step_y0, step_y1) = if is_top {
                        (8, 16, 0, 8)
                    } else {
                        (0, 8, 8, 16)
                    };
                    let mut boxes = vec![[0, base_y0, 0, 16, base_y1, 16]];
                    // Evaluate each of the 4 horizontal 8x8 quadrants explicitly by (x_hi, z_hi)
                    let in_side = |d: Dir, xh: bool, zh: bool| -> bool {
                        match d {
                            Dir::North => !zh,
                            Dir::South => zh,
                            Dir::West => !xh,
                            Dir::East => xh,
                            _ => false,
                        }
                    };
                    let left = facing.rotate_ccw();
                    let right = facing.rotate_cw();
                    for xh in [false, true] {
                        for zh in [false, true] {
                            let b = in_side(facing, xh, zh);
                            let l = in_side(left, xh, zh);
                            let r = in_side(right, xh, zh);
                            let keep = match shape {
                                "inner_left" => b || l,
                                "inner_right" => b || r,
                                "outer_left" => b && l,
                                "outer_right" => b && r,
                                _ => b,
                            };
                            if keep {
                                let x0 = if xh { 8 } else { 0 };
                                let z0 = if zh { 8 } else { 0 };
                                boxes.push([x0, step_y0, z0, x0 + 8, step_y1, z0 + 8]);
                            }
                        }
                    }
                    return RefFaceBitmaps {
                        use_shape: true,
                        light_block: wl,
                        faces: ref_rasterize_boxes(&boxes),
                    };
                }
                if clean == "farmland" || clean == "dirt_path" {
                    return RefFaceBitmaps {
                        use_shape: true,
                        light_block: wl,
                        faces: ref_rasterize_boxes(&[[0, 0, 0, 16, 15, 16]]),
                    };
                }
                if clean == "snow" {
                    let layers = props.get("layers").and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
                    if layers >= 8 {
                        return RefFaceBitmaps { use_shape: false, light_block: 15, faces: empty };
                    }
                    return RefFaceBitmaps {
                        use_shape: true,
                        light_block: 0,
                        faces: ref_rasterize_boxes(&[[0, 0, 0, 16, layers * 2, 16]]),
                    };
                }
                RefFaceBitmaps { use_shape: false, light_block: 15, faces: empty }
            }
            _ => RefFaceBitmaps { use_shape: false, light_block: 15, faces: empty },
        }
    }

    fn ref_occludes(a: &RefFaceBitmaps, b: &RefFaceBitmaps, dir: Dir) -> bool {
        if !a.use_shape && !b.use_shape {
            return false;
        }
        let fa = if a.use_shape { a.faces[ref_dir_idx(dir)] } else { [0u16; 16] };
        let fb = if b.use_shape { b.faces[ref_dir_idx(dir.opposite())] } else { [0u16; 16] };
        for r in 0..16 {
            if (fa[r] | fb[r]) != 0xFFFF {
                return false;
            }
        }
        true
    }

    fn ref_compute_lights(blocks: &BTreeMap<Pos, Block>, min: Pos, max: Pos) -> (Vec<u8>, Vec<u8>) {
        let sx = (max.x - min.x + 1) as usize;
        let sy = (max.y - min.y + 1) as usize;
        let sz = (max.z - min.z + 1) as usize;
        let stride_z = sx;
        let stride_y = sx * sz;
        let total = sx * sy * sz;
        let air_shape = ref_block_shape(&Block::Air);
        let mut shapes = vec![air_shape; total];
        let mut bl = vec![0u8; total];
        let mut sl = vec![0u8; total];

        for (&p, blk) in blocks {
            if blk.is_air() {
                continue;
            }
            let dx = (p.x - min.x) as usize;
            let dy = (p.y - min.y) as usize;
            let dz = (p.z - min.z) as usize;
            let idx = dy * stride_y + dz * stride_z + dx;
            shapes[idx] = ref_block_shape(blk);
            bl[idx] = block_light_emission(blk);
        }

        // Seed sky light from open sky directly above max.y
        for dz in 0..sz {
            for dx in 0..sx {
                let top_idx = (sy - 1) * stride_y + dz * stride_z + dx;
                let s = &shapes[top_idx];
                if s.light_block < 15 && !ref_occludes(&air_shape, s, Dir::Down) {
                    sl[top_idx] = if s.light_block == 0 {
                        15
                    } else {
                        15u8.saturating_sub(s.light_block)
                    };
                }
            }
        }

        // Slow exact fixed-point relaxation for block light
        loop {
            let mut changed = false;
            for dy in 0..sy {
                for dz in 0..sz {
                    for dx in 0..sx {
                        let u = dy * stride_y + dz * stride_z + dx;
                        let lu = bl[u];
                        if lu <= 1 {
                            continue;
                        }
                        for d in Dir::ALL {
                            let (ox, oy, oz) = d.delta();
                            let nx = dx as isize + ox as isize;
                            let ny = dy as isize + oy as isize;
                            let nz = dz as isize + oz as isize;
                            if nx < 0 || nx >= sx as isize || ny < 0 || ny >= sy as isize || nz < 0 || nz >= sz as isize {
                                continue;
                            }
                            let v = (ny as usize) * stride_y + (nz as usize) * stride_z + (nx as usize);
                            if shapes[v].light_block >= 15 || ref_occludes(&shapes[u], &shapes[v], d) {
                                continue;
                            }
                            let nl = lu.saturating_sub(shapes[v].light_block.max(1));
                            if nl > bl[v] {
                                bl[v] = nl;
                                changed = true;
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        // Slow exact fixed-point relaxation for sky light (with lossless downward sky-15 through op=0)
        loop {
            let mut changed = false;
            for dy in (0..sy).rev() {
                for dz in 0..sz {
                    for dx in 0..sx {
                        let u = dy * stride_y + dz * stride_z + dx;
                        let lu = sl[u];
                        if lu <= 1 {
                            continue;
                        }
                        for d in Dir::ALL {
                            let (ox, oy, oz) = d.delta();
                            let nx = dx as isize + ox as isize;
                            let ny = dy as isize + oy as isize;
                            let nz = dz as isize + oz as isize;
                            if nx < 0 || nx >= sx as isize || ny < 0 || ny >= sy as isize || nz < 0 || nz >= sz as isize {
                                continue;
                            }
                            let v = (ny as usize) * stride_y + (nz as usize) * stride_z + (nx as usize);
                            if shapes[v].light_block >= 15 || ref_occludes(&shapes[u], &shapes[v], d) {
                                continue;
                            }
                            let nl = if d == Dir::Down && lu == 15 && shapes[v].light_block == 0 {
                                15
                            } else {
                                lu.saturating_sub(shapes[v].light_block.max(1))
                            };
                            if nl > sl[v] {
                                sl[v] = nl;
                                changed = true;
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        (bl, sl)
    }

    #[test]
    fn test_randomized_light_grid_matches_16x16_face_bitmap_reference() {
        let mut seed = 0x5EED_CAFE_BABEu64;
        let mut next_u64 = || -> u64 {
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };

        let facings = ["north", "east", "south", "west"];
        let halves = ["bottom", "top"];
        let shapes = ["straight", "inner_left", "inner_right", "outer_left", "outer_right"];

        let mut palette: Vec<Block> = vec![
            Block::Air,
            Block::Air,
            Block::Air,
            custom_block("stone_bricks", &[]),
            custom_block("stone_brick_slab", &[("type", "bottom")]),
            custom_block("stone_brick_slab", &[("type", "top")]),
            custom_block("stone_brick_slab", &[("type", "double")]),
            custom_block("stone_brick_slab", &[("type", "bottom"), ("waterlogged", "true")]),
            custom_block("stone_brick_slab", &[("type", "top"), ("waterlogged", "true")]),
            Block::TopSlab,
            custom_block("spruce_trapdoor", &[("half", "top"), ("open", "false")]),
            Block::Glass,
            custom_block("tinted_glass", &[]),
            Block::Fluid { kind: FluidKind::Water, level: 0 },
            custom_block("oak_leaves", &[]),
            custom_block("farmland", &[]),
            custom_block("dirt_path", &[]),
            Block::DaylightDetector { inverted: false, power: 0 },
            custom_block("snow", &[("layers", "2")]),
            custom_block("snow", &[("layers", "5")]),
            custom_block("snow", &[("layers", "8")]),
            custom_block("torch", &[]),
            Block::Glowstone,
        ];
        // Add all 40 stair combinations + waterlogged variants
        for f in facings {
            for h in halves {
                for sh in shapes {
                    palette.push(custom_block("oak_stairs", &[("facing", f), ("half", h), ("shape", sh)]));
                }
            }
        }
        palette.push(custom_block(
            "oak_stairs",
            &[("facing", "east"), ("half", "bottom"), ("shape", "straight"), ("waterlogged", "true")],
        ));

        let env = WorldEnvironment::default();
        for trial in 0..2500usize {
            let mut blocks = BTreeMap::new();
            let density = 30 + (next_u64() % 55) as usize; // 30%..84% fill
            for x in 0..4 {
                for y in 0..4 {
                    for z in 0..4 {
                        if (next_u64() % 100) as usize >= density {
                            continue;
                        }
                        let blk = palette[(next_u64() as usize) % palette.len()].clone();
                        if !blk.is_air() {
                            blocks.insert(Pos::new(x, y, z), blk);
                        }
                    }
                }
            }
            if blocks.is_empty() {
                continue;
            }
            let grid = compute_light_grid(&blocks, &env);
            let (ref_bl, ref_sl) = ref_compute_lights(&blocks, grid.min, grid.max);
            let size = [grid.max.x - grid.min.x + 1, grid.max.z - grid.min.z + 1];
            if let Some(i) = (0..ref_bl.len()).find(|&i| grid.block_light[i] != ref_bl[i]) {
                let i32_i = i as i32;
                let p = grid.min.add(i32_i % size[0], i32_i / (size[0] * size[1]), i32_i / size[0] % size[1]);
                panic!("Block light mismatch on trial {} at {:?} in {:?}: {} instead of {}", trial, p, blocks.get(&p), grid.block_light[i], ref_bl[i]);
            }
            let size = [grid.max.x - grid.min.x + 1, grid.max.z - grid.min.z + 1];
            if let Some(i) = (0..ref_sl.len()).find(|&i| grid.sky_light[i] != ref_sl[i]) {
                let i32_i = i as i32;
                let p = grid.min.add(i32_i % size[0], i32_i / (size[0] * size[1]), i32_i / size[0] % size[1]);
                panic!("Sky light mismatch on trial {} at {:?} in {:?}: {} instead of {}", trial, p, blocks.get(&p), grid.sky_light[i], ref_sl[i]);
            }
        }
    }

    #[test]
    fn test_randomized_incremental_mob_farm_parity_with_directional_blocks() {
        let mut seed = 0x1234_5678_9ABC_DEF0u64;
        let mut next_u64 = || -> u64 {
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };

        // Base 7x5x7 enclosure so bounds stay inside evaluator grid during mutations
        let mut blocks = build_dark_room(6, 4, 6, custom_block("stone_brick_slab", &[("type", "bottom")]));
        let env = WorldEnvironment {
            light_floor_y: Some(0),
            ..Default::default()
        };
        let ver = MinecraftVersion::Java1_21_4;
        let mut inc = IncrementalMobFarmEvaluator::new(&blocks, ver, &env);
        assert_eq!(inc.evaluate(), evaluate_mob_farm(&blocks, ver, &env));

        let choices = [
            Block::Air,
            custom_block("stone_bricks", &[]),
            custom_block("stone_brick_slab", &[("type", "bottom")]),
            custom_block("stone_brick_slab", &[("type", "top")]),
            custom_block("stone_brick_slab", &[("type", "double")]),
            custom_block("stone_brick_slab", &[("type", "bottom"), ("waterlogged", "true")]),
            Block::TopSlab,
            custom_block("oak_stairs", &[("facing", "north"), ("half", "bottom"), ("shape", "straight")]),
            custom_block("oak_stairs", &[("facing", "east"), ("half", "top"), ("shape", "inner_left")]),
            custom_block("oak_stairs", &[("facing", "south"), ("half", "bottom"), ("shape", "outer_right")]),
            custom_block("spruce_trapdoor", &[("half", "top"), ("open", "false")]),
            custom_block("gray_carpet", &[]),
            Block::Glass,
            custom_block("tinted_glass", &[]),
            custom_block("farmland", &[]),
            Block::Fluid { kind: FluidKind::Water, level: 0 },
            custom_block("torch", &[]),
        ];

        for step in 0..400usize {
            let x = (next_u64() % 7) as i32;
            let y = 1 + (next_u64() % 4) as i32;
            let z = (next_u64() % 7) as i32;
            let p = Pos::new(x, y, z);
            let blk = choices[(next_u64() as usize) % choices.len()].clone();
            inc.set_block(p, &blk);
            if blk.is_air() {
                blocks.remove(&p);
            } else {
                blocks.insert(p, blk);
            }
            let got = inc.evaluate();
            let want = evaluate_mob_farm(&blocks, ver, &env);
            assert_eq!(got.interior_spawn_cells, want.interior_spawn_cells, "step {}", step);
            assert_eq!(got.creeper_only_cells, want.creeper_only_cells, "step {}", step);
            assert_eq!(got.spider_allowed_cells, want.spider_allowed_cells, "step {}", step);
            assert_eq!(got.exterior_leak_cells, want.exterior_leak_cells, "step {}", step);
            assert_eq!(got.block_count, want.block_count, "step {}", step);
            assert_eq!(got.volume, want.volume, "step {}", step);
            assert!(
                (got.creeper_spawns_per_hour - want.creeper_spawns_per_hour).abs() < 1e-9,
                "step {}: inc={} vs full={}",
                step,
                got.creeper_spawns_per_hour,
                want.creeper_spawns_per_hour
            );
            assert!(
                (got.estimated_spawns_per_hour - want.estimated_spawns_per_hour).abs() < 1e-9,
                "step {}",
                step
            );
            assert!(
                (got.avg_heightmap_span - want.avg_heightmap_span).abs() < 1e-9,
                "step {}",
                step
            );
        }

        // Also verify IncrementalLightCoverEvaluator parity on a build with slabs & stairs
        let mut cov_blocks = build_dark_room(6, 4, 6, custom_block("stone_brick_slab", &[("type", "bottom")]));
        // Add an internal divider of bottom slabs (lets lantern light pass sideways!) and a stair
        cov_blocks.insert(Pos::new(3, 1, 2), custom_block("stone_brick_slab", &[("type", "bottom")]));
        cov_blocks.insert(Pos::new(3, 1, 3), custom_block("oak_stairs", &[("facing", "west"), ("half", "bottom"), ("shape", "straight")]));
        cov_blocks.insert(Pos::new(3, 1, 4), custom_block("stone_brick_slab", &[("type", "top")]));
        let mut cov = IncrementalLightCoverEvaluator::new(&cov_blocks, ver, &env);
        let lantern = custom_block("lantern", &[]);
        for spot in [Pos::new(1, 1, 1), Pos::new(2, 1, 3), Pos::new(5, 1, 5)] {
            let inc_dark = cov.evaluate_lanterns(&[spot]);
            let mut b2 = cov_blocks.clone();
            b2.insert(spot, lantern.clone());
            let full_dark = evaluate_spawn_proof(&b2, ver, &env).spawnable_dark_cells;
            assert_eq!(inc_dark, full_dark, "IncrementalLightCoverEvaluator mismatch at {:?}", spot);
        }
    }

    /// The incremental evaluators must give the scores of the full ones under every spawn rule: time and weather, dimensions,
    /// slime chunks (3x3x3 space), ghasts (4 high), ocean spawns, the player's distance, other versions and floor levels.
    #[test]
    fn test_incremental_evaluators_match_full_rules_on_random_builds() {
        let mut seed = 0xC0FF_EE15_600Du64;
        let mut next = move |n: usize| -> usize {
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) % n as u64) as usize
        };
        let base = WorldEnvironment::default();
        let envs: Vec<(WorldEnvironment, MinecraftVersion)> = vec![
            (WorldEnvironment { time_of_day: 6000, ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { time_of_day: 18000, ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { time_of_day: 18000, ..base.clone() }, MinecraftVersion::Java1_16),
            (WorldEnvironment { time_of_day: 6000, ..base.clone() }, MinecraftVersion::Java1_11),
            (WorldEnvironment { weather: Weather::Thunder, light_floor_y: Some(0), ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { slime_chunk: true, light_floor_y: Some(0), ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { world_seed: Some(7), ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { dimension: Dimension::Nether, ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { dimension: Dimension::Nether, nether_fortress: true, light_floor_y: Some(0), ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { dimension: Dimension::End, ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { ocean_monument: true, light_floor_y: Some(0), ..base.clone() }, MinecraftVersion::Java1_21_4),
            (WorldEnvironment { time_of_day: 18000, player_pos: Some([30.5, 2.0, 4.5]), light_floor_y: Some(-3), ..base.clone() }, MinecraftVersion::Java1_21_4),
        ];
        let full = [
            custom_block("stone_bricks", &[]),
            Block::solid(),
            Block::Glass,
            Block::Glowstone,
            Block::Fluid { kind: FluidKind::Water, level: 0 },
            Block::Fluid { kind: FluidKind::Lava, level: 0 },
            custom_block("soul_sand", &[]),
            custom_block("magma_block", &[]),
            custom_block("nether_bricks", &[]),
            custom_block("oak_leaves", &[]),
            custom_block("gray_carpet", &[]),
            custom_block("lantern", &[]),
            custom_block("torch", &[]),
            Block::dust(),
            Block::solid_mat(Material::GrassBlock),
        ];
        let partial = [
            Block::TopSlab,
            custom_block("stone_brick_slab", &[("type", "bottom")]),
            custom_block("stone_brick_slab", &[("type", "top"), ("waterlogged", "true")]),
            custom_block("oak_stairs", &[("facing", "east"), ("half", "top"), ("shape", "inner_left")]),
            custom_block("farmland", &[]),
            custom_block("dirt_path", &[]),
            custom_block("spruce_trapdoor", &[("half", "top"), ("open", "false")]),
        ];
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1.0 + b.abs());
        let mut seen = [0usize; 2];
        for (ei, (env, ver)) in envs.iter().enumerate() {
            for with_partials in [false, true] {
                for round in 0..6 {
                    let y0 = if round % 2 == 0 { 0 } else { 62 };
                    let pick = |next: &mut dyn FnMut(usize) -> usize| -> Block {
                        if with_partials && next(3) == 0 { partial[next(partial.len())].clone() } else { full[next(full.len())].clone() }
                    };
                    let mut blocks = BTreeMap::new();
                    for x in 0..9 {
                        for z in 0..9 {
                            blocks.insert(Pos::new(x, y0, z), full[next(2)].clone());
                            if round < 4 {
                                blocks.insert(Pos::new(x, y0 + 6, z), full[0].clone());
                            }
                        }
                    }
                    for _ in 0..40 {
                        let p = Pos::new(next(9) as i32, y0 + 1 + next(5) as i32, next(9) as i32);
                        let b = pick(&mut next);
                        blocks.insert(p, b);
                    }
                    let mut inc = IncrementalMobFarmEvaluator::new(&blocks, *ver, env);
                    for step in 0..40 {
                        if step > 0 {
                            let p = Pos::new(next(9) as i32, y0 + next(7) as i32, next(9) as i32);
                            if !inc.contains_pos(p) {
                                continue;
                            }
                            if next(2) == 0 {
                                inc.set_block(p, &Block::Air);
                                blocks.remove(&p);
                            } else {
                                let b = pick(&mut next);
                                inc.set_block(p, &b);
                                blocks.insert(p, b);
                            }
                        }
                        let (got, want) = (inc.evaluate(), evaluate_mob_farm(&blocks, *ver, env));
                        seen[0] += want.interior_spawn_cells + want.exterior_leak_cells;
                        let same = (got.interior_spawn_cells, got.creeper_only_cells, got.spider_allowed_cells, got.exterior_leak_cells, got.block_count, got.volume)
                            == (want.interior_spawn_cells, want.creeper_only_cells, want.spider_allowed_cells, want.exterior_leak_cells, want.block_count, want.volume)
                            && close(got.estimated_spawns_per_hour, want.estimated_spawns_per_hour)
                            && close(got.creeper_spawns_per_hour, want.creeper_spawns_per_hour)
                            && close(got.avg_heightmap_span, want.avg_heightmap_span)
                            && close(got.general_farm_score, want.general_farm_score)
                            && close(got.creeper_farm_score, want.creeper_farm_score);
                        assert!(same, "env {} partials {} round {} step {}:\n{:?}\n{:?}", ei, with_partials, round, step, got, want);
                    }

                    let mut cov = IncrementalLightCoverEvaluator::new(&blocks, *ver, env);
                    let want = evaluate_spawn_proof(&blocks, *ver, env).spawnable_dark_cells;
                    assert_eq!(cov.evaluate_lanterns(&[]), want, "cover env {} partials {} round {}", ei, with_partials, round);
                    for n in 1..4 {
                        let mut lit = blocks.clone();
                        let mut spots = Vec::new();
                        while spots.len() < n {
                            let p = Pos::new(next(9) as i32, y0 + 1 + next(4) as i32, next(9) as i32);
                            if !lit.contains_key(&p) {
                                lit.insert(p, custom_block("lantern", &[]));
                                spots.push(p);
                            }
                        }
                        let want = evaluate_spawn_proof(&lit, *ver, env).spawnable_dark_cells;
                        seen[1] += want;
                        assert_eq!(cov.evaluate_lanterns(&spots), want, "cover env {} partials {} round {} {:?}", ei, with_partials, round, spots);
                    }
                }
            }
        }
        assert!(seen[0] > 10_000 && seen[1] > 1_000, "the builds must have spawn cells: {:?}", seen);
    }
}
