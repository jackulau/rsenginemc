use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::versions::{MinecraftVersion, VersionRules};

/// 3D integer coordinate in Minecraft coordinate system:
/// -Z = North, +X = East, +Z = South, -X = West, +Y = Up, -Y = Down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Pos {
    #[inline]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn offset(self, dir: Dir) -> Self {
        let (dx, dy, dz) = dir.delta();
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }

    #[inline]
    pub const fn offset_n(self, dir: Dir, n: i32) -> Self {
        let (dx, dy, dz) = dir.delta();
        Self {
            x: self.x + dx * n,
            y: self.y + dy * n,
            z: self.z + dz * n,
        }
    }

    #[inline]
    pub const fn add(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }

    #[inline]
    pub fn manhattan(self, other: Self) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs() + (self.z - other.z).abs()
    }

    #[inline]
    pub fn center(self) -> [f64; 3] {
        [self.x as f64 + 0.5, self.y as f64 + 0.5, self.z as f64 + 0.5]
    }
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({},{},{})", self.x, self.y, self.z)
    }
}

/// 6 cardinal directions matching Minecraft Java & Bedrock Editions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dir {
    North, // -Z
    East,  // +X
    South, // +Z
    West,  // -X
    Up,    // +Y
    Down,  // -Y
}

impl Dir {
    pub const ALL: [Dir; 6] = [
        Dir::North,
        Dir::East,
        Dir::South,
        Dir::West,
        Dir::Up,
        Dir::Down,
    ];

    pub const HORIZONTAL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    #[inline]
    pub const fn delta(self) -> (i32, i32, i32) {
        match self {
            Dir::North => (0, 0, -1),
            Dir::East => (1, 0, 0),
            Dir::South => (0, 0, 1),
            Dir::West => (-1, 0, 0),
            Dir::Up => (0, 1, 0),
            Dir::Down => (0, -1, 0),
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::East => Dir::West,
            Dir::West => Dir::East,
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
        }
    }

    #[inline]
    pub const fn rotate_cw(self) -> Self {
        match self {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            Dir::West => Dir::North,
            other => other,
        }
    }

    #[inline]
    pub const fn rotate_ccw(self) -> Self {
        match self {
            Dir::North => Dir::West,
            Dir::West => Dir::South,
            Dir::South => Dir::East,
            Dir::East => Dir::North,
            other => other,
        }
    }

    #[inline]
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Dir::North | Dir::East | Dir::South | Dir::West)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Dir::North => "north",
            Dir::East => "east",
            Dir::South => "south",
            Dir::West => "west",
            Dir::Up => "up",
            Dir::Down => "down",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "north" | "n" | "-z" => Some(Dir::North),
            "east" | "e" | "+x" => Some(Dir::East),
            "south" | "s" | "+z" => Some(Dir::South),
            "west" | "w" | "-x" => Some(Dir::West),
            "up" | "u" | "+y" => Some(Dir::Up),
            "down" | "d" | "-y" => Some(Dir::Down),
            _ => None,
        }
    }
}

/// Real Minecraft structural & physical block materials with authentic vanilla properties
/// (blast resistance, slipperiness, conductivity, wool occlusion, immovability, bubble columns).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Material {
    SmoothStone,
    Stone,
    Cobblestone,
    Deepslate,
    Dirt,
    GrassBlock,
    OakPlanks,
    OakLog,
    Bricks,
    Sandstone,
    QuartzBlock,
    IronBlock,
    GoldBlock,
    DiamondBlock,
    NetheriteBlock,
    AmethystBlock,
    HayBlock,
    Wool(u8),     // 0..15 dye colors — OCCLUDES SCULK VIBRATIONS!
    Concrete(u8), // 0..15 dye colors
    Bedrock,      // immovable, blast resistance 3_600_000
    CryingObsidian,
    Ice,          // transparent non-conductor, slipperiness 0.98
    PackedIce,    // opaque conductor, slipperiness 0.98
    BlueIce,      // opaque conductor, slipperiness 0.989!
    SoulSand,     // opaque conductor, creates UPWARD bubble column in water!
    MagmaBlock,   // opaque conductor, creates DOWNWARD bubble column in water!
    SeaLantern,   // transparent non-conductor light block
    TintedGlass,  // transparent non-conductor light-blocking
}

pub const DYE_NAMES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

impl Material {
    pub fn as_str(self) -> String {
        match self {
            Material::SmoothStone => "smooth_stone".into(),
            Material::Stone => "stone".into(),
            Material::Cobblestone => "cobblestone".into(),
            Material::Deepslate => "deepslate".into(),
            Material::Dirt => "dirt".into(),
            Material::GrassBlock => "grass_block".into(),
            Material::OakPlanks => "oak_planks".into(),
            Material::OakLog => "oak_log".into(),
            Material::Bricks => "bricks".into(),
            Material::Sandstone => "sandstone".into(),
            Material::QuartzBlock => "quartz_block".into(),
            Material::IronBlock => "iron_block".into(),
            Material::GoldBlock => "gold_block".into(),
            Material::DiamondBlock => "diamond_block".into(),
            Material::NetheriteBlock => "netherite_block".into(),
            Material::AmethystBlock => "amethyst_block".into(),
            Material::HayBlock => "hay_block".into(),
            Material::Wool(c) => format!("{}_wool", DYE_NAMES[(c as usize) % 16]),
            Material::Concrete(c) => format!("{}_concrete", DYE_NAMES[(c as usize) % 16]),
            Material::Bedrock => "bedrock".into(),
            Material::CryingObsidian => "crying_obsidian".into(),
            Material::Ice => "ice".into(),
            Material::PackedIce => "packed_ice".into(),
            Material::BlueIce => "blue_ice".into(),
            Material::SoulSand => "soul_sand".into(),
            Material::MagmaBlock => "magma_block".into(),
            Material::SeaLantern => "sea_lantern".into(),
            Material::TintedGlass => "tinted_glass".into(),
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "smooth_stone" | "solid" => Some(Material::SmoothStone),
            "stone" => Some(Material::Stone),
            "cobblestone" | "cobble" => Some(Material::Cobblestone),
            "deepslate" => Some(Material::Deepslate),
            "dirt" => Some(Material::Dirt),
            "grass_block" | "grass" => Some(Material::GrassBlock),
            "oak_planks" | "planks" | "wood" => Some(Material::OakPlanks),
            "oak_log" | "log" => Some(Material::OakLog),
            "bricks" => Some(Material::Bricks),
            "sandstone" => Some(Material::Sandstone),
            "quartz_block" | "quartz" => Some(Material::QuartzBlock),
            "iron_block" => Some(Material::IronBlock),
            "gold_block" => Some(Material::GoldBlock),
            "diamond_block" => Some(Material::DiamondBlock),
            "netherite_block" => Some(Material::NetheriteBlock),
            "amethyst_block" => Some(Material::AmethystBlock),
            "hay_block" | "hay" => Some(Material::HayBlock),
            "wool" => Some(Material::Wool(0)),
            "concrete" => Some(Material::Concrete(0)),
            "bedrock" => Some(Material::Bedrock),
            "crying_obsidian" => Some(Material::CryingObsidian),
            "ice" => Some(Material::Ice),
            "packed_ice" => Some(Material::PackedIce),
            "blue_ice" => Some(Material::BlueIce),
            "soul_sand" => Some(Material::SoulSand),
            "magma_block" | "magma" => Some(Material::MagmaBlock),
            "sea_lantern" => Some(Material::SeaLantern),
            "tinted_glass" => Some(Material::TintedGlass),
            _ => {
                for (idx, dye) in DYE_NAMES.iter().enumerate() {
                    if clean == format!("{}_wool", dye) {
                        return Some(Material::Wool(idx as u8));
                    }
                    if clean == format!("{}_concrete", dye) {
                        return Some(Material::Concrete(idx as u8));
                    }
                }
                None
            }
        }
    }

    pub const fn is_conductor(self) -> bool {
        !matches!(self, Material::Ice | Material::SeaLantern | Material::TintedGlass)
    }

    pub const fn is_immovable(self) -> bool {
        matches!(self, Material::Bedrock | Material::CryingObsidian)
    }

    pub const fn is_wool(self) -> bool {
        matches!(self, Material::Wool(_))
    }

    /// Vanilla Minecraft blast resistance!
    pub const fn blast_resistance(self) -> f32 {
        match self {
            Material::Bedrock => 3_600_000.0,
            Material::CryingObsidian | Material::NetheriteBlock => 1200.0,
            Material::SmoothStone
            | Material::Stone
            | Material::Cobblestone
            | Material::Deepslate
            | Material::Bricks
            | Material::IronBlock
            | Material::GoldBlock
            | Material::DiamondBlock => 6.0,
            Material::OakPlanks => 3.0,
            Material::OakLog => 2.0,
            Material::Concrete(_) => 1.8,
            Material::AmethystBlock => 1.5,
            Material::Wool(_) | Material::Sandstone | Material::QuartzBlock => 0.8,
            Material::GrassBlock => 0.6,
            Material::Dirt | Material::SoulSand | Material::MagmaBlock | Material::HayBlock | Material::Ice | Material::PackedIce => 0.5,
            Material::BlueIce => 2.8,
            Material::SeaLantern | Material::TintedGlass => 0.3,
        }
    }

    /// Vanilla ground friction/slipperiness coefficient!
    pub const fn slipperiness(self) -> f32 {
        match self {
            Material::BlueIce => 0.989,
            Material::Ice | Material::PackedIce => 0.98,
            _ => 0.6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GravityKind {
    Sand,
    RedSand,
    Gravel,
    ConcretePowder(u8),
    Anvil,
}

impl GravityKind {
    pub fn as_str(self) -> String {
        match self {
            GravityKind::Sand => "sand".into(),
            GravityKind::RedSand => "red_sand".into(),
            GravityKind::Gravel => "gravel".into(),
            GravityKind::ConcretePowder(c) => format!("{}_concrete_powder", DYE_NAMES[(c as usize) % 16]),
            GravityKind::Anvil => "anvil".into(),
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "sand" => Some(GravityKind::Sand),
            "red_sand" => Some(GravityKind::RedSand),
            "gravel" => Some(GravityKind::Gravel),
            "concrete_powder" => Some(GravityKind::ConcretePowder(0)),
            "anvil" => Some(GravityKind::Anvil),
            _ => {
                for (idx, dye) in DYE_NAMES.iter().enumerate() {
                    if clean == format!("{}_concrete_powder", dye) {
                        return Some(GravityKind::ConcretePowder(idx as u8));
                    }
                }
                None
            }
        }
    }

    pub const fn blast_resistance(self) -> f32 {
        match self {
            GravityKind::Anvil => 1200.0,
            GravityKind::Gravel => 0.6,
            _ => 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FluidKind {
    Water,
    Lava,
}

impl FluidKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            FluidKind::Water => "water",
            FluidKind::Lava => "lava",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().strip_prefix("minecraft:").unwrap_or(&s.to_ascii_lowercase()) {
            "water" => Some(FluidKind::Water),
            "lava" => Some(FluidKind::Lava),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PlateKind {
    Wood,          // detects ALL entities (items, arrows, players, mobs) -> 15
    Stone,         // detects mobs/players/minecarts (NOT items) -> 15
    LightWeighted, // Gold: analog 0..15 (1 signal per entity!)
    HeavyWeighted, // Iron: analog 0..15 (1 signal per 10 entities!)
}

impl PlateKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            PlateKind::Wood => "oak_pressure_plate",
            PlateKind::Stone => "stone_pressure_plate",
            PlateKind::LightWeighted => "light_weighted_pressure_plate",
            PlateKind::HeavyWeighted => "heavy_weighted_pressure_plate",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "oak_pressure_plate" | "wood_pressure_plate" | "wooden_pressure_plate" => {
                Some(PlateKind::Wood)
            }
            "stone_pressure_plate" => Some(PlateKind::Stone),
            "light_weighted_pressure_plate" | "gold_pressure_plate" | "weighted_pressure_plate" => {
                Some(PlateKind::LightWeighted)
            }
            "heavy_weighted_pressure_plate" | "iron_pressure_plate" => Some(PlateKind::HeavyWeighted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DispenserPayload {
    Items,
    Arrows,
    Tnt,
    WaterBucket,
    LavaBucket,
    EmptyBucket,
}

impl DispenserPayload {
    pub const fn as_str(self) -> &'static str {
        match self {
            DispenserPayload::Items => "items",
            DispenserPayload::Arrows => "arrows",
            DispenserPayload::Tnt => "tnt",
            DispenserPayload::WaterBucket => "water_bucket",
            DispenserPayload::LavaBucket => "lava_bucket",
            DispenserPayload::EmptyBucket => "empty_bucket",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "items" | "item" => Some(DispenserPayload::Items),
            "arrows" | "arrow" => Some(DispenserPayload::Arrows),
            "tnt" => Some(DispenserPayload::Tnt),
            "water_bucket" | "water" => Some(DispenserPayload::WaterBucket),
            "lava_bucket" | "lava" => Some(DispenserPayload::LavaBucket),
            "empty_bucket" | "bucket" => Some(DispenserPayload::EmptyBucket),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ComparatorMode {
    Compare,
    Subtract,
}

impl ComparatorMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            ComparatorMode::Compare => "compare",
            ComparatorMode::Subtract => "subtract",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "compare" | "cmp" => Some(ComparatorMode::Compare),
            "subtract" | "sub" => Some(ComparatorMode::Subtract),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContainerKind {
    Barrel,    // 27 slots, solid opaque, immovable in Java (movable in Bedrock!)
    Chest,     // 27 slots, non-conductor in Java, movable in Bedrock
    Furnace,   // 3 slots, solid opaque, movable in Bedrock
    Lectern,   // exact analog page signal 0..15, non-conductor
    Composter, // fill level 0..8, non-conductor, movable in BOTH Java & Bedrock!
    Cauldron,  // fill level 0..3, non-conductor, movable in BOTH Java & Bedrock!
    Crafter,   // 0..9 occupied/disabled slots, solid opaque (1.21)
}

impl ContainerKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ContainerKind::Barrel => "barrel",
            ContainerKind::Chest => "chest",
            ContainerKind::Furnace => "furnace",
            ContainerKind::Lectern => "lectern",
            ContainerKind::Composter => "composter",
            ContainerKind::Cauldron => "cauldron",
            ContainerKind::Crafter => "crafter",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "barrel" => Some(ContainerKind::Barrel),
            "chest" | "trapped_chest" => Some(ContainerKind::Chest),
            "furnace" => Some(ContainerKind::Furnace),
            "lectern" => Some(ContainerKind::Lectern),
            "composter" => Some(ContainerKind::Composter),
            "cauldron" => Some(ContainerKind::Cauldron),
            "crafter" => Some(ContainerKind::Crafter),
            _ => None,
        }
    }

    pub const fn is_conductor(self) -> bool {
        matches!(
            self,
            ContainerKind::Barrel | ContainerKind::Furnace | ContainerKind::Crafter
        )
    }

    pub const fn is_tile_entity(self) -> bool {
        !matches!(self, ContainerKind::Composter | ContainerKind::Cauldron)
    }

    pub const fn max_signal(self) -> u8 {
        match self {
            ContainerKind::Barrel
            | ContainerKind::Chest
            | ContainerKind::Furnace
            | ContainerKind::Lectern => 15,
            ContainerKind::Composter => 8,
            ContainerKind::Cauldron => 3,
            ContainerKind::Crafter => 9,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RailKind {
    Normal,
    Powered,
    Activator,
    Detector,
}

impl RailKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            RailKind::Normal => "normal",
            RailKind::Powered => "powered",
            RailKind::Activator => "activator",
            RailKind::Detector => "detector",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "normal" | "rail" => Some(RailKind::Normal),
            "powered" | "powered_rail" => Some(RailKind::Powered),
            "activator" | "activator_rail" => Some(RailKind::Activator),
            "detector" | "detector_rail" => Some(RailKind::Detector),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RailAxis {
    NorthSouth,
    EastWest,
}

impl RailAxis {
    pub const fn as_str(self) -> &'static str {
        match self {
            RailAxis::NorthSouth => "north_south",
            RailAxis::EastWest => "east_west",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "north_south" | "ns" | "z" => Some(RailAxis::NorthSouth),
            "east_west" | "ew" | "x" => Some(RailAxis::EastWest),
            _ => None,
        }
    }

    pub const fn dirs(self) -> [Dir; 2] {
        match self {
            RailAxis::NorthSouth => [Dir::North, Dir::South],
            RailAxis::EastWest => [Dir::East, Dir::West],
        }
    }
}

/// Complete Minecraft Block Catalog (Redstone + Real Materials + Physics + Fluids + Wireless Sensors).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Block {
    Air,
    /// Real Minecraft structural/material block (stone, cobble, planks, wool, concrete, bedrock, blue_ice, soul_sand, magma_block, etc.)
    Solid {
        material: Material,
    },
    /// Transparent full block: upward-only diode in Java, bidirectional in Bedrock.
    Glass,
    /// Upper slab: non-conductor, sturdy top face, upward-only diode in Java.
    TopSlab,
    /// Glowstone: light-emitting transparent block, upward-only diode in Java.
    Glowstone,
    /// Target block (1.16+): opaque conductor that redirects adjacent dust straight into it!
    Target {
        power: u8,
    },
    /// Block of Redstone (1.5+): constant power 15 source, movable, does NOT power solid blocks.
    RedstoneBlock,
    /// Obsidian: immovable opaque conductor, blast resistance 1200, non-sticky.
    Obsidian,
    /// Glazed terracotta: pushable opaque conductor, NEVER pulled by sticky pistons or stuck to slime/honey.
    GlazedTerracotta,
    /// Slime block (1.8+): opaque conductor, sticks to stickable neighbors except Honey, launches entities!
    Slime,
    /// Honey block (1.15/1.16+): transparent non-conductor, sticks to stickable neighbors except Slime.
    Honey,
    /// Redstone dust wire: power 0..15. `dot=true` (Java 1.16+) prevents isolated single dust powering sides.
    Dust {
        power: u8,
        dot: bool,
    },
    /// Redstone torch: `attached` points TOWARD supporting block (`Down` = floor, N/E/S/W = wall).
    Torch {
        attached: Dir,
        lit: bool,
    },
    /// Redstone repeater: `facing` = OUTPUT direction (horizontal), `delay` = 1..=4 RT (2..=8 GT).
    Repeater {
        facing: Dir,
        delay: u8,
        powered: bool,
        locked: bool,
    },
    /// Redstone comparator (1.5+): `facing` = OUTPUT direction, 2 GT delay.
    Comparator {
        facing: Dir,
        mode: ComparatorMode,
        output: u8,
    },
    /// Observer (1.11+): `facing` = INPUT/detection face; OUTPUT = `facing.opposite()`. 2 GT delay, 2 GT pulse.
    Observer {
        facing: Dir,
        powered: bool,
    },
    /// Regular or Sticky Piston (Beta 1.7+).
    Piston {
        facing: Dir,
        sticky: bool,
        extended: bool,
    },
    /// Extended piston head at `piston_pos + facing`.
    PistonHead {
        facing: Dir,
        sticky: bool,
    },
    /// Technical Block 36 (`minecraft:moving_piston`).
    MovingPiston {
        moved: Box<Block>,
        facing: Dir,
        extending: bool,
        progress: u8,
    },
    /// Redstone Lamp: turns ON in 0 GT, OFF in 4 GT.
    Lamp {
        lit: bool,
    },
    /// Copper Bulb (1.21+): 0-GT rising-edge T-flip-flop; comparator reads 15/0.
    CopperBulb {
        lit: bool,
        powered: bool,
    },
    /// Lever input.
    Lever {
        attached: Dir,
        powered: bool,
    },
    /// Stone (20 GT) or Oak (30 GT) Button.
    Button {
        attached: Dir,
        wood: bool,
        powered: bool,
    },
    /// Analog container / comparator signal source (barrel, chest, furnace, lectern, composter, cauldron, crafter).
    Container {
        kind: ContainerKind,
        signal: u8,
        items: u16,
    },
    /// Hopper (1.5+): transfers 1 item every 8 GT when unlocked; locks when powered.
    Hopper {
        facing: Dir,
        items: u16,
        cooldown: u8,
        locked: bool,
    },
    /// Dropper (1.5+): QC-enabled in Java, transfers 1 item 4 GT after rising edge.
    Dropper {
        facing: Dir,
        items: u16,
        triggered: bool,
    },
    /// Dispenser: QC-enabled in Java, fires arrows, ignites TNT, places/scoops Water & Lava buckets, drops items!
    Dispenser {
        facing: Dir,
        payload: DispenserPayload,
        items: u16,
        triggered: bool,
    },
    /// Note Block: instant toggle, clean Observer trigger / Sculk vibration (freq 6).
    NoteBlock {
        powered: bool,
        note: u8,
    },
    /// Rail: Normal, Powered (9-block instant), Activator (9-block instant), Detector (minecart sensor!).
    Rail {
        kind: RailKind,
        axis: RailAxis,
        powered: bool,
    },
    /// Trapdoor: instant 0-GT toggle on power change.
    Trapdoor {
        open: bool,
    },
    /// Iron or Oak Door.
    Door {
        iron: bool,
        open: bool,
    },
    /// Fence Gate.
    FenceGate {
        open: bool,
    },
    // === PHYSICS, FLUIDS & WIRELESS SENSORS ===
    /// Gravity-affected block: Sand, RedSand, Gravel, ConcretePowder, Anvil!
    Falling {
        kind: GravityKind,
    },
    /// Water (`level` 0=source, 1..7 flowing, 8=falling) or Lava (`level` 0=source, 1..3 flowing, 8=falling).
    Fluid {
        kind: FluidKind,
        level: u8,
    },
    /// Water Bubble Column (`upward=true` from SoulSand, `false` from MagmaBlock).
    BubbleColumn {
        upward: bool,
    },
    /// TNT Block: ignites into `PrimedTnt` entity (80 GT fuse) on redstone power or explosion!
    Tnt,
    /// Pressure Plate (Wood, Stone, LightWeighted, HeavyWeighted) reacting live to 3D entities!
    PressurePlate {
        kind: PlateKind,
        power: u8,
    },
    /// Tripwire String reacting live to 3D entities crossing the block!
    Tripwire {
        triggered: bool,
    },
    /// Sculk Sensor (8-block) or Calibrated Sculk Sensor (16-block + side frequency filter), Wool-occluded!
    SculkSensor {
        calibrated: bool,
        facing: Dir,
        power: u8,
        cooldown: u8,
    },
    /// Daylight Detector driven by world `time_of_day` (0..24000).
    DaylightDetector {
        inverted: bool,
        power: u8,
    },
}

impl Block {
    pub const fn solid() -> Self {
        Block::Solid {
            material: Material::SmoothStone,
        }
    }

    pub const fn solid_mat(material: Material) -> Self {
        Block::Solid { material }
    }

    pub const fn dust() -> Self {
        Block::Dust {
            power: 0,
            dot: false,
        }
    }

    pub const fn is_air(&self) -> bool {
        matches!(self, Block::Air)
    }

    pub const fn is_fluid(&self) -> bool {
        matches!(self, Block::Fluid { .. } | Block::BubbleColumn { .. })
    }

    pub const fn is_water(&self) -> bool {
        matches!(
            self,
            Block::Fluid {
                kind: FluidKind::Water,
                ..
            } | Block::BubbleColumn { .. }
        )
    }

    pub const fn is_wool(&self) -> bool {
        matches!(self, Block::Solid { material } if material.is_wool())
    }

    /// True if an entity cannot pass through this block (solid collision volume).
    pub const fn is_collidable(&self) -> bool {
        !matches!(
            self,
            Block::Air
                | Block::Fluid { .. }
                | Block::BubbleColumn { .. }
                | Block::Dust { .. }
                | Block::Torch { .. }
                | Block::Repeater { .. }
                | Block::Comparator { .. }
                | Block::Lever { .. }
                | Block::Button { .. }
                | Block::Rail { .. }
                | Block::PressurePlate { .. }
                | Block::Tripwire { .. }
                | Block::MovingPiston { .. }
        ) && !matches!(self, Block::Door { open: true, .. } | Block::FenceGate { open: true } | Block::Trapdoor { open: true })
    }

    /// True if block is an opaque redstone conductor in Java 1.21+ (default).
    pub const fn is_conductor(&self) -> bool {
        self.is_conductor_in(MinecraftVersion::Java1_21.rules())
    }

    /// Version-aware redstone conductivity (live-verified across Java 1.7.10..1.21.4 & Bedrock Dedicated Server):
    /// - CopperBulb is NON-conductive on both Java and Bedrock.
    /// - Honey is NON-conductive on Java, CONDUCTIVE on Bedrock!
    pub const fn is_conductor_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Solid { material } => material.is_conductor(),
            Block::Honey => rules.honey_is_conductor,
            Block::Target { .. }
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Lamp { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::NoteBlock { .. }
            | Block::Falling { .. }
            | Block::Tnt => true,
            Block::Container { kind, .. } => kind.is_conductor(),
            _ => false,
        }
    }

    /// True if this block cuts diagonal climbing redstone dust when placed directly above lower wire!
    /// Live-verified: on Java, equals `is_conductor_in`; on Bedrock, CopperBulb ALSO cuts wire (even though non-conductive)!
    pub const fn cuts_dust_in(&self, rules: VersionRules) -> bool {
        self.is_conductor_in(rules)
            || (rules.copper_bulb_cuts_wire && matches!(self, Block::CopperBulb { .. }))
    }

    /// True if redstone dust sitting on top of this block can send signal DOWNWARD to adjacent lower dust!
    /// Live-verified:
    /// - Java: ONLY conductors allow downward dust (Glass, TopSlab, Glowstone, CopperBulb, Piston, Honey are upward-only diodes).
    /// - Bedrock: Conductors (including Honey) + Glass + CopperBulb + Piston allow downward dust, while TopSlab & Glowstone STILL block downward!
    pub const fn allows_downward_dust_in(&self, rules: VersionRules) -> bool {
        if rules.transparent_blocks_downward_dust {
            self.is_conductor_in(rules)
        } else {
            self.is_conductor_in(rules)
                || matches!(self, Block::Glass | Block::CopperBulb { .. } | Block::Piston { .. })
        }
    }

    pub const fn has_sturdy_top(&self) -> bool {
        self.has_sturdy_top_in(MinecraftVersion::Java1_21.rules())
    }

    /// Version-aware sturdy top face for Dust/Repeater/Comparator/Torch/Rail placement!
    /// Live-verified: pre-1.14 Java (`glass_supports_dust == false`) rejects dust on Glass; Bedrock Honey supports dust.
    pub const fn has_sturdy_top_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Glass => rules.glass_supports_dust,
            Block::Honey => rules.honey_is_conductor,
            Block::Solid { .. }
            | Block::TopSlab
            | Block::Glowstone
            | Block::Target { .. }
            | Block::RedstoneBlock
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Lamp { .. }
            | Block::CopperBulb { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::NoteBlock { .. }
            | Block::Observer { .. }
            | Block::Hopper { .. }
            | Block::Container { .. }
            | Block::Falling { .. }
            | Block::Tnt => true,
            Block::Piston {
                facing, extended, ..
            } => !*extended || (rules.version.is_bedrock() && !matches!(facing, Dir::Up)),
            _ => false,
        }
    }

    /// Center-only top support (`SupportType.CENTER` in Mojang Java): standing Redstone Torches
    /// survive on top of horizontally- or downward-extended Pistons on BOTH Java and Bedrock!
    pub const fn has_center_top_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Piston {
                facing, extended, ..
            } => !*extended || !matches!(facing, Dir::Up),
            _ => self.has_sturdy_top_in(rules),
        }
    }

    pub const fn has_sturdy_face(&self) -> bool {
        match self {
            Block::Solid { material } => material.is_conductor(),
            Block::Target { .. }
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Lamp { .. }
            | Block::CopperBulb { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::NoteBlock { .. }
            | Block::Observer { .. }
            | Block::RedstoneBlock
            | Block::Falling { .. }
            | Block::Tnt => true,
            Block::Container { kind, .. } => kind.is_conductor(),
            Block::Piston { extended, .. } => !*extended,
            _ => false,
        }
    }

    pub const fn is_diode(&self) -> bool {
        matches!(self, Block::Repeater { .. } | Block::Comparator { .. })
    }

    /// Version-aware piston movability (live-verified across Java 1.7.10..1.21.4 & Bedrock Dedicated Server!):
    /// - SculkSensor is IMMOVABLE on BOTH Java and Bedrock!
    /// - NoteBlock was an immovable TileEntity in Java Beta 1.7.3 – 1.12.2, movable in Java 1.13+ & Bedrock!
    /// - Chest/Barrel/Hopper/Dropper/Dispenser/Furnace/Lectern/Crafter/DaylightDetector: immovable on Java, movable on Bedrock!
    pub const fn is_piston_movable_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Air => true,
            Block::Solid { material } => !material.is_immovable(),
            Block::Obsidian
            | Block::PistonHead { .. }
            | Block::MovingPiston { .. }
            | Block::SculkSensor { .. } => false,
            Block::Piston { extended, .. } => !*extended,
            Block::NoteBlock { .. } => rules.movable_noteblock,
            Block::Hopper { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::DaylightDetector { .. } => rules.movable_tile_entities,
            Block::Container { kind, .. } => {
                !kind.is_tile_entity() || rules.movable_tile_entities
            }
            Block::Fluid { .. } | Block::BubbleColumn { .. } => true, // fluids are replaced/destroyed by pistons
            _ => true,
        }
    }

    pub const fn is_piston_movable(&self) -> bool {
        self.is_piston_movable_in(MinecraftVersion::Java1_21.rules())
    }

    pub const fn breaks_when_pushed(&self) -> bool {
        self.breaks_when_pushed_in(MinecraftVersion::Java1_21.rules())
    }

    /// Version-aware piston destruction (live-verified: Trapdoors broke when pushed in Java b1.7–1.8.9, moved in 1.9+ & Bedrock!).
    pub const fn breaks_when_pushed_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Trapdoor { .. } => rules.trapdoor_breaks_when_pushed,
            Block::Dust { .. }
            | Block::Torch { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Lever { .. }
            | Block::Button { .. }
            | Block::Fluid { .. }
            | Block::BubbleColumn { .. }
            | Block::PressurePlate { .. }
            | Block::Tripwire { .. }
            | Block::Door { .. } => true,
            _ => false,
        }
    }

    /// Returns the support direction required for this dependent block to survive (breaks if support is lost).
    pub const fn support_dir(&self) -> Option<Dir> {
        match self {
            Block::Dust { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Rail { .. }
            | Block::PressurePlate { .. } => Some(Dir::Down),
            Block::Torch { attached, .. }
            | Block::Lever { attached, .. }
            | Block::Button { attached, .. } => Some(*attached),
            _ => None,
        }
    }

    /// True if flowing water destroys/washes away this block!
    pub const fn is_water_breakable(&self) -> bool {
        matches!(
            self,
            Block::Dust { .. }
                | Block::Torch { .. }
                | Block::Repeater { .. }
                | Block::Comparator { .. }
                | Block::Lever { .. }
                | Block::Button { .. }
                | Block::Tripwire { .. }
                | Block::PressurePlate { .. }
        )
    }

    pub const fn is_pullable_in(&self, rules: VersionRules) -> bool {
        self.is_piston_movable_in(rules)
            && !self.breaks_when_pushed_in(rules)
            && !matches!(self, Block::Air | Block::GlazedTerracotta)
    }

    pub const fn is_pullable(&self) -> bool {
        self.is_pullable_in(MinecraftVersion::Java1_21.rules())
    }

    pub const fn is_sticky_block(&self) -> bool {
        matches!(self, Block::Slime | Block::Honey)
    }

    pub const fn sticks_to_in(&self, other: &Block, rules: VersionRules) -> bool {
        match (self, other) {
            (Block::Slime, Block::Honey) | (Block::Honey, Block::Slime) => false,
            (Block::Slime, o) | (Block::Honey, o) => o.is_pullable_in(rules),
            _ => false,
        }
    }

    /// Vanilla blast resistance for explosion raycasting!
    pub const fn blast_resistance(&self) -> f32 {
        match self {
            Block::Air => 0.0,
            Block::Solid { material } => material.blast_resistance(),
            Block::Obsidian => 1200.0,
            Block::Fluid { .. } | Block::BubbleColumn { .. } => 100.0, // Water/Lava absorbs blasts!
            Block::Falling { kind } => kind.blast_resistance(),
            Block::RedstoneBlock | Block::Hopper { .. } | Block::Door { iron: true, .. } => 6.0,
            Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::Observer { .. }
            | Block::CopperBulb { .. }
            | Block::Container { .. } => 3.5,
            Block::GlazedTerracotta => 1.4,
            Block::Piston { .. }
            | Block::PistonHead { .. }
            | Block::SculkSensor { .. }
            | Block::TopSlab => 1.5,
            Block::NoteBlock { .. } | Block::Trapdoor { .. } | Block::FenceGate { .. } | Block::Door { iron: false, .. } => 3.0,
            Block::Target { .. } | Block::PressurePlate { .. } => 0.5,
            Block::Glass | Block::Glowstone | Block::Lamp { .. } => 0.3,
            Block::Slime | Block::Honey | Block::Tnt => 0.0,
            _ => 0.1,
        }
    }

    pub const fn slipperiness(&self) -> f32 {
        match self {
            Block::Solid { material } => material.slipperiness(),
            Block::Slime => 0.8,
            _ => 0.6,
        }
    }

    /// Check if this block exists in the given Minecraft version!
    pub const fn check_version_support(&self, rules: VersionRules) -> Result<(), &'static str> {
        match self {
            Block::Comparator { .. } if !rules.has_comparators => {
                Err("Comparator requires Java 1.5+ or Bedrock")
            }
            Block::Hopper { .. } | Block::Dropper { .. } if !rules.has_hoppers_droppers => {
                Err("Hopper/Dropper requires Java 1.5+ or Bedrock")
            }
            Block::RedstoneBlock if !rules.has_redstone_block => {
                Err("Redstone Block requires Java 1.5+ or Bedrock")
            }
            Block::Slime if !rules.has_slime => Err("Slime Block requires Java 1.8+ or Bedrock"),
            Block::Observer { .. } if !rules.has_observers => {
                Err("Observer requires Java 1.11+ or Bedrock")
            }
            Block::Honey if !rules.has_honey => Err("Honey Block requires Java 1.15/1.16+ or Bedrock"),
            Block::Target { .. } if !rules.has_target => {
                Err("Target Block requires Java 1.16+ or Bedrock")
            }
            Block::SculkSensor { .. } if !rules.has_sculk => {
                Err("Sculk Sensor requires Java 1.19+ or Bedrock")
            }
            Block::CopperBulb { .. } if !rules.has_copper_bulb => {
                Err("Copper Bulb requires Minecraft 1.21+")
            }
            Block::Container {
                kind: ContainerKind::Crafter,
                ..
            } if !rules.has_crafter => Err("Crafter requires Minecraft 1.21+"),
            Block::BubbleColumn { .. } if !rules.has_bubble_columns => {
                Err("Bubble Columns require Java 1.13+ or Bedrock")
            }
            _ => Ok(()),
        }
    }

    /// Analog comparator output signal if this block provides one.
    pub fn analog_output(&self) -> Option<u8> {
        match self {
            Block::CopperBulb { lit, .. } => Some(if *lit { 15 } else { 0 }),
            Block::SculkSensor { power, .. } => Some(*power),
            Block::Container { kind, signal, items } => {
                if *signal > 0 || *items == 0 {
                    Some((*signal).min(kind.max_signal()))
                } else {
                    Some(container_items_to_signal(*items, 27))
                }
            }
            Block::Hopper { items, .. } => Some(container_items_to_signal(*items, 5)),
            Block::Dropper { items, .. } | Block::Dispenser { items, .. } => {
                Some(container_items_to_signal(*items, 9))
            }
            _ => None,
        }
    }

    pub fn kind_name(&self) -> String {
        match self {
            Block::Air => "air".into(),
            Block::Solid { material } => material.as_str(),
            Block::Glass => "glass".into(),
            Block::TopSlab => "top_slab".into(),
            Block::Glowstone => "glowstone".into(),
            Block::Target { .. } => "target".into(),
            Block::RedstoneBlock => "redstone_block".into(),
            Block::Obsidian => "obsidian".into(),
            Block::GlazedTerracotta => "glazed_terracotta".into(),
            Block::Slime => "slime".into(),
            Block::Honey => "honey".into(),
            Block::Dust { .. } => "dust".into(),
            Block::Torch { .. } => "torch".into(),
            Block::Repeater { .. } => "repeater".into(),
            Block::Comparator { .. } => "comparator".into(),
            Block::Observer { .. } => "observer".into(),
            Block::Piston { sticky: false, .. } => "piston".into(),
            Block::Piston { sticky: true, .. } => "sticky_piston".into(),
            Block::PistonHead { .. } => "piston_head".into(),
            Block::MovingPiston { .. } => "moving_piston".into(),
            Block::Lamp { .. } => "lamp".into(),
            Block::CopperBulb { .. } => "copper_bulb".into(),
            Block::Lever { .. } => "lever".into(),
            Block::Button { .. } => "button".into(),
            Block::Container { kind, .. } => kind.as_str().into(),
            Block::Hopper { .. } => "hopper".into(),
            Block::Dropper { .. } => "dropper".into(),
            Block::Dispenser { .. } => "dispenser".into(),
            Block::NoteBlock { .. } => "note_block".into(),
            Block::Rail { .. } => "rail".into(),
            Block::Trapdoor { .. } => "trapdoor".into(),
            Block::Door { iron, .. } => if *iron { "iron_door" } else { "oak_door" }.into(),
            Block::FenceGate { .. } => "oak_fence_gate".into(),
            Block::Falling { kind } => kind.as_str(),
            Block::Fluid { kind, .. } => kind.as_str().into(),
            Block::BubbleColumn { .. } => "bubble_column".into(),
            Block::Tnt => "tnt".into(),
            Block::PressurePlate { kind, .. } => kind.as_str().into(),
            Block::Tripwire { .. } => "tripwire".into(),
            Block::SculkSensor { calibrated, .. } => {
                if *calibrated {
                    "calibrated_sculk_sensor".into()
                } else {
                    "sculk_sensor".into()
                }
            }
            Block::DaylightDetector { .. } => "daylight_detector".into(),
        }
    }

    pub const fn resource_cost(&self) -> u32 {
        match self {
            Block::Air | Block::Fluid { .. } | Block::BubbleColumn { .. } => 0,
            Block::Solid { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::NoteBlock { .. }
            | Block::Trapdoor { .. }
            | Block::Door { .. }
            | Block::FenceGate { .. }
            | Block::Falling { .. }
            | Block::Tripwire { .. } => 1,
            Block::Dust { .. } | Block::Lever { .. } | Block::Button { .. } | Block::PressurePlate { .. } => 2,
            Block::Torch { .. } | Block::Target { .. } | Block::Glowstone | Block::GlazedTerracotta => 3,
            Block::Repeater { .. } | Block::Lamp { .. } | Block::Rail { .. } | Block::Dropper { .. } | Block::Tnt => 4,
            Block::Dispenser { .. } => 5,
            Block::Comparator { .. }
            | Block::Observer { .. }
            | Block::RedstoneBlock
            | Block::Container { .. }
            | Block::CopperBulb { .. }
            | Block::DaylightDetector { .. }
            | Block::Piston { sticky: false, .. }
            | Block::Obsidian
            | Block::Slime
            | Block::Honey => 6,
            Block::Piston { sticky: true, .. } | Block::Hopper { .. } | Block::SculkSensor { .. } => 8,
            Block::PistonHead { .. } | Block::MovingPiston { .. } => 0,
        }
    }

    pub fn ascii_char(&self) -> char {
        match self {
            Block::Air => '.',
            Block::Solid { material } => match material {
                Material::Bedrock => '@',
                Material::Wool(_) => 'W',
                Material::Ice | Material::PackedIce | Material::BlueIce => '=',
                Material::SoulSand => 's',
                Material::MagmaBlock => 'm',
                _ => '#',
            },
            Block::Glass => 'g',
            Block::TopSlab => '-',
            Block::Glowstone => 'G',
            Block::Target { .. } => 'X',
            Block::RedstoneBlock => 'R',
            Block::Obsidian => 'O',
            Block::GlazedTerracotta => 'Z',
            Block::Slime => 'S',
            Block::Honey => 'H',
            Block::Dust { power, .. } => {
                if *power == 0 {
                    '+'
                } else {
                    char::from_digit(*power as u32, 16).unwrap_or('*')
                }
            }
            Block::Torch { lit, .. } => if *lit { 'T' } else { 't' },
            Block::Repeater { facing, .. } => match facing {
                Dir::North => '^',
                Dir::East => '>',
                Dir::South => 'v',
                Dir::West => '<',
                _ => 'r',
            },
            Block::Comparator { mode, .. } => match mode {
                ComparatorMode::Compare => 'C',
                ComparatorMode::Subtract => 'c',
            },
            Block::Observer { .. } => 'V',
            Block::Piston { sticky, .. } => if *sticky { 'P' } else { 'p' },
            Block::PistonHead { .. } => '%',
            Block::MovingPiston { .. } => '~',
            Block::Lamp { lit } => if *lit { 'L' } else { 'l' },
            Block::CopperBulb { lit, .. } => if *lit { 'B' } else { 'b' },
            Block::Lever { powered, .. } => if *powered { 'I' } else { 'i' },
            Block::Button { powered, .. } => if *powered { 'U' } else { 'u' },
            Block::Container { .. } => 'K',
            Block::Hopper { .. } => 'h',
            Block::Dropper { .. } => 'D',
            Block::Dispenser { .. } => 'd',
            Block::NoteBlock { .. } => 'N',
            Block::Rail { .. } => '|',
            Block::Trapdoor { .. } | Block::Door { .. } | Block::FenceGate { .. } => '_',
            Block::Falling { .. } => ':',
            Block::Fluid { kind: FluidKind::Water, .. } => '~',
            Block::Fluid { kind: FluidKind::Lava, .. } => '!',
            Block::BubbleColumn { .. } => 'o',
            Block::Tnt => 'E',
            Block::PressurePlate { .. } => '_',
            Block::Tripwire { .. } => '-',
            Block::SculkSensor { .. } => 'Q',
            Block::DaylightDetector { .. } => 'Y',
        }
    }
}

/// Dynamic 3D Physics Entities (Falling Sand/Gravel, Primed TNT, Items, Arrows, Minecarts).
#[derive(Debug, Clone, PartialEq)]
pub enum EntityKind {
    FallingBlock { kind: GravityKind },
    PrimedTnt { fuse: u16 },
    Item { name: String, count: u16 },
    Arrow { stuck: bool },
    Minecart { axis: RailAxis },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub id: u32,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub kind: EntityKind,
    pub age: u64,
    pub on_ground: bool,
    pub alive: bool,
}

impl Entity {
    pub fn block_pos(&self) -> Pos {
        Pos::new(
            self.pos[0].floor() as i32,
            self.pos[1].floor() as i32,
            self.pos[2].floor() as i32,
        )
    }

    pub fn kind_name(&self) -> &'static str {
        match &self.kind {
            EntityKind::FallingBlock { .. } => "falling_block",
            EntityKind::PrimedTnt { .. } => "primed_tnt",
            EntityKind::Item { .. } => "item",
            EntityKind::Arrow { .. } => "arrow",
            EntityKind::Minecart { .. } => "minecart",
        }
    }
}

pub fn container_items_to_signal(items: u16, slots: u8) -> u8 {
    if items == 0 || slots == 0 {
        return 0;
    }
    let max_items = (slots as u32) * 64;
    let clamped = (items as u32).min(max_items);
    let sig = 1 + (14 * clamped) / max_items;
    sig.min(15) as u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortKind {
    Digital,
    Analog,
    BlockState,
}

impl PortKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            PortKind::Digital => "digital",
            PortKind::Analog => "analog",
            PortKind::BlockState => "block_state",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "digital" | "bool" | "boolean" => Some(PortKind::Digital),
            "analog" | "ss" | "signal" => Some(PortKind::Analog),
            "block_state" | "block" => Some(PortKind::BlockState),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    pub pos: Pos,
    pub kind: PortKind,
    pub is_input: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min: Pos,
    pub max: Pos,
}

impl Bounds {
    pub fn new(min: Pos, max: Pos) -> Self {
        Self { min, max }
    }

    pub fn width(&self) -> i32 {
        (self.max.x - self.min.x + 1).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.max.y - self.min.y + 1).max(0)
    }

    pub fn depth(&self) -> i32 {
        (self.max.z - self.min.z + 1).max(0)
    }

    pub fn volume(&self) -> u64 {
        (self.width() as u64) * (self.height() as u64) * (self.depth() as u64)
    }

    pub fn footprint(&self) -> u64 {
        (self.width() as u64) * (self.depth() as u64)
    }

    pub fn contains(&self, p: Pos) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }
}

/// Complete Redstone + Physics Contraption representation.
#[derive(Debug, Clone, PartialEq)]
pub struct Circuit {
    pub name: String,
    pub version: MinecraftVersion,
    pub world_time: u64, // 0..24000 for DaylightDetector
    pub blocks: BTreeMap<Pos, Block>,
    pub entities: Vec<Entity>,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

impl Circuit {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: MinecraftVersion::Java1_21,
            world_time: 6000, // Noon default
            blocks: BTreeMap::new(),
            entities: Vec::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
        }
    }

    pub fn with_version(mut self, version: MinecraftVersion) -> Self {
        self.version = version;
        self
    }

    pub fn set(&mut self, pos: Pos, block: Block) {
        if matches!(block, Block::Air) {
            self.blocks.remove(&pos);
        } else {
            self.blocks.insert(pos, block);
        }
    }

    pub fn get(&self, pos: Pos) -> &Block {
        self.blocks.get(&pos).unwrap_or(&Block::Air)
    }

    pub fn get_mut(&mut self, pos: Pos) -> Option<&mut Block> {
        self.blocks.get_mut(&pos)
    }

    pub fn add_entity(&mut self, pos: [f64; 3], vel: [f64; 3], kind: EntityKind) {
        let id = (self.entities.len() as u32) + 1;
        self.entities.push(Entity {
            id,
            pos,
            vel,
            kind,
            age: 0,
            on_ground: false,
            alive: true,
        });
    }

    pub fn add_input(&mut self, name: impl Into<String>, pos: Pos, kind: PortKind) {
        self.inputs.push(Port {
            name: name.into(),
            pos,
            kind,
            is_input: true,
        });
    }

    pub fn add_output(&mut self, name: impl Into<String>, pos: Pos, kind: PortKind) {
        self.outputs.push(Port {
            name: name.into(),
            pos,
            kind,
            is_input: false,
        });
    }

    pub fn bounds(&self) -> Option<Bounds> {
        let mut iter = self.blocks.keys();
        let first = *iter.next()?;
        let mut min = first;
        let mut max = first;
        for &p in iter {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            min.z = min.z.min(p.z);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            max.z = max.z.max(p.z);
        }
        Some(Bounds::new(min, max))
    }

    pub fn volume(&self) -> u64 {
        self.bounds().map(|b| b.volume()).unwrap_or(0)
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn component_count(&self) -> usize {
        self.blocks
            .values()
            .filter(|b| !matches!(b, Block::Air | Block::Solid { .. }))
            .count()
    }

    pub fn resource_cost(&self) -> u32 {
        self.blocks.values().map(|b| b.resource_cost()).sum()
    }

    pub fn is_port_pos(&self, pos: Pos) -> bool {
        self.inputs.iter().any(|p| p.pos == pos) || self.outputs.iter().any(|p| p.pos == pos)
    }

    pub fn port_positions_map(&self) -> HashMap<Pos, &Port> {
        let mut m = HashMap::new();
        for p in &self.inputs {
            m.insert(p.pos, p);
        }
        for p in &self.outputs {
            m.insert(p.pos, p);
        }
        m
    }

    pub fn translated(&self, dx: i32, dy: i32, dz: i32) -> Self {
        let mut out = Circuit::new(self.name.clone()).with_version(self.version);
        out.world_time = self.world_time;
        for (&pos, blk) in &self.blocks {
            out.blocks.insert(pos.add(dx, dy, dz), blk.clone());
        }
        for e in &self.entities {
            let mut ne = e.clone();
            ne.pos[0] += dx as f64;
            ne.pos[1] += dy as f64;
            ne.pos[2] += dz as f64;
            out.entities.push(ne);
        }
        for p in &self.inputs {
            out.inputs.push(Port {
                name: p.name.clone(),
                pos: p.pos.add(dx, dy, dz),
                kind: p.kind,
                is_input: true,
            });
        }
        for p in &self.outputs {
            out.outputs.push(Port {
                name: p.name.clone(),
                pos: p.pos.add(dx, dy, dz),
                kind: p.kind,
                is_input: false,
            });
        }
        out
    }

    pub fn render_ascii(&self) -> String {
        let Some(b) = self.bounds() else {
            return format!("Circuit '{}' [{}] (empty)\n", self.name, self.version);
        };
        let mut s = String::new();
        s.push_str(&format!(
            "Circuit '{}' [{}] | Bounds: {}x{}x{} (vol={}) | Blocks={} Components={} Entities={} Cost={}\n",
            self.name,
            self.version,
            b.width(),
            b.height(),
            b.depth(),
            b.volume(),
            self.block_count(),
            self.component_count(),
            self.entities.len(),
            self.resource_cost()
        ));
        for y in b.min.y..=b.max.y {
            s.push_str(&format!(
                "--- Y={} (X: {}..{}, Z: {}..{}) ---\n",
                y, b.min.x, b.max.x, b.min.z, b.max.z
            ));
            for z in b.min.z..=b.max.z {
                s.push_str(&format!("z={:>2} ", z));
                for x in b.min.x..=b.max.x {
                    let ch = self.get(Pos::new(x, y, z)).ascii_char();
                    s.push(ch);
                    s.push(' ');
                }
                s.push('\n');
            }
        }
        if !self.inputs.is_empty() {
            s.push_str("Inputs: ");
            for p in &self.inputs {
                s.push_str(&format!("{}@{}({}) ", p.name, p.pos, p.kind.as_str()));
            }
            s.push('\n');
        }
        if !self.outputs.is_empty() {
            s.push_str("Outputs: ");
            for p in &self.outputs {
                s.push_str(&format!("{}@{}({}) ", p.name, p.pos, p.kind.as_str()));
            }
            s.push('\n');
        }
        s
    }
}
