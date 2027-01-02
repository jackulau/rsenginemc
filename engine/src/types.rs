use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::storage::Inventory;
use crate::versions::{MinecraftVersion, VersionRules};

/// 3D integer coordinate in Minecraft coordinate system:
/// -Z = North, +X = East, +Z = South, -X = West, +Y = Up, -Y = Down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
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

    /// Exact Mojang Java `NeighborUpdater.UPDATE_ORDER` (W, E, D, U, N, S).
    pub const UPDATE_ORDER: [Dir; 6] = [
        Dir::West,
        Dir::East,
        Dir::Down,
        Dir::Up,
        Dir::North,
        Dir::South,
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
    EmeraldBlock,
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
            Material::EmeraldBlock => "emerald_block".into(),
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
            "emerald_block" => Some(Material::EmeraldBlock),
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
        !matches!(self, Material::Ice | Material::TintedGlass | Material::SeaLantern)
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
            | Material::EmeraldBlock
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
    ChippedAnvil,
    DamagedAnvil,
    PointedDripstone,
    DragonEgg,
    Scaffolding,
}

impl GravityKind {
    pub fn as_str(self) -> String {
        match self {
            GravityKind::Sand => "sand".into(),
            GravityKind::RedSand => "red_sand".into(),
            GravityKind::Gravel => "gravel".into(),
            GravityKind::ConcretePowder(c) => format!("{}_concrete_powder", DYE_NAMES[(c as usize) % 16]),
            GravityKind::Anvil => "anvil".into(),
            GravityKind::ChippedAnvil => "chipped_anvil".into(),
            GravityKind::DamagedAnvil => "damaged_anvil".into(),
            GravityKind::PointedDripstone => "pointed_dripstone".into(),
            GravityKind::DragonEgg => "dragon_egg".into(),
            GravityKind::Scaffolding => "scaffolding".into(),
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
            "chipped_anvil" => Some(GravityKind::ChippedAnvil),
            "damaged_anvil" => Some(GravityKind::DamagedAnvil),
            "pointed_dripstone" => Some(GravityKind::PointedDripstone),
            "dragon_egg" => Some(GravityKind::DragonEgg),
            "scaffolding" => Some(GravityKind::Scaffolding),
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

    pub const fn is_anvil(self) -> bool {
        matches!(self, GravityKind::Anvil | GravityKind::ChippedAnvil | GravityKind::DamagedAnvil)
    }

    pub const fn blast_resistance(self) -> f32 {
        match self {
            GravityKind::Anvil | GravityKind::ChippedAnvil | GravityKind::DamagedAnvil => 1200.0,
            GravityKind::DragonEgg => 9.0,
            GravityKind::PointedDripstone => 1.5,
            GravityKind::Gravel => 0.6,
            GravityKind::Scaffolding => 0.0,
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
    Composter,  // fill level 0..8, non-conductor, movable in BOTH Java & Bedrock!
    Cauldron,   // fill level 0..3, non-conductor, movable in BOTH Java & Bedrock!
    Crafter,     // 0..9 occupied/disabled slots, solid opaque (1.21)
    ShulkerBox,  // 27 slots, non-conductor, breaks/drops when pushed by piston (Storage Tech!)
    Shelf,       // 3 slots, 3-bit binary comparator 0..7 (Java 1.21.9+ / 26.1 "The Copper Age"!)
    CopperChest, // 27 slots, oxidizable storage chest sorted by Copper Golems (Java 1.21.9+ / 26.1!)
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
            ContainerKind::ShulkerBox => "shulker_box",
            ContainerKind::Shelf => "shelf",
            ContainerKind::CopperChest => "copper_chest",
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
            "shulker_box" => Some(ContainerKind::ShulkerBox),
            "shelf" => Some(ContainerKind::Shelf),
            "copper_chest" => Some(ContainerKind::CopperChest),
            _ if clean.ends_with("_shulker_box") => Some(ContainerKind::ShulkerBox),
            _ if clean.ends_with("_shelf") => Some(ContainerKind::Shelf),
            _ if clean.ends_with("_copper_chest") => Some(ContainerKind::CopperChest),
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
            | ContainerKind::CopperChest
            | ContainerKind::Furnace
            | ContainerKind::Lectern
            | ContainerKind::ShulkerBox => 15,
            ContainerKind::Composter => 8,
            ContainerKind::Cauldron => 3,
            ContainerKind::Crafter => 9,
            ContainerKind::Shelf => 7, // 3-bit binary bitmask (slot0=1, slot1=2, slot2=4)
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
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
    AscendingEast,
    AscendingWest,
    AscendingNorth,
    AscendingSouth,
}

impl RailAxis {
    pub const fn as_str(self) -> &'static str {
        match self {
            RailAxis::NorthSouth => "north_south",
            RailAxis::EastWest => "east_west",
            RailAxis::NorthEast => "north_east",
            RailAxis::NorthWest => "north_west",
            RailAxis::SouthEast => "south_east",
            RailAxis::SouthWest => "south_west",
            RailAxis::AscendingEast => "ascending_east",
            RailAxis::AscendingWest => "ascending_west",
            RailAxis::AscendingNorth => "ascending_north",
            RailAxis::AscendingSouth => "ascending_south",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "north_south" | "ns" | "z" => Some(RailAxis::NorthSouth),
            "east_west" | "ew" | "x" => Some(RailAxis::EastWest),
            "north_east" | "ne" => Some(RailAxis::NorthEast),
            "north_west" | "nw" => Some(RailAxis::NorthWest),
            "south_east" | "se" => Some(RailAxis::SouthEast),
            "south_west" | "sw" => Some(RailAxis::SouthWest),
            "ascending_east" => Some(RailAxis::AscendingEast),
            "ascending_west" => Some(RailAxis::AscendingWest),
            "ascending_north" => Some(RailAxis::AscendingNorth),
            "ascending_south" => Some(RailAxis::AscendingSouth),
            _ => None,
        }
    }

    pub const fn dirs(self) -> [Dir; 2] {
        match self {
            RailAxis::NorthSouth | RailAxis::AscendingNorth | RailAxis::AscendingSouth => [Dir::North, Dir::South],
            RailAxis::EastWest | RailAxis::AscendingEast | RailAxis::AscendingWest => [Dir::East, Dir::West],
            RailAxis::NorthEast => [Dir::North, Dir::East],
            RailAxis::NorthWest => [Dir::North, Dir::West],
            RailAxis::SouthEast => [Dir::South, Dir::East],
            RailAxis::SouthWest => [Dir::South, Dir::West],
        }
    }

    pub const fn is_curve(self) -> bool {
        matches!(
            self,
            RailAxis::NorthEast | RailAxis::NorthWest | RailAxis::SouthEast | RailAxis::SouthWest
        )
    }

    pub const fn ascending_dir(self) -> Option<Dir> {
        match self {
            RailAxis::AscendingEast => Some(Dir::East),
            RailAxis::AscendingWest => Some(Dir::West),
            RailAxis::AscendingNorth => Some(Dir::North),
            RailAxis::AscendingSouth => Some(Dir::South),
            _ => None,
        }
    }

    pub const fn is_same_powered_line(self, other: Self) -> bool {
        let a_ns = matches!(self, RailAxis::NorthSouth | RailAxis::AscendingNorth | RailAxis::AscendingSouth);
        let b_ns = matches!(other, RailAxis::NorthSouth | RailAxis::AscendingNorth | RailAxis::AscendingSouth);
        let a_ew = matches!(self, RailAxis::EastWest | RailAxis::AscendingEast | RailAxis::AscendingWest);
        let b_ew = matches!(other, RailAxis::EastWest | RailAxis::AscendingEast | RailAxis::AscendingWest);
        (a_ns && b_ns) || (a_ew && b_ew)
    }
}

/// Bitflags storing real Minecraft redstone & physics semantics for any of Minecraft's 1,097+ blocks.
pub const MC_FLAG_CONDUCTIVE: u8 = 1 << 0;
pub const MC_FLAG_TRANSPARENT: u8 = 1 << 1;
pub const MC_FLAG_STURDY_TOP: u8 = 1 << 2;
pub const MC_FLAG_IMMOVABLE: u8 = 1 << 3;
pub const MC_FLAG_NON_STICKY: u8 = 1 << 4;
pub const MC_FLAG_COLLIDABLE: u8 = 1 << 5;
pub const MC_FLAG_WATER_BREAK: u8 = 1 << 6;
pub const MC_FLAG_UPWARD_DIODE: u8 = 1 << 7;

/// Classify any Minecraft block ID + blockstate properties into exact vanilla physics & redstone flags.
pub fn classify_mc_block_flags(id: &str, props: &BTreeMap<String, String>) -> u8 {
    let clean = id.strip_prefix("minecraft:").unwrap_or(id);

    // 1. Slabs: double = full conductor; top = non-conductive upward diode + sturdy top; bottom = non-conductive
    if clean.ends_with("_slab") {
        return match props.get("type").map(|s| s.as_str()) {
            Some("double") => MC_FLAG_CONDUCTIVE | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE,
            Some("top") => MC_FLAG_TRANSPARENT | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE | MC_FLAG_UPWARD_DIODE,
            _ => MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE,
        };
    }

    // 2. Stairs: top-half = sturdy top + upward diode; bottom-half = non-conductive
    if clean.ends_with("_stairs") {
        return if props.get("half").map(|s| s.as_str()) == Some("top") {
            MC_FLAG_TRANSPARENT | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE | MC_FLAG_UPWARD_DIODE
        } else {
            MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE
        };
    }

    // 3. Stained glass: transparent upward-only diode (Java), collidable, sturdy top
    if clean.ends_with("_stained_glass") || clean == "glass" {
        return MC_FLAG_TRANSPARENT | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE | MC_FLAG_UPWARD_DIODE;
    }

    // 4. Glazed terracotta (all 16 colors): full conductor, push-only non-sticky
    if clean.ends_with("_glazed_terracotta") {
        return MC_FLAG_CONDUCTIVE | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE | MC_FLAG_NON_STICKY;
    }

    // 5. Universally immovable special blocks (immovable on BOTH Java & Bedrock)
    if matches!(
        clean,
        "command_block"
            | "repeating_command_block"
            | "chain_command_block"
            | "structure_block"
            | "jigsaw"
            | "barrier"
            | "light"
            | "spawner"
            | "trial_spawner"
            | "vault"
            | "end_portal_frame"
            | "end_portal"
            | "end_gateway"
            | "nether_portal"
            | "reinforced_deepslate"
            | "respawn_anchor"
            | "enchanting_table"
            | "beacon"
            | "ender_chest"
            | "obsidian"
            | "bedrock"
            | "crying_obsidian"
            | "sculk_sensor"
            | "calibrated_sculk_sensor"
            | "piston_head"
            | "moving_piston"
            | "sculk_shrieker"
            | "sculk_catalyst"
    ) {
        let non_solid = matches!(
            clean,
            "enchanting_table" | "beacon" | "ender_chest" | "end_portal_frame" | "end_portal" | "end_gateway" | "nether_portal" | "light"
        );
        let coll = !matches!(clean, "end_portal" | "end_gateway" | "nether_portal" | "light");
        let mut f = MC_FLAG_IMMOVABLE;
        if coll {
            f |= MC_FLAG_COLLIDABLE;
        }
        if non_solid {
            f |= MC_FLAG_TRANSPARENT;
        } else {
            f |= MC_FLAG_CONDUCTIVE | MC_FLAG_STURDY_TOP;
        }
        return f;
    }

    // 5a. Tile-entity custom blocks: immovable on Java, MOVABLE on Bedrock (`is_piston_movable_in` checks `rules.movable_tile_entities`!)
    // Note: `decorated_pot` has PushReaction.DESTROY on BOTH Java & Bedrock (breaks when pushed!).
    if matches!(
        clean,
        "jukebox"
            | "chiseled_bookshelf"
            | "decorated_pot"
            | "beehive"
            | "bee_nest"
            | "brewing_stand"
            | "blast_furnace"
            | "smoker"
            | "trapped_chest"
            | "lectern"
            | "campfire"
            | "soul_campfire"
            | "suspicious_sand"
            | "suspicious_gravel"
    ) {
        let non_solid = matches!(
            clean,
            "brewing_stand" | "campfire" | "soul_campfire" | "decorated_pot" | "trapped_chest" | "lectern"
        );
        let mut f = MC_FLAG_COLLIDABLE;
        if non_solid {
            f |= MC_FLAG_TRANSPARENT;
        } else {
            f |= MC_FLAG_CONDUCTIVE | MC_FLAG_STURDY_TOP;
        }
        return f;
    }

    // 5a2. Transparent non-conductor full/box blocks (`glowstone`, `honey_block`, `tnt`, dyed `*_shulker_box`)
    if clean == "glowstone" || clean == "honey_block" {
        return MC_FLAG_TRANSPARENT | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE | MC_FLAG_UPWARD_DIODE;
    }
    if clean == "tnt" || clean == "shulker_box" || clean.ends_with("_shulker_box") {
        return MC_FLAG_TRANSPARENT | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE;
    }

    // 5b. Signs & banners: non-collidable to entities, yet BLOCK water & lava flow (exact Mojang lava-blade & water-gate physics!)
    if clean.ends_with("_sign") || clean.ends_with("_banner") {
        return MC_FLAG_TRANSPARENT;
    }

    // 5c. Underwater plants, passable climbables, powder snow & 1.17+ rails (never washed away by water!)
    if matches!(
        clean,
        "seagrass" | "tall_seagrass" | "kelp" | "kelp_plant" | "powder_snow" | "scaffolding" | "rail" | "ladder"
    ) {
        return MC_FLAG_TRANSPARENT;
    }

    // 5d. Oxidized / waxed custom Copper Bulbs: non-conductive upward diode + sturdy top!
    if clean.ends_with("copper_bulb") {
        return MC_FLAG_TRANSPARENT | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE | MC_FLAG_UPWARD_DIODE;
    }

    // 5e. Custom Daylight Detector: 6/16-tall transparent block entity (non-conductive, sky-light transparent)!
    if clean == "daylight_detector" {
        return MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE;
    }

    // 5f. Big Dripleaf (1.17+): collidable top leaf platform until `tilt == "full"`, then empty collision!
    if clean == "big_dripleaf" {
        let is_full = props.get("tilt").map(|s| s == "full").unwrap_or(false);
        return if is_full {
            MC_FLAG_TRANSPARENT | MC_FLAG_WATER_BREAK
        } else {
            MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE | MC_FLAG_WATER_BREAK
        };
    }

    // 5g. Snow layers (`layers=1..8`): 1=non-collidable, 2..7=collidable partial height, 8=full conductive cube!
    if clean == "snow" {
        let layers = props.get("layers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1).clamp(1, 8);
        return match layers {
            1 => MC_FLAG_TRANSPARENT | MC_FLAG_WATER_BREAK,
            2..=7 => MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE | MC_FLAG_WATER_BREAK,
            _ => MC_FLAG_CONDUCTIVE | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE,
        };
    }

    // 6. Non-collidable decorative, plants, torches, carpets, crops, and custom redstone components
    if clean.ends_with("_carpet")
        || clean.ends_with("_sapling")
        || clean.ends_with("_tulip")
        || clean.ends_with("_coral")
        || clean.ends_with("_coral_fan")
        || clean.ends_with("_torch")
        || clean.ends_with("_bush")
        || clean.ends_with("_vine")
        || clean.ends_with("_vines")
        || clean.ends_with("_vines_plant")
        || clean.ends_with("_roots")
        || clean.ends_with("_fungus")
        || clean.ends_with("_sprouts")
        || clean.ends_with("_button")
        || clean.ends_with("_pressure_plate")
        || clean.ends_with("_amethyst_bud")
        || clean.starts_with("potted_")
        || matches!(
            clean,
            "torch"
                | "wall_torch"
                | "redstone_wire"
                | "redstone_torch"
                | "redstone_wall_torch"
                | "repeater"
                | "comparator"
                | "lever"
                | "tripwire"
                | "tripwire_hook"
                | "flower_pot"
                | "amethyst_cluster"
                | "snow"
                | "poppy"
                | "dandelion"
                | "blue_orchid"
                | "allium"
                | "azure_bluet"
                | "oxeye_daisy"
                | "cornflower"
                | "lily_of_the_valley"
                | "wither_rose"
                | "torchflower"
                | "open_eyeblossom"
                | "closed_eyeblossom"
                | "sunflower"
                | "lilac"
                | "rose_bush"
                | "peony"
                | "pitcher_plant"
                | "short_grass"
                | "tall_grass"
                | "fern"
                | "large_fern"
                | "dead_bush"
                | "vine"
                | "glow_lichen"
                | "sculk_vein"
                | "resin_clump"
                | "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "nether_wart"
                | "sugar_cane"
                | "brown_mushroom"
                | "red_mushroom"
                | "cobweb"
                | "fire"
                | "soul_fire"
                | "ladder"
                | "spore_blossom"
                | "pink_petals"
                | "lily_pad"
                | "frogspawn"
                | "small_dripleaf"
                | "bamboo"
                | "bamboo_sapling"
        )
    {
        return MC_FLAG_TRANSPARENT | MC_FLAG_WATER_BREAK;
    }

    // 6a. Cocoa pods (attached to jungle logs): transparent, collidable, water-breakable & piston-destroyed!
    if clean == "cocoa" {
        return MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE | MC_FLAG_WATER_BREAK;
    }

    // 6b. Custom trapdoors (spruce_trapdoor, birch_trapdoor, etc.): transparent; collidable only when closed
    if clean.ends_with("_trapdoor") {
        let is_open = props.get("open").map(|s| s == "true").unwrap_or(false);
        return if is_open {
            MC_FLAG_TRANSPARENT
        } else {
            MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE
        };
    }

    // 7. Transparent/non-full collidable blocks (leaves, fences, walls, panes, bars, lanterns, chains, beds, candles, pots, etc.)
    if clean.ends_with("_leaves")
        || clean.ends_with("_fence")
        || clean.ends_with("_wall")
        || clean.ends_with("_glass_pane")
        || clean.ends_with("_bed")
        || clean.ends_with("_candle")
        || clean.ends_with("_candle_cake")
        || clean.ends_with("_head")
        || clean.ends_with("_skull")
        || clean.ends_with("_amethyst_bud")
        || clean.starts_with("potted_")
        || clean.contains("_grate")
        || matches!(
            clean,
            "iron_bars"
                | "glass_pane"
                | "chain"
                | "lantern"
                | "soul_lantern"
                | "bell"
                | "chipped_anvil"
                | "damaged_anvil"
                | "grindstone"
                | "stonecutter"
                | "conduit"
                | "lightning_rod"
                | "end_rod"
                | "cactus"
                | "cake"
                | "flower_pot"
                | "dragon_egg"
                | "turtle_egg"
                | "sniffer_egg"
                | "sea_pickle"
                | "amethyst_cluster"
                | "pointed_dripstone"
                | "heavy_core"
                | "farmland"
                | "dirt_path"
                | "chorus_plant"
                | "chorus_flower"
                | "azalea"
                | "flowering_azalea"
                | "mangrove_roots"
        )
    {
        return MC_FLAG_TRANSPARENT | MC_FLAG_COLLIDABLE;
    }

    // Default: standard full opaque solid Minecraft block (all stone, wood, brick, copper, ore, terracotta, prismarine, etc.)
    MC_FLAG_CONDUCTIVE | MC_FLAG_STURDY_TOP | MC_FLAG_COLLIDABLE
}

/// Zero-allocation native leaf species enum (1 byte!) for `Block::Leaves`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LeafKind {
    Oak,
    Spruce,
    Birch,
    Jungle,
    Acacia,
    DarkOak,
    Mangrove,
    Cherry,
    Azalea,
    FloweringAzalea,
    PaleOak,
}

impl LeafKind {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Oak => "oak_leaves",
            Self::Spruce => "spruce_leaves",
            Self::Birch => "birch_leaves",
            Self::Jungle => "jungle_leaves",
            Self::Acacia => "acacia_leaves",
            Self::DarkOak => "dark_oak_leaves",
            Self::Mangrove => "mangrove_leaves",
            Self::Cherry => "cherry_leaves",
            Self::Azalea => "azalea_leaves",
            Self::FloweringAzalea => "flowering_azalea_leaves",
            Self::PaleOak => "pale_oak_leaves",
        }
    }

    #[inline]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "oak_leaves" => Some(Self::Oak),
            "spruce_leaves" => Some(Self::Spruce),
            "birch_leaves" => Some(Self::Birch),
            "jungle_leaves" => Some(Self::Jungle),
            "acacia_leaves" => Some(Self::Acacia),
            "dark_oak_leaves" => Some(Self::DarkOak),
            "mangrove_leaves" => Some(Self::Mangrove),
            "cherry_leaves" => Some(Self::Cherry),
            "azalea_leaves" => Some(Self::Azalea),
            "flowering_azalea_leaves" => Some(Self::FloweringAzalea),
            "pale_oak_leaves" => Some(Self::PaleOak),
            _ => None,
        }
    }

    #[inline]
    pub const fn sapling_drop(self) -> Option<&'static str> {
        match self {
            Self::Oak => Some("oak_sapling"),
            Self::Spruce => Some("spruce_sapling"),
            Self::Birch => Some("birch_sapling"),
            Self::Jungle => Some("jungle_sapling"),
            Self::Acacia => Some("acacia_sapling"),
            Self::DarkOak => Some("dark_oak_sapling"),
            Self::Mangrove => Some("mangrove_propagule"),
            Self::Cherry => Some("cherry_sapling"),
            Self::Azalea => Some("azalea"),
            Self::FloweringAzalea => Some("flowering_azalea"),
            Self::PaleOak => Some("pale_oak_sapling"),
        }
    }
}

/// Zero-allocation inline storage for blocks carried inside `Block::MovingPiston` (B36).
/// Keeps `size_of::<Block>()` unchanged while eliminating `Box::new`/`drop` heap churn on every piston stroke!
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MovedBlock {
    Air,
    Solid(Material),
    Glass,
    TopSlab,
    Glowstone,
    Obsidian,
    GlazedTerracotta,
    Slime,
    Honey,
    RedstoneBlock,
    Observer { facing: Dir, powered: bool },
    Piston { facing: Dir, sticky: bool, extended: bool },
    PistonHead { facing: Dir, sticky: bool },
    Lamp { lit: bool },
    CopperBulb { lit: bool, powered: bool },
    Target { power: u8 },
    NoteBlock { powered: bool, note: u8 },
    Tnt,
    Falling { kind: GravityKind },
    Container { kind: ContainerKind, signal: u8, items: u16 },
    Hopper { facing: Dir, items: u16, cooldown: u8, locked: bool },
    Dropper { facing: Dir, items: u16, triggered: bool },
    Dispenser { facing: Dir, payload: DispenserPayload, items: u16, triggered: bool },
    Rail { kind: RailKind, axis: RailAxis, powered: bool },
    Trapdoor { open: bool },
    FenceGate { open: bool },
    DaylightDetector { inverted: bool, power: u8 },
    Leaves { kind: LeafKind, distance: u8, persistent: bool, waterlogged: bool },
    Boxed(Box<Block>),
}

impl MovedBlock {
    #[inline]
    pub fn from_block(blk: Block) -> Self {
        match blk {
            Block::Air => Self::Air,
            Block::Solid { material } => Self::Solid(material),
            Block::Glass => Self::Glass,
            Block::TopSlab => Self::TopSlab,
            Block::Glowstone => Self::Glowstone,
            Block::Obsidian => Self::Obsidian,
            Block::GlazedTerracotta => Self::GlazedTerracotta,
            Block::Slime => Self::Slime,
            Block::Honey => Self::Honey,
            Block::RedstoneBlock => Self::RedstoneBlock,
            Block::Observer { facing, powered } => Self::Observer { facing, powered },
            Block::Piston { facing, sticky, extended } => Self::Piston { facing, sticky, extended },
            Block::PistonHead { facing, sticky } => Self::PistonHead { facing, sticky },
            Block::Lamp { lit } => Self::Lamp { lit },
            Block::CopperBulb { lit, powered } => Self::CopperBulb { lit, powered },
            Block::Target { power } => Self::Target { power },
            Block::NoteBlock { powered, note } => Self::NoteBlock { powered, note },
            Block::Tnt => Self::Tnt,
            Block::Falling { kind } => Self::Falling { kind },
            Block::Container { kind, signal, items } => Self::Container { kind, signal, items },
            Block::Hopper { facing, items, cooldown, locked } => Self::Hopper { facing, items, cooldown, locked },
            Block::Dropper { facing, items, triggered } => Self::Dropper { facing, items, triggered },
            Block::Dispenser { facing, payload, items, triggered } => Self::Dispenser { facing, payload, items, triggered },
            Block::Rail { kind, axis, powered } => Self::Rail { kind, axis, powered },
            Block::Trapdoor { open } => Self::Trapdoor { open },
            Block::FenceGate { open } => Self::FenceGate { open },
            Block::DaylightDetector { inverted, power } => Self::DaylightDetector { inverted, power },
            Block::Leaves { kind, distance, persistent, waterlogged } => Self::Leaves { kind, distance, persistent, waterlogged },
            other => Self::Boxed(Box::new(other)),
        }
    }

    #[inline]
    pub fn into_block(self) -> Block {
        match self {
            Self::Air => Block::Air,
            Self::Solid(material) => Block::Solid { material },
            Self::Glass => Block::Glass,
            Self::TopSlab => Block::TopSlab,
            Self::Glowstone => Block::Glowstone,
            Self::Obsidian => Block::Obsidian,
            Self::GlazedTerracotta => Block::GlazedTerracotta,
            Self::Slime => Block::Slime,
            Self::Honey => Block::Honey,
            Self::RedstoneBlock => Block::RedstoneBlock,
            Self::Observer { facing, powered } => Block::Observer { facing, powered },
            Self::Piston { facing, sticky, extended } => Block::Piston { facing, sticky, extended },
            Self::PistonHead { facing, sticky } => Block::PistonHead { facing, sticky },
            Self::Lamp { lit } => Block::Lamp { lit },
            Self::CopperBulb { lit, powered } => Block::CopperBulb { lit, powered },
            Self::Target { power } => Block::Target { power },
            Self::NoteBlock { powered, note } => Block::NoteBlock { powered, note },
            Self::Tnt => Block::Tnt,
            Self::Falling { kind } => Block::Falling { kind },
            Self::Container { kind, signal, items } => Block::Container { kind, signal, items },
            Self::Hopper { facing, items, cooldown, locked } => Block::Hopper { facing, items, cooldown, locked },
            Self::Dropper { facing, items, triggered } => Block::Dropper { facing, items, triggered },
            Self::Dispenser { facing, payload, items, triggered } => Block::Dispenser { facing, payload, items, triggered },
            Self::Rail { kind, axis, powered } => Block::Rail { kind, axis, powered },
            Self::Trapdoor { open } => Block::Trapdoor { open },
            Self::FenceGate { open } => Block::FenceGate { open },
            Self::DaylightDetector { inverted, power } => Block::DaylightDetector { inverted, power },
            Self::Leaves { kind, distance, persistent, waterlogged } => Block::Leaves { kind, distance, persistent, waterlogged },
            Self::Boxed(b) => *b,
        }
    }
}

/// Complete Minecraft Block Catalog (Redstone + Real Materials + Physics + Fluids + Wireless Sensors + All 1,097 Vanilla Blocks).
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
        moved: MovedBlock,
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
    /// Direct redstone power (`power`: distance-based 1..15) is distinct from comparator output (`frequency`: 1..15).
    SculkSensor {
        calibrated: bool,
        facing: Dir,
        power: u8,
        frequency: u8,
        cooldown: u8,
    },
    /// Daylight Detector driven by world `time_of_day` (0..24000).
    DaylightDetector {
        inverted: bool,
        power: u8,
    },
    /// Zero-allocation native Leaf block (Oak/Spruce/Birch/Jungle/Acacia/DarkOak/Mangrove/Cherry/Azalea/PaleOak).
    Leaves {
        kind: LeafKind,
        distance: u8,
        persistent: bool,
        waterlogged: bool,
    },
    /// Universal Minecraft block preserving exact vanilla ID, blockstate properties, and physics/redstone flags.
    Custom {
        id: String,
        props: BTreeMap<String, String>,
        flags: u8,
    },
}

impl Block {
    pub fn custom(id: impl Into<String>, props: BTreeMap<String, String>) -> Self {
        let raw = id.into();
        let clean = raw.strip_prefix("minecraft:").unwrap_or(&raw).to_ascii_lowercase();
        if let Some(lkind) = LeafKind::from_str(&clean) {
            if props.keys().all(|k| matches!(k.as_str(), "distance" | "persistent" | "waterlogged")) {
                let distance = props
                    .get("distance")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(7)
                    .clamp(1, 7);
                let persistent = props.get("persistent").map(String::as_str) == Some("true");
                let waterlogged = props.get("waterlogged").map(String::as_str) == Some("true");
                return Block::Leaves {
                    kind: lkind,
                    distance,
                    persistent,
                    waterlogged,
                };
            }
        }
        let flags = classify_mc_block_flags(&clean, &props);
        Block::Custom {
            id: clean,
            props,
            flags,
        }
    }

    #[inline]
    pub const fn leaves(kind: LeafKind, distance: u8, persistent: bool, waterlogged: bool) -> Self {
        Block::Leaves {
            kind,
            distance,
            persistent,
            waterlogged,
        }
    }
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

    pub fn is_waterlogged(&self) -> bool {
        match self {
            Block::Leaves { waterlogged, .. } => *waterlogged,
            Block::Custom { props, .. } => props.get("waterlogged").map(String::as_str) == Some("true"),
            _ => false,
        }
    }

    pub fn is_water(&self) -> bool {
        matches!(
            self,
            Block::Fluid {
                kind: FluidKind::Water,
                ..
            } | Block::BubbleColumn { .. }
        ) || self.is_waterlogged()
    }

    /// Version-aware waterlogging check (1.13+ waterlogging, 1.17+ waterloggable rails!).
    pub fn is_waterloggable_in(&self, rules: VersionRules) -> bool {
        if !rules.has_bubble_columns {
            return false; // Waterlogging introduced in Java 1.13 Update Aquatic!
        }
        match self {
            Block::Rail { .. } => rules.waterloggable_rails,
            Block::Custom { id, .. } if id == "rail" || id.ends_with("_rail") => {
                rules.waterloggable_rails
            }
            _ => self.is_waterloggable(),
        }
    }

    pub fn is_waterloggable(&self) -> bool {
        match self {
            Block::Trapdoor { .. }
            | Block::TopSlab
            | Block::Rail { .. }
            | Block::SculkSensor { .. }
            | Block::Leaves { .. }
            | Block::Container {
                kind: ContainerKind::Chest | ContainerKind::CopperChest,
                ..
            } => true,
            Block::Custom { id, props, .. } => {
                if id.ends_with("_slab") && props.get("type").map(String::as_str) == Some("double") {
                    return false;
                }
                id.ends_with("_slab")
                    || id.ends_with("_stairs")
                    || id.ends_with("_trapdoor")
                    || id.ends_with("_fence")
                    || id.ends_with("_wall")
                    || id.ends_with("_sign")
                    || id.ends_with("_leaves")
                    || id.ends_with("_rail")
                    || id.contains("_grate")
                    || id.ends_with("glass_pane")
                    || id.ends_with("_bars")
                    || id.ends_with("_chain")
                    || id.ends_with("_lantern") && id != "sea_lantern" && id != "jack_o_lantern"
                    || id.ends_with("_copper_chest")
                    || id.ends_with("_coral")
                    || id.ends_with("_coral_fan")
                    || id.ends_with("_candle")
                    || id.ends_with("_amethyst_bud")
                    || id.ends_with("lightning_rod")
                    || matches!(
                        id.as_str(),
                        "iron_bars"
                            | "chain"
                            | "lantern"
                            | "soul_lantern"
                            | "ladder"
                            | "scaffolding"
                            | "chest"
                            | "trapped_chest"
                            | "ender_chest"
                            | "mangrove_roots"
                            | "decorated_pot"
                            | "pointed_dripstone"
                            | "sculk_sensor"
                            | "calibrated_sculk_sensor"
                            | "sculk_shrieker"
                            | "sculk_vein"
                            | "glow_lichen"
                            | "candle"
                            | "sea_pickle"
                            | "conduit"
                            | "amethyst_cluster"
                            | "campfire"
                            | "soul_campfire"
                            | "hanging_roots"
                            | "small_dripleaf"
                            | "big_dripleaf"
                            | "big_dripleaf_stem"
                            | "rail"
                    )
            }
            _ => false,
        }
    }

    /// Exact vanilla Java 1.13+ waterlogged face-blocking & Java 1.19+ self-contained leaves rule!
    pub fn waterlogged_can_flow_out(&self, dir: Dir, rules: VersionRules) -> bool {
        match self {
            Block::TopSlab => return dir != Dir::Up,
            Block::Trapdoor { open, .. } => return if *open { true } else { dir != Dir::Down },
            Block::Leaves { .. } => return rules.version.is_bedrock(),
            Block::Custom { id, props, .. } => {
                if (id.ends_with("_leaves") || id == "mangrove_roots") && !rules.version.is_bedrock() {
                    return false; // Java 1.19+: waterlogged leaves/mangrove roots NEVER leak water out!
                }
                if id.ends_with("_slab") {
                    return !(dir == Dir::Down
                        && props.get("type").map(String::as_str).unwrap_or("bottom") == "bottom");
                }
                if id.ends_with("_trapdoor") {
                    let open = props.get("open").map(String::as_str) == Some("true");
                    if open {
                        return props
                            .get("facing")
                            .and_then(|s| Dir::from_str(s))
                            .map(|f| dir != f.opposite())
                            .unwrap_or(true);
                    }
                    return !(dir == Dir::Down
                        && props.get("half").map(String::as_str).unwrap_or("bottom") == "bottom");
                }
                if id.ends_with("_stairs") {
                    if dir == Dir::Down
                        && props.get("half").map(String::as_str).unwrap_or("bottom") == "bottom"
                    {
                        return false;
                    }
                    return props
                        .get("facing")
                        .and_then(|s| Dir::from_str(s))
                        .map(|f| dir != f)
                        .unwrap_or(true);
                }
                true
            }
            _ => true,
        }
    }

    /// True if this block is a vanilla climbable block that disables 24-entity cramming!
    pub fn is_ladder(&self) -> bool {
        matches!(self, Block::Custom { id, .. } if id == "ladder")
    }

    pub fn is_climbable(&self) -> bool {
        matches!(
            self,
            Block::Custom { id, .. }
                if matches!(
                    id.as_str(),
                    "ladder"
                        | "vine"
                        | "twisting_vines"
                        | "twisting_vines_plant"
                        | "weeping_vines"
                        | "weeping_vines_plant"
                        | "cave_vines"
                        | "cave_vines_plant"
                        | "scaffolding"
                )
        )
    }

    /// Exact Mojang `BlockBehaviour.isSuffocating` (decoupled from light opacity!).
    /// Glass, TintedGlass, Glowstone, Ice, Leaves, Slabs, Stairs, Trapdoors, Slime, Honey,
    /// Piston, TNT, Observer, Farmland, DirtPath, Anvil, Chest, Hopper, Scaffolding & PowderSnow
    /// NEVER suffocate mobs!
    pub fn is_suffocating(&self) -> bool {
        match self {
            Block::Solid { material } => !matches!(
                material,
                Material::Ice | Material::SeaLantern | Material::TintedGlass
            ),
            Block::Obsidian
            | Block::GlazedTerracotta
            | Block::RedstoneBlock
            | Block::Target { .. }
            | Block::Lamp { .. }
            | Block::CopperBulb { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::NoteBlock { .. } => true,
            Block::Container { kind, .. } => matches!(
                kind,
                ContainerKind::Barrel
                    | ContainerKind::Furnace
                    | ContainerKind::Crafter
                    | ContainerKind::ShulkerBox
            ),
            Block::Falling { kind } => !matches!(kind, GravityKind::Anvil | GravityKind::PointedDripstone),
            Block::Custom { id, props, flags } => {
                if (*flags & MC_FLAG_COLLIDABLE) == 0 {
                    return false;
                }
                if id.ends_with("_slab") {
                    return props.get("type").map(String::as_str) == Some("double");
                }
                if id.ends_with("_stained_glass")
                    || id.ends_with("_leaves")
                    || id.ends_with("_stairs")
                    || id.ends_with("_trapdoor")
                    || id.ends_with("_door")
                    || id.ends_with("_fence")
                    || id.ends_with("_fence_gate")
                    || id.ends_with("_wall")
                    || id.ends_with("_glass_pane")
                    || id.ends_with("_bed")
                    || id.ends_with("_carpet")
                    || id.contains("_grate")
                    || matches!(
                        id.as_str(),
                        "glass"
                            | "tinted_glass"
                            | "glowstone"
                            | "ice"
                            | "frosted_ice"
                            | "slime_block"
                            | "honey_block"
                            | "tnt"
                            | "observer"
                            | "piston"
                            | "sticky_piston"
                            | "farmland"
                            | "dirt_path"
                            | "anvil"
                            | "chipped_anvil"
                            | "damaged_anvil"
                            | "chest"
                            | "trapped_chest"
                            | "ender_chest"
                            | "hopper"
                            | "scaffolding"
                            | "powder_snow"
                            | "cactus"
                            | "iron_bars"
                            | "decorated_pot"
                            | "pointed_dripstone"
                            | "cake"
                            | "bell"
                            | "enchanting_table"
                            | "end_portal_frame"
                            | "beacon"
                    )
                {
                    return false;
                }
                (*flags & MC_FLAG_CONDUCTIVE) != 0
            }
            _ => false,
        }
    }

    /// Exact 3D local collision AABB `([x0, y0, z0], [x1, y1, z1])` inside `[0, 1]^3`.
    /// Captures Mojang `0.875` Honey/Chest/Cactus item alignment (`0.0625..0.9375`), `0.875` SoulSand,
    /// `0.8125..1.0` ceiling trapdoors, `3/16` open trapdoor aligner walls, Glass Panes, Iron Bars,
    /// Chains, Sea Pickles (1-4), and 1.5-block tall Fences & Walls!
    pub fn collision_aabb(&self) -> Option<([f64; 3], [f64; 3])> {
        // Open trapdoors intentionally have `is_collidable() == false` so falling sand drops through
        // and undead mobs aren't shaded, yet their 3/16 (0.1875) hinge wall still aligns sliding items!
        // A ladder has the same plate on the wall it hangs on (vanilla `LadderBlock` shape).
        let open_trapdoor_wall = |facing: Option<&str>| -> ([f64; 3], [f64; 3]) {
            match facing {
                Some("south") => ([0.0, 0.0, 0.0], [1.0, 1.0, 0.1875]),
                Some("east") => ([0.0, 0.0, 0.0], [0.1875, 1.0, 1.0]),
                Some("west") => ([0.8125, 0.0, 0.0], [1.0, 1.0, 1.0]),
                _ => ([0.0, 0.0, 0.8125], [1.0, 1.0, 1.0]),
            }
        };
        match self {
            Block::Trapdoor { open: true } => return Some(open_trapdoor_wall(None)),
            Block::Custom { id, props, .. }
                if id.ends_with("_trapdoor")
                    && props.get("open").map(String::as_str) == Some("true") =>
            {
                return Some(open_trapdoor_wall(props.get("facing").map(String::as_str)));
            }
            Block::Custom { id, props, .. } if id == "ladder" => {
                return Some(open_trapdoor_wall(props.get("facing").map(String::as_str)));
            }
            _ => {}
        }
        if !self.is_collidable() {
            return None;
        }
        match self {
            Block::Honey => Some(([0.0625, 0.0, 0.0625], [0.9375, 0.9375, 0.9375])),
            Block::Container {
                kind: ContainerKind::Chest | ContainerKind::CopperChest,
                ..
            } => Some(([0.0625, 0.0, 0.0625], [0.9375, 0.875, 0.9375])),
            Block::Solid {
                material: Material::SoulSand,
            } => Some(([0.0, 0.0, 0.0], [1.0, 0.875, 1.0])),
            Block::Custom { id, .. } if matches!(id.as_str(), "honey_block" | "cactus") => {
                Some(([0.0625, 0.0, 0.0625], [0.9375, 0.9375, 0.9375]))
            }
            Block::Custom { id, props, .. }
                if matches!(id.as_str(), "chest" | "trapped_chest" | "ender_chest") =>
            {
                let (mut x0, mut x1, mut z0, mut z1) = (0.0625, 0.9375, 0.0625, 0.9375);
                if matches!(id.as_str(), "chest" | "trapped_chest") {
                    if let Some(ctype @ ("left" | "right")) = props.get("type").map(String::as_str) {
                        let facing = props
                            .get("facing")
                            .and_then(|s| Dir::from_str(s))
                            .unwrap_or(Dir::North);
                        let seam = if ctype == "left" {
                            facing.rotate_cw()
                        } else {
                            facing.rotate_ccw()
                        };
                        match seam {
                            Dir::North => z0 = 0.0,
                            Dir::South => z1 = 1.0,
                            Dir::West => x0 = 0.0,
                            Dir::East => x1 = 1.0,
                            _ => {}
                        }
                    }
                }
                Some(([x0, 0.0, z0], [x1, 0.875, z1]))
            }
            Block::Custom { id, .. } if id == "soul_sand" || id == "mud" => {
                Some(([0.0, 0.0, 0.0], [1.0, 0.875, 1.0]))
            }
            Block::Custom { id, props, .. }
                if id == "glass_pane" || id.ends_with("_glass_pane") || id == "iron_bars" =>
            {
                let (mut x0, mut x1, mut z0, mut z1) = (0.4375, 0.5625, 0.4375, 0.5625);
                if props.get("north").map(String::as_str) == Some("true") { z0 = 0.0; }
                if props.get("south").map(String::as_str) == Some("true") { z1 = 1.0; }
                if props.get("west").map(String::as_str) == Some("true") { x0 = 0.0; }
                if props.get("east").map(String::as_str) == Some("true") { x1 = 1.0; }
                Some(([x0, 0.0, z0], [x1, 1.0, z1]))
            }
            Block::Custom { id, props, .. } if id == "chain" => {
                match props.get("axis").map(String::as_str) {
                    Some("x") => Some(([0.0, 0.40625, 0.40625], [1.0, 0.59375, 0.59375])),
                    Some("z") => Some(([0.40625, 0.40625, 0.0], [0.59375, 0.59375, 1.0])),
                    _ => Some(([0.40625, 0.0, 0.40625], [0.59375, 1.0, 0.59375])),
                }
            }
            Block::Custom { id, props, .. } if id == "sea_pickle" => {
                let n = props
                    .get("pickles")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(1);
                match n {
                    1 => Some(([0.375, 0.0, 0.375], [0.625, 0.375, 0.625])),
                    2 => Some(([0.1875, 0.0, 0.1875], [0.8125, 0.375, 0.8125])),
                    3 => Some(([0.125, 0.0, 0.125], [0.875, 0.375, 0.875])),
                    _ => Some(([0.125, 0.0, 0.125], [0.875, 0.4375, 0.875])),
                }
            }
            Block::Custom { id, props, .. } if id.ends_with("_fence") => {
                let (mut x0, mut x1, mut z0, mut z1) = (0.375, 0.625, 0.375, 0.625);
                if props.get("north").map(String::as_str) == Some("true") { z0 = 0.0; }
                if props.get("south").map(String::as_str) == Some("true") { z1 = 1.0; }
                if props.get("west").map(String::as_str) == Some("true") { x0 = 0.0; }
                if props.get("east").map(String::as_str) == Some("true") { x1 = 1.0; }
                Some(([x0, 0.0, z0], [x1, 1.5, z1]))
            }
            Block::Custom { id, props, .. } if id.ends_with("_wall") => {
                let has_post = props.get("up").map(String::as_str) != Some("false");
                let (mut x0, mut x1, mut z0, mut z1) = if has_post {
                    (0.25, 0.75, 0.25, 0.75)
                } else {
                    (0.3125, 0.6875, 0.3125, 0.6875)
                };
                if props.get("north").map(String::as_str).is_some_and(|v| v != "none") { z0 = 0.0; }
                if props.get("south").map(String::as_str).is_some_and(|v| v != "none") { z1 = 1.0; }
                if props.get("west").map(String::as_str).is_some_and(|v| v != "none") { x0 = 0.0; }
                if props.get("east").map(String::as_str).is_some_and(|v| v != "none") { x1 = 1.0; }
                Some(([x0, 0.0, z0], [x1, 1.5, z1]))
            }
            _ => self
                .collision_y_range()
                .map(|(y0, y1)| ([0.0, y0, 0.0], [1.0, y1, 1.0])),
        }
    }

    /// World-context collision AABB expanding seamless Double Chest joins (`Chest` / `CopperChest` / `Custom("chest"|"trapped_chest")`).
    #[inline]
    pub fn collision_aabb_in(
        &self,
        blocks: &BTreeMap<Pos, Block>,
        pos: Pos,
    ) -> Option<([f64; 3], [f64; 3])> {
        let (mut bmin, mut bmax) = self.collision_aabb()?;
        let is_chest = matches!(
            self,
            Block::Container {
                kind: ContainerKind::Chest | ContainerKind::CopperChest,
                ..
            }
        ) || matches!(self, Block::Custom { id, .. } if matches!(id.as_str(), "chest" | "trapped_chest"));
        if is_chest {
            if let Some(partner) = crate::mechanics::double_chest_partner(blocks, pos) {
                if partner.x > pos.x { bmax[0] = 1.0; }
                if partner.x < pos.x { bmin[0] = 0.0; }
                if partner.z > pos.z { bmax[2] = 1.0; }
                if partner.z < pos.z { bmin[2] = 0.0; }
            }
        }
        Some((bmin, bmax))
    }

    /// Full wool blocks ONLY (`#minecraft:occludes_vibration_signals` — carpets do NOT occlude mid-air Sculk rays!).
    pub fn is_wool(&self) -> bool {
        match self {
            Block::Solid { material } => material.is_wool(),
            Block::Custom { id, .. } => id.ends_with("_wool"),
            _ => false,
        }
    }

    /// Full wool OR carpet blocks (`#minecraft:dampens_vibrations` for footsteps/landing).
    pub fn is_wool_or_carpet(&self) -> bool {
        self.is_wool()
            || matches!(self, Block::Custom { id, .. } if id.ends_with("_carpet") || id == "carpet")
    }

    pub fn is_grass_block(&self) -> bool {
        matches!(
            self,
            Block::Solid {
                material: Material::GrassBlock
            }
        ) || matches!(self, Block::Custom { id, .. } if id == "grass_block")
    }

    pub fn is_dirt(&self) -> bool {
        matches!(
            self,
            Block::Solid {
                material: Material::Dirt
            }
        ) || matches!(self, Block::Custom { id, .. } if id == "dirt")
    }

    pub fn is_blue_ice(&self) -> bool {
        matches!(
            self,
            Block::Solid {
                material: Material::BlueIce
            }
        ) || matches!(self, Block::Custom { id, .. } if id == "blue_ice")
    }

    pub fn is_soul_soil(&self) -> bool {
        matches!(self, Block::Custom { id, .. } if id == "soul_soil")
    }

    /// Exact vertical collision AABB `[y_min, y_max]` within the block `[0.0, 1.0]`.
    /// Critical for Mojang ceiling-trapdoor Creeper filtering (`0.8125..1.0` leaves `1.8125` clearance:
    /// Creepers at `1.7` fit underneath, Zombies `1.95` & Skeletons `1.99` collide!).
    pub fn collision_y_range(&self) -> Option<(f64, f64)> {
        if !self.is_collidable() {
            return None;
        }
        match self {
            Block::TopSlab => Some((0.5, 1.0)),
            Block::Trapdoor { open: false } => Some((0.0, 0.1875)),
            Block::FenceGate { open: false } => Some((0.0, 1.5)),
            Block::Custom { id, props, .. } => {
                if id.ends_with("_fence_gate") {
                    if props.get("open").map(|s| s == "true").unwrap_or(false) {
                        return None;
                    }
                    return Some((0.0, 1.5));
                }
                if id.ends_with("_trapdoor") {
                    if props.get("open").map(|s| s == "true").unwrap_or(false) {
                        return None;
                    }
                    if props.get("half").map(|s| s == "top").unwrap_or(false) {
                        return Some((0.8125, 1.0));
                    }
                    return Some((0.0, 0.1875));
                }
                if id.ends_with("_slab") {
                    return match props.get("type").map(|s| s.as_str()) {
                        Some("double") => Some((0.0, 1.0)),
                        Some("top") => Some((0.5, 1.0)),
                        _ => Some((0.0, 0.5)),
                    };
                }
                if id.ends_with("_carpet") {
                    return Some((0.0, 0.0625));
                }
                match id.as_str() {
                    "farmland" | "dirt_path" => return Some((0.0, 0.9375)),
                    "mud" | "soul_sand" => return Some((0.0, 0.875)),
                    "enchanting_table" => return Some((0.0, 0.75)),
                    "campfire" | "soul_campfire" => return Some((0.0, 0.4375)),
                    "cake" => return Some((0.0, 0.5)),
                    "sculk_sensor" | "calibrated_sculk_sensor" => return Some((0.0, 0.5)),
                    "daylight_detector" => return Some((0.0, 0.375)),
                    "big_dripleaf" => {
                        return match props.get("tilt").map(|s| s.as_str()) {
                            Some("full") => None,
                            Some("partial") => Some((0.5625, 0.6875)),
                            _ => Some((0.6875, 0.9375)),
                        };
                    }
                    "snow" => {
                        let layers = props.get("layers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1).clamp(1, 8);
                        return if layers <= 1 {
                            None
                        } else {
                            Some((0.0, (layers - 1) as f64 * 0.125))
                        };
                    }
                    s if s.ends_with("_bed") => return Some((0.0, 0.5625)),
                    _ => {}
                }
                Some((0.0, 1.0))
            }
            Block::DaylightDetector { .. } => Some((0.0, 0.375)),
            Block::SculkSensor { .. } => Some((0.0, 0.5)),
            _ => Some((0.0, 1.0)),
        }
    }

    /// True if a landing `FallingBlock` replaces this block cleanly (air, fluids, grass, fire)
    /// rather than shattering into a dropped item (slabs, torches, carpets, rails, buttons, dust, signs)!
    pub fn is_replaceable_by_falling(&self) -> bool {
        match self {
            Block::Air | Block::Fluid { .. } | Block::BubbleColumn { .. } => true,
            Block::Custom { id, props, .. } => {
                matches!(
                    id.as_str(),
                    "short_grass" | "tall_grass" | "fern" | "large_fern" | "fire" | "soul_fire"
                        | "dead_bush" | "vine" | "glow_lichen" | "seagrass" | "tall_seagrass"
                ) || (id == "snow" && props.get("layers").map(String::as_str).unwrap_or("1") == "1")
            }
            _ => false,
        }
    }

    /// True if an entity cannot pass through this block (solid collision volume).
    pub const fn is_collidable(&self) -> bool {
        if let Block::Custom { flags, .. } = self {
            return (*flags & MC_FLAG_COLLIDABLE) != 0;
        }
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
            Block::Custom { flags, .. } => (*flags & MC_FLAG_CONDUCTIVE) != 0,
            Block::Honey => rules.honey_is_conductor,
            Block::Target { .. }
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Lamp { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::NoteBlock { .. } => true,
            Block::Falling { kind } => !matches!(kind, GravityKind::Anvil | GravityKind::PointedDripstone),
            Block::Tnt => false,
            Block::Container { kind, .. } => kind.is_conductor(),
            _ => false,
        }
    }

    /// True if this block cuts diagonal climbing redstone dust when placed directly above lower wire!
    /// Live-verified: on Java, equals `is_conductor_in`; on Bedrock, CopperBulb ALSO cuts wire (even though non-conductive)!
    pub fn cuts_dust_in(&self, rules: VersionRules) -> bool {
        self.is_conductor_in(rules)
            || (rules.copper_bulb_cuts_wire
                && (matches!(self, Block::CopperBulb { .. })
                    || matches!(self, Block::Custom { id, .. } if id.ends_with("copper_bulb"))))
    }

    /// True if redstone dust sitting on top of this block can send signal DOWNWARD to adjacent lower dust!
    /// Live-verified:
    /// - Java: ONLY conductors allow downward dust (Glass, TopSlab, Glowstone, CopperBulb, Piston, Honey are upward-only diodes).
    /// - Bedrock: Conductors (including Honey) + Glass + CopperBulb + Piston allow downward dust, while TopSlab & Glowstone STILL block downward!
    pub fn allows_downward_dust_in(&self, rules: VersionRules) -> bool {
        if rules.transparent_blocks_downward_dust {
            self.is_conductor_in(rules)
        } else {
            self.is_conductor_in(rules)
                || matches!(self, Block::Glass | Block::CopperBulb { .. } | Block::Piston { .. })
                || matches!(self, Block::Custom { id, .. } if id == "glass" || id.ends_with("_stained_glass") || id.ends_with("copper_bulb"))
        }
    }

    pub fn has_sturdy_top(&self) -> bool {
        self.has_sturdy_top_in(MinecraftVersion::Java1_21.rules())
    }

    /// Version-aware sturdy top face for Dust/Repeater/Comparator/Torch/Rail placement!
    /// Live-verified: pre-1.14 Java (`glass_supports_dust == false`) rejects dust on Glass; Bedrock Honey supports dust;
    /// downward-facing extended pistons retain a full sturdy top face on BOTH Java and Bedrock!
    pub fn has_sturdy_top_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Glass => rules.glass_supports_dust,
            Block::Honey => rules.honey_is_conductor,
            Block::Custom { id, flags, .. } => {
                if (*flags & MC_FLAG_STURDY_TOP) == 0 {
                    false
                } else if id == "glass" || id.ends_with("_stained_glass") {
                    rules.glass_supports_dust
                } else if id == "honey_block" {
                    rules.honey_is_conductor
                } else {
                    true
                }
            }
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
            | Block::Tnt => true,
            Block::Falling { kind } => !matches!(kind, GravityKind::Anvil | GravityKind::PointedDripstone),
            Block::Piston {
                facing, extended, ..
            } => !*extended || matches!(facing, Dir::Down) || (rules.version.is_bedrock() && !matches!(facing, Dir::Up)),
            _ => false,
        }
    }

    /// Center-only top support (`SupportType.CENTER` in Mojang Java): standing Redstone Torches
    /// survive on top of horizontally- or downward-extended Pistons on BOTH Java and Bedrock!
    pub fn has_center_top_in(&self, rules: VersionRules) -> bool {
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
            Block::Custom { flags, .. } => (*flags & MC_FLAG_CONDUCTIVE) != 0,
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
            | Block::Tnt => true,
            Block::Falling { kind } => !matches!(kind, GravityKind::Anvil | GravityKind::PointedDripstone),
            Block::Container { kind, .. } => kind.is_conductor(),
            Block::Piston { extended, .. } => !*extended,
            _ => false,
        }
    }

    /// Direction- and version-aware sturdy face check (`face_on_support` is the face of THIS block that
    /// the attached Lever/Button/WallTorch mounts onto). In vanilla Java, an extended Piston's BACK face
    /// (`facing.opposite()`) remains a full 16x16 sturdy face, and on Bedrock non-front faces remain sturdy!
    pub const fn has_sturdy_face_in(&self, face_on_support: Dir, rules: VersionRules) -> bool {
        match self {
            Block::Piston {
                facing, extended, ..
            } => {
                !*extended
                    || (face_on_support as u8) == (facing.opposite() as u8)
                    || (rules.version.is_bedrock() && (face_on_support as u8) != (*facing as u8))
            }
            _ => self.has_sturdy_face(),
        }
    }

    pub const fn is_diode(&self) -> bool {
        matches!(self, Block::Repeater { .. } | Block::Comparator { .. })
    }

    /// Version-aware piston movability (live-verified across Java 1.7.10..1.21.4 & Bedrock Dedicated Server!):
    /// - SculkSensor is IMMOVABLE on BOTH Java and Bedrock!
    /// - NoteBlock was an immovable TileEntity in Java Beta 1.7.3 – 1.12.2, movable in Java 1.13+ & Bedrock!
    /// - Chest/Barrel/Hopper/Dropper/Dispenser/Furnace/Lectern/Crafter/DaylightDetector: immovable on Java, movable on Bedrock!
    pub fn is_piston_movable_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Air => true,
            Block::Solid { material } => !material.is_immovable(),
            Block::Custom { id, flags, .. } => {
                if (*flags & MC_FLAG_IMMOVABLE) != 0 {
                    false
                } else if id.as_str() == "decorated_pot"
                    || id.ends_with("_sign")
                    || id.ends_with("_banner")
                {
                    // PushReaction.DESTROY on both Java and Bedrock!
                    true
                } else if matches!(
                    id.as_str(),
                    "jukebox"
                        | "chiseled_bookshelf"
                        | "beehive"
                        | "bee_nest"
                        | "brewing_stand"
                        | "blast_furnace"
                        | "smoker"
                        | "trapped_chest"
                        | "campfire"
                        | "soul_campfire"
                        | "suspicious_sand"
                        | "suspicious_gravel"
                        | "lectern"
                ) {
                    rules.movable_tile_entities
                } else {
                    true
                }
            }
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
                matches!(kind, ContainerKind::ShulkerBox)
                    || !kind.is_tile_entity()
                    || rules.movable_tile_entities
            }
            Block::Fluid { .. } | Block::BubbleColumn { .. } => true, // fluids are replaced/destroyed by pistons
            _ => true,
        }
    }

    pub fn is_piston_movable(&self) -> bool {
        self.is_piston_movable_in(MinecraftVersion::Java1_21.rules())
    }

    pub fn breaks_when_pushed(&self) -> bool {
        self.breaks_when_pushed_in(MinecraftVersion::Java1_21.rules())
    }

    /// Version-aware piston destruction (live-verified: Trapdoors broke when pushed in Java b1.7–1.8.9, moved in 1.9+ & Bedrock!).
    pub fn breaks_when_pushed_in(&self, rules: VersionRules) -> bool {
        match self {
            Block::Trapdoor { .. } => rules.trapdoor_breaks_when_pushed,
            Block::Container {
                kind: ContainerKind::ShulkerBox,
                ..
            } => true,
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
            | Block::Door { .. }
            | Block::Leaves { .. } => true,
            Block::Custom { id, flags, .. } => {
                (*flags & MC_FLAG_WATER_BREAK) != 0
                    || id.ends_with("_leaves")
                    || id.ends_with("_bed")
                    || id.ends_with("_sign")
                    || id.ends_with("_banner")
                    || id.ends_with("_amethyst_bud")
                    || id.ends_with("_candle_cake")
                    || id.ends_with("_shulker_box")
                    || id.ends_with("_head")
                    || id.ends_with("_skull")
                    || id.ends_with("_door")
                    || id.ends_with("_button")
                    || id.ends_with("_pressure_plate")
                    || id.starts_with("potted_")
                    || (rules.trapdoor_breaks_when_pushed && id.ends_with("_trapdoor"))
                    || matches!(
                        id.as_str(),
                        "decorated_pot"
                            | "kelp"
                            | "kelp_plant"
                            | "seagrass"
                            | "tall_seagrass"
                            | "bamboo"
                            | "cactus"
                            | "melon"
                            | "pumpkin"
                            | "carved_pumpkin"
                            | "jack_o_lantern"
                            | "pointed_dripstone"
                            | "amethyst_cluster"
                            | "budding_amethyst"
                            | "cake"
                            | "bell"
                            | "lantern"
                            | "soul_lantern"
                            | "flower_pot"
                            | "scaffolding"
                            | "turtle_egg"
                            | "dragon_egg"
                            | "tripwire_hook"
                            | "lever"
                            | "redstone_torch"
                            | "redstone_wall_torch"
                            | "repeater"
                            | "comparator"
                            | "shulker_box"
                    )
            }
            _ => false,
        }
    }

    /// Authentic vanilla item drop when harvested by a piston or crop break!
    pub fn harvest_item_drop(&self) -> Option<(&'static str, u16)> {
        match self {
            Block::Custom { id, props, .. } => match id.as_str() {
                "bamboo" | "bamboo_sapling" => Some(("bamboo", 1)),
                "sugar_cane" => Some(("sugar_cane", 1)),
                "melon" => Some(("melon_slice", 4)),
                "pumpkin" | "carved_pumpkin" => Some(("pumpkin", 1)),
                "wheat" => Some(("wheat", 1)),
                "carrots" => Some(("carrot", 2)),
                "potatoes" => Some(("potato", 2)),
                "beetroots" => Some(("beetroot", 1)),
                "cactus" => Some(("cactus", 1)),
                "kelp" | "kelp_plant" => Some(("kelp", 1)),
                "nether_wart" => Some(("nether_wart", 2)),
                "oak_sapling" => Some(("oak_sapling", 1)),
                "birch_sapling" => Some(("birch_sapling", 1)),
                "spruce_sapling" => Some(("spruce_sapling", 1)),
                "jungle_sapling" => Some(("jungle_sapling", 1)),
                "acacia_sapling" => Some(("acacia_sapling", 1)),
                "dark_oak_sapling" => Some(("dark_oak_sapling", 1)),
                "cherry_sapling" => Some(("cherry_sapling", 1)),
                "mangrove_propagule" => Some(("mangrove_propagule", 1)),
                "azalea" => Some(("azalea", 1)),
                "flowering_azalea" => Some(("flowering_azalea", 1)),
                "moss_carpet" => Some(("moss_carpet", 1)),
                "pale_moss_carpet" => Some(("pale_moss_carpet", 1)),
                "short_grass" | "tall_grass" => Some(("wheat_seeds", 1)),
                "amethyst_cluster" => Some(("amethyst_shard", 2)),
                "snow" => {
                    let layers = props.get("layers").and_then(|s| s.parse::<u16>().ok()).unwrap_or(1).clamp(1, 8);
                    Some(("snowball", layers))
                }
                "dragon_egg" => Some(("dragon_egg", 1)),
                "iron_trapdoor" => Some(("iron_trapdoor", 1)),
                "oak_trapdoor" => Some(("oak_trapdoor", 1)),
                "scaffolding" => Some(("scaffolding", 1)),
                "cocoa" => {
                    let age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                    Some(("cocoa_beans", if age >= 2 { 3 } else { 1 }))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Corresponding sapling drop item when a leaf block is crushed by a piston (vanilla ~5% rate).
    pub fn leaf_sapling_drop(&self) -> Option<&'static str> {
        match self {
            Block::Leaves { kind, .. } => kind.sapling_drop(),
            Block::Custom { id, .. } => match id.as_str() {
                "oak_leaves" => Some("oak_sapling"),
                "birch_leaves" => Some("birch_sapling"),
                "spruce_leaves" => Some("spruce_sapling"),
                "jungle_leaves" => Some("jungle_sapling"),
                "acacia_leaves" => Some("acacia_sapling"),
                "dark_oak_leaves" => Some("dark_oak_sapling"),
                "cherry_leaves" => Some("cherry_sapling"),
                "azalea_leaves" => Some("azalea"),
                "pale_oak_leaves" => Some("pale_oak_sapling"),
                "flowering_azalea_leaves" => Some("flowering_azalea"),
                _ => None,
            },
            _ => None,
        }
    }

    /// True if this block is a natural (non-persistent) leaf block at `distance >= 7` eligible for random-tick decay.
    #[inline]
    pub fn is_decaying_leaf(&self) -> bool {
        match self {
            Block::Leaves { distance, persistent, .. } => !*persistent && *distance >= 7,
            Block::Custom { id, props, .. } if id.ends_with("_leaves") => {
                props.get("persistent").map(String::as_str) != Some("true")
                    && props.get("distance").and_then(|s| s.parse::<u8>().ok()).unwrap_or(7) >= 7
            }
            _ => false,
        }
    }

    /// True if this block is a vertical-column plant that breaks upward when a lower segment breaks.
    pub fn is_column_plant(&self) -> bool {
        matches!(
            self,
            Block::Custom { id, .. }
                if matches!(id.as_str(), "bamboo" | "sugar_cane" | "cactus" | "kelp" | "kelp_plant")
        )
    }

    /// True if this block is a vanilla Lightning Rod (standard or Copper-Age oxidized/waxed variant).
    #[inline]
    pub fn is_lightning_rod(&self) -> bool {
        matches!(self, Block::Custom { id, .. } if id == "lightning_rod" || id.ends_with("_lightning_rod"))
    }

    /// True if this block is Kelp or Kelp Plant (converts to Water Source `level = 0` when broken!).
    #[inline]
    pub fn is_kelp(&self) -> bool {
        matches!(self, Block::Custom { id, .. } if id == "kelp" || id == "kelp_plant")
    }

    /// True if this block is Redstone Ore or Deepslate Redstone Ore.
    #[inline]
    pub fn is_redstone_ore(&self) -> bool {
        matches!(self, Block::Custom { id, .. } if id == "redstone_ore" || id == "deepslate_redstone_ore")
    }

    /// True if this block is a low-height (< 1 full block) non-container floor that normal Hoppers can suck items through
    /// (Soul Sand, Farmland, Dirt Path, Mud, Bottom Slab, Honey Block, Campfire, Carpet, DaylightDetector, EnderChest, EnchantingTable, Bed, Cake).
    /// Vanilla Java `HopperBlockEntity.suckInItems`: if ANY container (Chest/CopperChest/TrappedChest) is above a hopper,
    /// the hopper ONLY pulls from that container and NEVER sucks loose world items through it!
    pub fn hopper_can_pull_through(&self) -> bool {
        match self {
            Block::Solid {
                material: Material::SoulSand,
            }
            | Block::Honey
            | Block::DaylightDetector { .. }
            | Block::SculkSensor { .. } => true,
            Block::Custom { id, props, .. } => {
                matches!(
                    id.as_str(),
                    "farmland"
                        | "dirt_path"
                        | "mud"
                        | "soul_sand"
                        | "honey_block"
                        | "campfire"
                        | "soul_campfire"
                        | "enchanting_table"
                        | "daylight_detector"
                        | "sculk_sensor"
                        | "calibrated_sculk_sensor"
                        | "ender_chest"
                        | "cake"
                ) || id.ends_with("_carpet")
                    || id.ends_with("_bed")
                    || (id.ends_with("_slab")
                        && props.get("type").map(|s| s.as_str()) != Some("double")
                        && props.get("type").map(|s| s.as_str()) != Some("top"))
            }
            _ => false,
        }
    }

    /// `support_dir`, and before 1.9 a trapdoor too: it breaks without the block its hinge hangs on.
    pub fn support_dir_in(&self, rules: VersionRules) -> Option<Dir> {
        match self {
            Block::Custom { id, props, .. } if rules.trapdoor_breaks_when_pushed && id.ends_with("_trapdoor") => {
                props.get("facing").and_then(|s| Dir::from_str(s)).map(Dir::opposite)
            }
            _ => self.support_dir(),
        }
    }

    /// Returns the support direction required for this dependent block to survive (breaks if support is lost).
    pub fn support_dir(&self) -> Option<Dir> {
        match self {
            Block::Dust { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Rail { .. }
            | Block::PressurePlate { .. } => Some(Dir::Down),
            Block::Torch { attached, .. }
            | Block::Lever { attached, .. }
            | Block::Button { attached, .. } => Some(*attached),
            Block::Custom { id, props, .. } => {
                if id.ends_with("_carpet")
                    || id == "carpet"
                    || id.ends_with("_pressure_plate")
                    || id == "redstone_torch"
                    || id == "torch"
                    || id == "soul_torch"
                    || id == "redstone_wire"
                    || id == "repeater"
                    || id == "comparator"
                    || id == "rail"
                    || id == "powered_rail"
                    || id == "detector_rail"
                    || id == "activator_rail"
                    || (id.ends_with("_coral_fan") && !id.ends_with("_wall_fan"))
                {
                    Some(Dir::Down)
                } else if id == "lantern" || id == "soul_lantern" {
                    Some(if props.get("hanging").map(String::as_str) == Some("true") {
                        Dir::Up
                    } else {
                        Dir::Down
                    })
                } else if id == "cocoa" {
                    // Vanilla Mojang CocoaBlock: `facing` points TOWARD the attached jungle log!
                    props
                        .get("facing")
                        .and_then(|s| Dir::from_str(s))
                        .or(Some(Dir::North))
                } else if id == "redstone_wall_torch"
                    || id == "wall_torch"
                    || id == "soul_wall_torch"
                    || id == "tripwire_hook"
                    || id.ends_with("_wall_fan")
                {
                    props
                        .get("facing")
                        .and_then(|s| Dir::from_str(s))
                        .map(|f| f.opposite())
                } else if id.ends_with("_button") || id == "lever" {
                    match props.get("face").map(String::as_str) {
                        Some("ceiling") => Some(Dir::Up),
                        Some("wall") => props
                            .get("facing")
                            .and_then(|s| Dir::from_str(s))
                            .map(|f| f.opposite()),
                        _ => Some(Dir::Down),
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// True if flowing water destroys/washes away this block! Pressure plates hold it back like a solid block.
    pub fn is_water_breakable(&self) -> bool {
        if self.is_waterlogged() {
            return false;
        }
        if let Block::Custom { id, flags, .. } = self {
            return (*flags & MC_FLAG_WATER_BREAK) != 0 && !id.ends_with("_pressure_plate");
        }
        matches!(
            self,
            Block::Dust { .. }
                | Block::Torch { .. }
                | Block::Repeater { .. }
                | Block::Comparator { .. }
                | Block::Lever { .. }
                | Block::Button { .. }
                | Block::Tripwire { .. }
        )
    }

    pub fn is_water_breakable_in(&self, rules: VersionRules) -> bool {
        if self.is_waterlogged() {
            return false;
        }
        if !rules.waterloggable_rails
            && (matches!(self, Block::Rail { .. })
                || matches!(self, Block::Custom { id, .. } if id == "rail" || id.ends_with("_rail")))
        {
            return true;
        }
        self.is_water_breakable()
    }

    pub fn is_pullable_in(&self, rules: VersionRules) -> bool {
        if let Block::Custom { flags, .. } = self {
            if (*flags & MC_FLAG_NON_STICKY) != 0 {
                return false;
            }
        }
        self.is_piston_movable_in(rules)
            && !self.breaks_when_pushed_in(rules)
            && !matches!(self, Block::Air | Block::GlazedTerracotta)
    }

    pub fn is_pullable(&self) -> bool {
        self.is_pullable_in(MinecraftVersion::Java1_21.rules())
    }

    #[inline]
    pub fn is_slime_sticky(&self) -> bool {
        matches!(self, Block::Slime)
            || matches!(self, Block::Custom { id, .. } if id == "slime_block")
    }

    #[inline]
    pub fn is_honey_sticky(&self) -> bool {
        matches!(self, Block::Honey)
            || matches!(self, Block::Custom { id, .. } if id == "honey_block")
    }

    #[inline]
    pub fn is_sticky_block(&self) -> bool {
        self.is_slime_sticky() || self.is_honey_sticky()
    }

    pub fn sticks_to_in(&self, other: &Block, rules: VersionRules) -> bool {
        if self.is_slime_sticky() {
            !other.is_honey_sticky() && other.is_pullable_in(rules)
        } else if self.is_honey_sticky() {
            !other.is_slime_sticky() && other.is_pullable_in(rules)
        } else {
            false
        }
    }

    /// Exact vanilla `#minecraft:wither_immune` tag: blocks that even a charged Blue Wither Skull CANNOT destroy!
    pub fn is_wither_immune(&self) -> bool {
        match self {
            Block::Air | Block::MovingPiston { .. } | Block::Fluid { .. } | Block::BubbleColumn { .. } => true,
            Block::Custom { id, .. } => matches!(
                id.as_str(),
                "bedrock"
                    | "barrier"
                    | "end_portal"
                    | "end_portal_frame"
                    | "end_gateway"
                    | "command_block"
                    | "repeating_command_block"
                    | "chain_command_block"
                    | "structure_block"
                    | "jigsaw"
                    | "reinforced_deepslate"
                    | "light"
            ),
            _ => false,
        }
    }

    /// Vanilla block drop item name when destroyed by an explosion (None = glass/ice/air/spawner/tnt/fluid).
    pub fn blast_drop_item(&self) -> Option<&'static str> {
        match self {
            Block::Air | Block::Fluid { .. } | Block::BubbleColumn { .. } | Block::Tnt | Block::Glass
            | Block::MovingPiston { .. } | Block::PistonHead { .. } | Block::Leaves { .. } => None,
            Block::Solid { material } => match material {
                Material::Stone => Some("cobblestone"),
                Material::SmoothStone => Some("smooth_stone"),
                Material::Cobblestone => Some("cobblestone"),
                Material::Deepslate => Some("cobbled_deepslate"),
                Material::Dirt | Material::GrassBlock => Some("dirt"),
                Material::OakPlanks => Some("oak_planks"),
                Material::OakLog => Some("oak_log"),
                Material::Bricks => Some("bricks"),
                Material::Sandstone => Some("sandstone"),
                Material::QuartzBlock => Some("quartz_block"),
                Material::IronBlock => Some("iron_block"),
                Material::GoldBlock => Some("gold_block"),
                Material::EmeraldBlock => Some("emerald_block"),
                Material::DiamondBlock => Some("diamond_block"),
                Material::NetheriteBlock => Some("netherite_block"),
                Material::AmethystBlock => Some("amethyst_block"),
                Material::HayBlock => Some("hay_block"),
                Material::Wool(_) => Some("white_wool"),
                Material::Concrete(_) => Some("white_concrete"),
                _ => Some("cobblestone"),
            },
            Block::Obsidian => Some("obsidian"),
            Block::RedstoneBlock => Some("redstone_block"),
            Block::Glowstone => Some("glowstone_dust"),
            Block::TopSlab => Some("smooth_stone_slab"),
            Block::Slime => Some("slime_block"),
            Block::Honey => Some("honey_block"),
            Block::GlazedTerracotta => Some("white_glazed_terracotta"),
            Block::Dust { .. } => Some("redstone"),
            Block::Torch { .. } => Some("redstone_torch"),
            Block::Repeater { .. } => Some("repeater"),
            Block::Comparator { .. } => Some("comparator"),
            Block::Lever { .. } => Some("lever"),
            Block::Button { .. } => Some("stone_button"),
            Block::Lamp { .. } => Some("redstone_lamp"),
            Block::Target { .. } => Some("target"),
            Block::Piston { sticky, .. } => Some(if *sticky { "sticky_piston" } else { "piston" }),
            Block::Observer { .. } => Some("observer"),
            Block::CopperBulb { .. } => Some("copper_bulb"),
            Block::Hopper { .. } => Some("hopper"),
            Block::Dropper { .. } => Some("dropper"),
            Block::Dispenser { .. } => Some("dispenser"),
            Block::Container { kind, .. } => Some(kind.as_str()),
            Block::Falling { kind } => Some(match kind {
                GravityKind::Sand => "sand",
                GravityKind::RedSand => "red_sand",
                GravityKind::Gravel => "gravel",
                GravityKind::ConcretePowder(_) => "white_concrete_powder",
                GravityKind::Anvil => "anvil",
                GravityKind::ChippedAnvil => "chipped_anvil",
                GravityKind::DamagedAnvil => "damaged_anvil",
                GravityKind::PointedDripstone => "pointed_dripstone",
                GravityKind::DragonEgg => "dragon_egg",
                GravityKind::Scaffolding => "scaffolding",
            }),
            Block::Rail { kind, .. } => Some(kind.as_str()),
            Block::SculkSensor { calibrated, .. } => Some(if *calibrated { "calibrated_sculk_sensor" } else { "sculk_sensor" }),
            Block::NoteBlock { .. } => Some("note_block"),
            Block::DaylightDetector { .. } => Some("daylight_detector"),
            Block::PressurePlate { .. } => Some("stone_pressure_plate"),
            Block::Door { iron, .. } => Some(if *iron { "iron_door" } else { "oak_door" }),
            Block::Trapdoor { .. } => Some("oak_trapdoor"),
            Block::FenceGate { .. } => Some("oak_fence_gate"),
            Block::Tripwire { .. } => Some("string"),
            Block::Custom { id, .. } => {
                let s = id.as_str();
                if s.contains("glass") || s == "ice" || s == "frosted_ice" || s == "packed_ice" || s == "blue_ice"
                    || s == "spawner" || s == "trial_spawner" || s == "fire" || s == "soul_fire"
                    || s == "water" || s == "lava" || s.ends_with("_leaves")
                {
                    return None;
                }
                match s {
                    "stone" => Some("cobblestone"),
                    "deepslate" => Some("cobbled_deepslate"),
                    "grass_block" | "mycelium" | "podzol" | "dirt_path" | "farmland" => Some("dirt"),
                    "cobblestone" => Some("cobblestone"),
                    "basalt" | "polished_basalt" | "smooth_basalt" => Some("basalt"),
                    "oak_log" => Some("oak_log"),
                    "spruce_log" => Some("spruce_log"),
                    "birch_log" => Some("birch_log"),
                    "jungle_log" => Some("jungle_log"),
                    "acacia_log" => Some("acacia_log"),
                    "dark_oak_log" => Some("dark_oak_log"),
                    "pale_oak_log" => Some("pale_oak_log"),
                    "sand" => Some("sand"),
                    "gravel" => Some("gravel"),
                    "obsidian" => Some("obsidian"),
                    "crying_obsidian" => Some("crying_obsidian"),
                    "ancient_debris" => Some("ancient_debris"),
                    "netherrack" => Some("netherrack"),
                    "end_stone" => Some("end_stone"),
                    "nether_bricks" => Some("nether_bricks"),
                    "blackstone" => Some("blackstone"),
                    "chest" | "trapped_chest" => Some("chest"),
                    "barrel" => Some("barrel"),
                    "shulker_box" => Some("shulker_box"),
                    "concrete" | "white_concrete" => Some("white_concrete"),
                    "chorus_flower" => Some("chorus_flower"),
                    "chorus_plant" => Some("chorus_fruit"),
                    _ => Some("cobblestone"),
                }
            }
        }
    }

    /// Vanilla blast resistance for explosion raycasting!
    pub fn blast_resistance(&self) -> f32 {
        match self {
            Block::Air => 0.0,
            Block::Solid { material } => material.blast_resistance(),
            Block::Obsidian => 1200.0,
            Block::Fluid { .. } | Block::BubbleColumn { .. } => 100.0, // Water/Lava absorbs blasts!
            Block::Falling { kind } => kind.blast_resistance(),
            Block::RedstoneBlock | Block::TopSlab | Block::Door { iron: true, .. } => 6.0,
            Block::Hopper { .. } => 4.8,
            Block::Container { kind, .. } => match kind {
                ContainerKind::Chest | ContainerKind::Barrel | ContainerKind::Lectern => 2.5,
                ContainerKind::ShulkerBox | ContainerKind::Cauldron | ContainerKind::Shelf => 2.0,
                ContainerKind::Composter => 0.6,
                ContainerKind::CopperChest => 3.0,
                ContainerKind::Furnace | ContainerKind::Crafter => 3.5,
            },
            Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::Observer { .. }
            | Block::CopperBulb { .. } => 3.5,
            Block::GlazedTerracotta => 1.4,
            Block::SculkSensor { .. } => 1.5,
            Block::Piston { .. } | Block::PistonHead { .. } | Block::Target { .. } | Block::PressurePlate { .. } => 0.5,
            Block::NoteBlock { .. } | Block::Trapdoor { .. } | Block::FenceGate { .. } | Block::Door { iron: false, .. } => 3.0,
            Block::Glass | Block::Glowstone | Block::Lamp { .. } => 0.3,
            Block::Leaves { .. } => 0.2,
            Block::Slime | Block::Honey | Block::Tnt => 0.0,
            Block::Custom { id, flags, .. } => {
                if (*flags & MC_FLAG_IMMOVABLE) != 0 {
                    return 1200.0;
                }
                match id.as_str() {
                    "ancient_debris" | "netherite_block" | "anvil" | "chipped_anvil" | "damaged_anvil" => 1200.0,
                    "water" | "lava" | "bubble_column" => 100.0,
                    "end_stone" | "end_stone_bricks" | "end_stone_brick_slab" | "end_stone_brick_stairs" | "end_stone_brick_wall" | "dragon_egg" => 9.0,
                    "stone" | "cobblestone" | "mossy_cobblestone" | "deepslate" | "cobbled_deepslate"
                    | "smooth_stone" | "iron_block" | "gold_block" | "emerald_block" | "diamond_block"
                    | "iron_bars" | "chain" | "iron_trapdoor" | "iron_door" | "copper_block"
                    | "exposed_copper" | "weathered_copper" | "oxidized_copper"
                    | "waxed_copper_block" | "waxed_exposed_copper" | "waxed_weathered_copper" | "waxed_oxidized_copper"
                    | "bricks" | "nether_bricks" | "red_nether_bricks" | "tuff" | "tuff_bricks"
                    | "blackstone" | "polished_blackstone" | "polished_blackstone_bricks" | "basalt" | "polished_basalt" => 6.0,
                    "piston" | "sticky_piston" | "dirt" | "grass_block" | "sand" | "gravel" => 0.5,
                    "slime_block" | "honey_block" | "tnt" | "redstone_wire" | "fire" | "soul_fire" => 0.0,
                    s if s.ends_with("_bricks") || s.ends_with("_deepslate") || s.ends_with("_copper")
                        || s.ends_with("_copper_bulb") || s.ends_with("_lightning_rod") || s == "lightning_rod"
                        || (s.ends_with("_slab") && !s.contains("oak") && !s.contains("spruce") && !s.contains("birch") && !s.contains("jungle") && !s.contains("acacia") && !s.contains("cherry") && !s.contains("mangrove") && !s.contains("bamboo") && !s.contains("crimson") && !s.contains("warped"))
                        || (s.ends_with("_stairs") && !s.contains("oak") && !s.contains("spruce") && !s.contains("birch") && !s.contains("jungle") && !s.contains("acacia") && !s.contains("cherry") && !s.contains("mangrove") && !s.contains("bamboo") && !s.contains("crimson") && !s.contains("warped"))
                        || s.ends_with("_wall") => 6.0,
                    s if s.ends_with("_leaves") => 0.2,
                    s if s.ends_with("_wool") || s.ends_with("_bed") => 0.8,
                    s if s.ends_with("_planks") || s.ends_with("_log") || s.ends_with("_wood") || s.ends_with("_trapdoor") || s.ends_with("_door") || s.ends_with("_fence") || s.ends_with("_slab") || s.ends_with("_stairs") => 3.0,
                    _ => {
                        if (*flags & MC_FLAG_CONDUCTIVE) != 0 {
                            3.0
                        } else {
                            0.5
                        }
                    }
                }
            }
            _ => 0.1,
        }
    }

    pub fn slipperiness(&self) -> f32 {
        match self {
            Block::Solid { material } => material.slipperiness(),
            Block::Slime => 0.8,
            Block::Custom { id, .. } => match id.as_str() {
                "blue_ice" => 0.989,
                "ice" | "packed_ice" | "frosted_ice" => 0.98,
                "slime_block" => 0.8,
                _ => 0.6,
            },
            _ => 0.6,
        }
    }

    /// Check if this block exists in the given Minecraft version!
    pub fn check_version_support(&self, rules: VersionRules) -> Result<(), &'static str> {
        let is_beta = matches!(rules.version, MinecraftVersion::JavaBeta1_7);
        match self {
            Block::Lamp { .. } if is_beta => {
                Err("Redstone Lamp requires Java 1.2.1+ (Java 1.5+ bucket) or Bedrock")
            }
            Block::Tripwire { .. } if is_beta => {
                Err("Tripwire requires Java 1.3.1+ (Java 1.5+ bucket) or Bedrock")
            }
            Block::DaylightDetector { .. } if !rules.has_comparators => {
                Err("Daylight Detector requires Java 1.5+ or Bedrock")
            }
            Block::PressurePlate {
                kind: PlateKind::LightWeighted | PlateKind::HeavyWeighted,
                ..
            } if !rules.has_comparators => {
                Err("Weighted Pressure Plate requires Java 1.5+ or Bedrock")
            }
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
            Block::Container {
                kind: ContainerKind::Shelf | ContainerKind::CopperChest,
                ..
            } if !rules.has_shelf_and_copper_golem => {
                Err("Shelf & Copper Chest require Java 1.21.9–26.1")
            }
            Block::BubbleColumn { .. } if !rules.has_bubble_columns => {
                Err("Bubble Columns require Java 1.13+ or Bedrock")
            }
            Block::Custom { id, .. } => match id.as_str() {
                "creaking_heart" | "pale_moss_block" | "pale_moss_carpet" | "pale_hanging_moss"
                | "open_eyeblossom" | "closed_eyeblossom" | "resin_clump" | "resin_block"
                | "resin_bricks"
                    if !rules.has_pale_garden =>
                {
                    Err("Pale Garden / Creaking Heart block requires Java 1.21.4+ or Bedrock")
                }
                s if s.starts_with("pale_oak_") && !rules.has_pale_garden => {
                    Err("Pale Oak blocks require Java 1.21.4+ or Bedrock")
                }
                "crafter" if !rules.has_crafter => Err("Crafter requires Minecraft 1.21+"),
                s if s.ends_with("copper_bulb") && !rules.has_copper_bulb => {
                    Err("Copper Bulb requires Minecraft 1.21+")
                }
                "copper_golem_statue"
                | "exposed_copper_golem_statue"
                | "weathered_copper_golem_statue"
                | "oxidized_copper_golem_statue"
                | "waxed_copper_golem_statue"
                | "waxed_exposed_copper_golem_statue"
                | "waxed_weathered_copper_golem_statue"
                | "waxed_oxidized_copper_golem_statue"
                    if !rules.has_shelf_and_copper_golem =>
                {
                    Err("Copper Golem Statue requires Java 1.21.9–26.1")
                }
                "sculk_shrieker"
                | "sculk_catalyst"
                | "sculk_sensor"
                | "calibrated_sculk_sensor"
                | "chiseled_bookshelf"
                | "decorated_pot"
                    if !rules.has_sculk =>
                {
                    Err("Sculk / 1.19–1.20 block requires Java 1.18+ (1.19+) or Bedrock")
                }
                "respawn_anchor" | "target" if !rules.has_target => {
                    Err("Target / Respawn Anchor requires Java 1.16+ or Bedrock")
                }
                "barrel" | "blast_furnace" | "smoker" | "composter" | "lectern" | "bell"
                | "scaffolding" | "beehive" | "bee_nest"
                    if !rules.has_bubble_columns =>
                {
                    Err("1.14–1.15 block requires Java 1.13+ (1.14+) or Bedrock")
                }
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// Analog comparator output signal using slot-accurate `Inventory` when present (handles 1-stack / 16-stack / 64-stack, Crafter, Shelf 3-bit binary, Decorated Pot!).
    pub fn analog_output_with_inv(&self, inv: Option<&Inventory>) -> Option<u8> {
        if let Some(iv) = inv {
            match self {
                Block::Hopper { .. } | Block::Dropper { .. } | Block::Dispenser { .. } => {
                    return Some(iv.comparator_signal(false));
                }
                Block::Container {
                    kind: ContainerKind::Shelf,
                    ..
                } => {
                    return Some(iv.shelf_comparator_signal());
                }
                Block::Container { kind, .. }
                    if matches!(
                        kind,
                        ContainerKind::Barrel
                            | ContainerKind::Chest
                            | ContainerKind::CopperChest
                            | ContainerKind::ShulkerBox
                            | ContainerKind::Furnace
                            | ContainerKind::Crafter
                    ) =>
                {
                    return Some(iv.comparator_signal(matches!(kind, ContainerKind::Crafter)));
                }
                Block::Custom { id, .. } if id == "shelf" || id.ends_with("_shelf") => {
                    return Some(iv.shelf_comparator_signal());
                }
                Block::Custom { id, .. }
                    if matches!(
                        id.as_str(),
                        "decorated_pot"
                            | "brewing_stand"
                            | "blast_furnace"
                            | "smoker"
                            | "furnace"
                            | "chest"
                            | "trapped_chest"
                            | "copper_chest"
                            | "barrel"
                            | "hopper"
                            | "dropper"
                            | "dispenser"
                            | "crafter"
                            | "shulker_box"
                    ) || id.ends_with("_shulker_box")
                        || id.ends_with("_copper_chest") =>
                {
                    return Some(iv.comparator_signal(id == "crafter"));
                }
                _ => {}
            }
        }
        self.analog_output()
    }

    /// Analog comparator output signal if this block provides one (covers ALL vanilla special comparator sources!).
    pub fn analog_output(&self) -> Option<u8> {
        match self {
            Block::CopperBulb { lit, .. } => Some(if *lit { 15 } else { 0 }),
            Block::SculkSensor { power, frequency, .. } => {
                Some(if *frequency > 0 { *frequency } else { *power })
            }
            Block::Container { kind, signal, items } => {
                if matches!(kind, ContainerKind::Shelf) {
                    Some((*signal).min(7))
                } else if matches!(kind, ContainerKind::Lectern | ContainerKind::Composter | ContainerKind::Cauldron)
                    || *signal > 0
                    || *items == 0
                {
                    Some((*signal).min(kind.max_signal()))
                } else {
                    let slots = match kind {
                        ContainerKind::Furnace => 3,
                        ContainerKind::Crafter => 9,
                        _ => 27,
                    };
                    Some(container_items_to_signal(*items, slots))
                }
            }
            Block::Hopper { items, .. } => Some(container_items_to_signal(*items, 5)),
            Block::Dropper { items, .. } | Block::Dispenser { items, .. } => {
                Some(container_items_to_signal(*items, 9))
            }
            Block::Custom { id, props, .. } => match id.as_str() {
                "chiseled_bookshelf" => {
                    if let Some(slot) = props.get("last_interacted_slot").and_then(|s| s.parse::<u8>().ok()) {
                        return Some(slot.min(6));
                    }
                    for i in (0..6u8).rev() {
                        if props.get(&format!("slot_{}_occupied", i)).map(String::as_str) == Some("true") {
                            return Some(i + 1);
                        }
                    }
                    Some(0)
                }
                "decorated_pot" => {
                    if let Some(sig) = props.get("signal").and_then(|s| s.parse::<u8>().ok()) {
                        return Some(sig.min(15));
                    }
                    let cnt = props.get("count").and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
                    let ms = props
                        .get("max_stack")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(64)
                        .clamp(1, 64) as u32;
                    if cnt == 0 {
                        Some(0)
                    } else {
                        Some((1 + (14 * (cnt as u32).min(ms)) / ms).min(15) as u8)
                    }
                }
                "jukebox" => {
                    if props.get("has_record").map(String::as_str) == Some("false") {
                        return Some(0);
                    }
                    if let Some(rec) = props.get("record").map(String::as_str) {
                        let no_ns = rec.strip_prefix("minecraft:").unwrap_or(rec);
                        let clean = no_ns.strip_prefix("music_disc_").unwrap_or(no_ns);
                        let s = match clean {
                            "13" => 1,
                            "cat" => 2,
                            "blocks" => 3,
                            "chirp" => 4,
                            "far" => 5,
                            "mall" => 6,
                            "mellohi" => 7,
                            "stal" => 8,
                            "strad" | "lava_chicken" => 9,
                            "ward" | "tears" => 10,
                            "11" | "creator_music_box" => 11,
                            "wait" | "creator" => 12,
                            "pigstep" | "precipice" => 13,
                            "otherside" | "relic" => 14,
                            "5" => 15,
                            other => other.parse::<u8>().unwrap_or(0).min(15),
                        };
                        return Some(s);
                    }
                    Some(if props.get("has_record").map(String::as_str) == Some("true") {
                        1
                    } else {
                        0
                    })
                }
                "cake" => {
                    let bites = props
                        .get("bites")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(6);
                    Some(2 * (7 - bites))
                }
                "candle_cake" => Some(14),
                s if s.ends_with("_candle_cake") => Some(14),
                "command_block" | "repeating_command_block" | "chain_command_block" => Some(
                    props
                        .get("success_count")
                        .or_else(|| props.get("signal"))
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(15),
                ),
                "blast_furnace"
                | "smoker"
                | "furnace"
                | "brewing_stand"
                | "chest"
                | "trapped_chest"
                | "copper_chest"
                | "barrel"
                | "hopper"
                | "dropper"
                | "dispenser"
                | "crafter"
                | "shulker_box" => Some(
                    props
                        .get("signal")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(15),
                ),
                s if s.ends_with("_shulker_box") || s.ends_with("_copper_chest") => Some(
                    props
                        .get("signal")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(15),
                ),
                s if s == "shelf" || s.ends_with("_shelf") => Some(
                    props
                        .get("signal")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(7),
                ),
                s if s.ends_with("copper_golem_statue") => {
                    let pose = props
                        .get("copper_golem_pose")
                        .or_else(|| props.get("pose"))
                        .map(String::as_str)
                        .unwrap_or("standing");
                    Some(match pose {
                        "standing" => 1,
                        "sitting" => 2,
                        "running" => 3,
                        "star" => 4,
                        _ => 1,
                    })
                }
                "respawn_anchor" => Some(
                    match props.get("charges").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0) {
                        0 => 0,
                        1 => 3,
                        2 => 7,
                        3 => 11,
                        _ => 15,
                    },
                ),
                "bee_nest" | "beehive" => Some(
                    props
                        .get("honey_level")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(5),
                ),
                "end_portal_frame" => Some(if props.get("eye").map(String::as_str) == Some("true") {
                    15
                } else {
                    0
                }),
                "lava_cauldron" => Some(3),
                "water_cauldron" | "powder_snow_cauldron" | "potion_cauldron" => Some(
                    props
                        .get("level")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(1)
                        .min(3),
                ),
                "cauldron" => Some(0),
                "composter" => Some(
                    props
                        .get("level")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(8),
                ),
                "sculk_sensor" | "calibrated_sculk_sensor" => Some(
                    props
                        .get("frequency")
                        .or_else(|| props.get("power"))
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(15),
                ),
                "lectern" => {
                    if let Some(sig) = props.get("signal").and_then(|s| s.parse::<u8>().ok()) {
                        return Some(sig.min(15));
                    }
                    let has_book = props.get("has_book").map(String::as_str);
                    if has_book == Some("false") || (has_book.is_none() && props.get("page").is_none()) {
                        return Some(0);
                    }
                    let page = props.get("page").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
                    let pages = props
                        .get("total_pages")
                        .or_else(|| props.get("pages"))
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(15)
                        .max(1);
                    if pages <= 1 {
                        Some(if props.get("has_book").map(String::as_str) == Some("true") { 15 } else { 0 })
                    } else {
                        let page_idx = if props.contains_key("total_pages") {
                            page.saturating_sub(1).min(pages - 1)
                        } else {
                            page.min(pages - 1)
                        };
                        Some((1 + (page_idx * 14) / (pages - 1)).min(15) as u8)
                    }
                }
                "creaking_heart" => {
                    if let Some(sig) = props.get("signal").and_then(|s| s.parse::<u8>().ok()) {
                        return Some(sig.min(15));
                    }
                    let state = props.get("creaking_heart_state").map(String::as_str);
                    let active = props.get("active").map(String::as_str) == Some("true");
                    let awake = state == Some("awake") || active;
                    if !awake {
                        return Some(0);
                    }
                    if let Some(dist) = props
                        .get("creaking_distance")
                        .and_then(|s| s.parse::<f64>().ok())
                    {
                        let clamped = dist.clamp(0.0, 32.0);
                        let ss = 15.0 - (clamped / 32.0 * 15.0).floor();
                        return Some((ss as i32).clamp(1, 15) as u8);
                    }
                    Some(15)
                }
                s if s.ends_with("copper_bulb") => {
                    Some(if props.get("lit").map(String::as_str) == Some("true") {
                        15
                    } else {
                        0
                    })
                }
                _ => None,
            },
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
            Block::Leaves { kind, .. } => kind.as_str().into(),
            Block::Custom { id, .. } => id.clone(),
        }
    }

    pub const fn resource_cost(&self) -> u32 {
        match self {
            Block::Air | Block::Fluid { .. } | Block::BubbleColumn { .. } => 0,
            Block::Solid { .. }
            | Block::Custom { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::NoteBlock { .. }
            | Block::Trapdoor { .. }
            | Block::Door { .. }
            | Block::FenceGate { .. }
            | Block::Falling { .. }
            | Block::Tripwire { .. }
            | Block::Leaves { .. } => 1,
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
            Block::Leaves { .. } => 'g',
            Block::Custom { flags, .. } => {
                if (*flags & MC_FLAG_CONDUCTIVE) != 0 {
                    '#'
                } else if (*flags & MC_FLAG_COLLIDABLE) != 0 {
                    'g'
                } else {
                    '.'
                }
            }
        }
    }
}

/// Minecart variants (standard, Hopper Minecart with 5-slot through-block suction, Chest Minecart, TNT Minecart, Java Furnace Minecart).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MinecartKind {
    Normal,
    Hopper,
    Chest,
    Tnt,
    Furnace,
}

impl MinecartKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            MinecartKind::Normal => "minecart",
            MinecartKind::Hopper => "hopper_minecart",
            MinecartKind::Chest => "chest_minecart",
            MinecartKind::Tnt => "tnt_minecart",
            MinecartKind::Furnace => "furnace_minecart",
        }
    }

    pub const fn variant_str(self) -> &'static str {
        match self {
            MinecartKind::Normal => "normal",
            MinecartKind::Hopper => "hopper",
            MinecartKind::Chest => "chest",
            MinecartKind::Tnt => "tnt",
            MinecartKind::Furnace => "furnace",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "normal" | "minecart" => Some(MinecartKind::Normal),
            "hopper" | "hopper_minecart" | "minecart_hopper" => Some(MinecartKind::Hopper),
            "chest" | "chest_minecart" | "minecart_chest" => Some(MinecartKind::Chest),
            "tnt" | "tnt_minecart" | "minecart_tnt" => Some(MinecartKind::Tnt),
            "furnace" | "furnace_minecart" | "minecart_furnace" => Some(MinecartKind::Furnace),
            _ => None,
        }
    }

    pub fn default_inventory(self) -> Option<Inventory> {
        match self {
            MinecartKind::Hopper => Some(Inventory::new(5)),
            MinecartKind::Chest => Some(Inventory::new(27)),
            MinecartKind::Normal | MinecartKind::Tnt | MinecartKind::Furnace => None,
        }
    }
}

/// Height of a camel in its sitting pose (`2.375 - 1.43`).
pub const CAMEL_SITTING_HEIGHT: f64 = 0.945;
/// Age at which a tadpole turns into a frog.
pub const TADPOLE_GROW_AGE: u16 = 24_000;

/// Living Minecraft farm & technical-contraption mob types with exact vanilla hitboxes, HP & loot tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MobKind {
    Sheep,
    Chicken,
    IronGolem,
    Zombie,
    Skeleton,
    Stray,
    Creeper,
    Spider,
    Cow,
    Mooshroom,
    Pig,
    Villager,
    Witch,
    Piglin,
    ZombifiedPiglin,
    Enderman,
    Allay,
    CopperGolem,
    Blaze,
    WitherSkeleton,
    Slime,
    MagmaCube,
    Shulker,
    Cat,
    SnowGolem,
    Bee,
    Endermite,
    Frog,
    Guardian,
    Breeze,
    Silverfish,
    Hoglin,
    Zoglin,
    Drowned,
    Warden,
    Bogged,
    Creaking,
    Wither,
    ZombieVillager,
    Pillager,
    Vindicator,
    Evoker,
    Ravager,
    Vex,
    Turtle,
    Fox,
    Wolf,
    ElderGuardian,
    PiglinBrute,
    Armadillo,
    Ghast,
    Phantom,
    CaveSpider,
    Dolphin,
    Strider,
    Sniffer,
    Squid,
    GlowSquid,
    Goat,
    Ocelot,
    Pufferfish,
    Parrot,
    Husk,
    Axolotl,
    Rabbit,
    Horse,
    Donkey,
    Camel,
    Tadpole,
    WanderingTrader,
    Mule,
    Llama,
    TraderLlama,
    Bat,
}

impl MobKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            MobKind::Sheep => "sheep",
            MobKind::Chicken => "chicken",
            MobKind::IronGolem => "iron_golem",
            MobKind::Zombie => "zombie",
            MobKind::Skeleton => "skeleton",
            MobKind::Stray => "stray",
            MobKind::Creeper => "creeper",
            MobKind::Spider => "spider",
            MobKind::Cow => "cow",
            MobKind::Mooshroom => "mooshroom",
            MobKind::Pig => "pig",
            MobKind::Villager => "villager",
            MobKind::Witch => "witch",
            MobKind::Piglin => "piglin",
            MobKind::ZombifiedPiglin => "zombified_piglin",
            MobKind::Enderman => "enderman",
            MobKind::Allay => "allay",
            MobKind::CopperGolem => "copper_golem",
            MobKind::Blaze => "blaze",
            MobKind::WitherSkeleton => "wither_skeleton",
            MobKind::Slime => "slime",
            MobKind::MagmaCube => "magma_cube",
            MobKind::Shulker => "shulker",
            MobKind::Cat => "cat",
            MobKind::SnowGolem => "snow_golem",
            MobKind::Bee => "bee",
            MobKind::Endermite => "endermite",
            MobKind::Frog => "frog",
            MobKind::Guardian => "guardian",
            MobKind::Breeze => "breeze",
            MobKind::Silverfish => "silverfish",
            MobKind::Hoglin => "hoglin",
            MobKind::Zoglin => "zoglin",
            MobKind::Drowned => "drowned",
            MobKind::Warden => "warden",
            MobKind::Bogged => "bogged",
            MobKind::Creaking => "creaking",
            MobKind::Wither => "wither",
            MobKind::ZombieVillager => "zombie_villager",
            MobKind::Pillager => "pillager",
            MobKind::Vindicator => "vindicator",
            MobKind::Evoker => "evoker",
            MobKind::Ravager => "ravager",
            MobKind::Vex => "vex",
            MobKind::Turtle => "turtle",
            MobKind::Fox => "fox",
            MobKind::Wolf => "wolf",
            MobKind::ElderGuardian => "elder_guardian",
            MobKind::PiglinBrute => "piglin_brute",
            MobKind::Armadillo => "armadillo",
            MobKind::Ghast => "ghast",
            MobKind::Phantom => "phantom",
            MobKind::CaveSpider => "cave_spider",
            MobKind::Dolphin => "dolphin",
            MobKind::Strider => "strider",
            MobKind::Sniffer => "sniffer",
            MobKind::Squid => "squid",
            MobKind::GlowSquid => "glow_squid",
            MobKind::Goat => "goat",
            MobKind::Ocelot => "ocelot",
            MobKind::Pufferfish => "pufferfish",
            MobKind::Parrot => "parrot",
            MobKind::Husk => "husk",
            MobKind::Axolotl => "axolotl",
            MobKind::Rabbit => "rabbit",
            MobKind::Horse => "horse",
            MobKind::Donkey => "donkey",
            MobKind::Camel => "camel",
            MobKind::Tadpole => "tadpole",
            MobKind::WanderingTrader => "wandering_trader",
            MobKind::Mule => "mule",
            MobKind::Llama => "llama",
            MobKind::TraderLlama => "trader_llama",
            MobKind::Bat => "bat",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        let clean = clean.strip_suffix("_spawn_egg").unwrap_or(clean);
        match clean {
            "sheep" => Some(MobKind::Sheep),
            "chicken" => Some(MobKind::Chicken),
            "iron_golem" | "golem" => Some(MobKind::IronGolem),
            "zombie" => Some(MobKind::Zombie),
            "husk" => Some(MobKind::Husk),
            "drowned" => Some(MobKind::Drowned),
            "skeleton" => Some(MobKind::Skeleton),
            "stray" => Some(MobKind::Stray),
            "wither_skeleton" => Some(MobKind::WitherSkeleton),
            "creeper" => Some(MobKind::Creeper),
            "spider" => Some(MobKind::Spider),
            "cave_spider" => Some(MobKind::CaveSpider),
            "cow" => Some(MobKind::Cow),
            "mooshroom" => Some(MobKind::Mooshroom),
            "pig" => Some(MobKind::Pig),
            "villager" => Some(MobKind::Villager),
            "witch" => Some(MobKind::Witch),
            "piglin" => Some(MobKind::Piglin),
            "piglin_brute" => Some(MobKind::PiglinBrute),
            "zombified_piglin" | "zombie_pigman" => Some(MobKind::ZombifiedPiglin),
            "enderman" => Some(MobKind::Enderman),
            "allay" => Some(MobKind::Allay),
            "copper_golem" => Some(MobKind::CopperGolem),
            "blaze" => Some(MobKind::Blaze),
            "slime" => Some(MobKind::Slime),
            "magma_cube" => Some(MobKind::MagmaCube),
            "shulker" => Some(MobKind::Shulker),
            "cat" => Some(MobKind::Cat),
            "ocelot" => Some(MobKind::Ocelot),
            "snow_golem" => Some(MobKind::SnowGolem),
            "bee" => Some(MobKind::Bee),
            "endermite" => Some(MobKind::Endermite),
            "frog" => Some(MobKind::Frog),
            "guardian" => Some(MobKind::Guardian),
            "elder_guardian" => Some(MobKind::ElderGuardian),
            "breeze" => Some(MobKind::Breeze),
            "silverfish" => Some(MobKind::Silverfish),
            "hoglin" => Some(MobKind::Hoglin),
            "zoglin" => Some(MobKind::Zoglin),
            "warden" => Some(MobKind::Warden),
            "bogged" => Some(MobKind::Bogged),
            "creaking" => Some(MobKind::Creaking),
            "wither" | "ender_dragon" => Some(MobKind::Wither),
            "zombie_villager" => Some(MobKind::ZombieVillager),
            "pillager" => Some(MobKind::Pillager),
            "vindicator" => Some(MobKind::Vindicator),
            "evoker" => Some(MobKind::Evoker),
            "ravager" => Some(MobKind::Ravager),
            "vex" => Some(MobKind::Vex),
            "phantom" => Some(MobKind::Phantom),
            "armadillo" => Some(MobKind::Armadillo),
            "ghast" => Some(MobKind::Ghast),
            "turtle" => Some(MobKind::Turtle),
            "fox" => Some(MobKind::Fox),
            "wolf" => Some(MobKind::Wolf),
            "dolphin" => Some(MobKind::Dolphin),
            "strider" => Some(MobKind::Strider),
            "sniffer" => Some(MobKind::Sniffer),
            "squid" => Some(MobKind::Squid),
            "glow_squid" => Some(MobKind::GlowSquid),
            "goat" => Some(MobKind::Goat),
            "pufferfish" => Some(MobKind::Pufferfish),
            "parrot" => Some(MobKind::Parrot),
            "axolotl" => Some(MobKind::Axolotl),
            "rabbit" | "killer_bunny" => Some(MobKind::Rabbit),
            "horse" => Some(MobKind::Horse),
            "donkey" => Some(MobKind::Donkey),
            "camel" => Some(MobKind::Camel),
            "tadpole" => Some(MobKind::Tadpole),
            "wandering_trader" => Some(MobKind::WanderingTrader),
            "mule" => Some(MobKind::Mule),
            "llama" => Some(MobKind::Llama),
            "trader_llama" => Some(MobKind::TraderLlama),
            "bat" => Some(MobKind::Bat),
            _ => None,
        }
    }

    pub const fn max_health(self) -> f32 {
        match self {
            MobKind::Pufferfish | MobKind::Rabbit => 3.0,
            MobKind::Chicken | MobKind::SnowGolem => 4.0,
            MobKind::Parrot | MobKind::Tadpole | MobKind::Bat => 6.0,
            MobKind::Sheep | MobKind::Endermite | MobKind::Silverfish | MobKind::Wolf => 8.0,
            MobKind::Cow | MobKind::Mooshroom | MobKind::Pig | MobKind::Cat | MobKind::Ocelot | MobKind::Goat | MobKind::Bee | MobKind::Frog | MobKind::Fox | MobKind::Ghast | MobKind::Dolphin | MobKind::Squid | MobKind::GlowSquid => 10.0,
            MobKind::CopperGolem | MobKind::Armadillo | MobKind::CaveSpider => 12.0,
            MobKind::Piglin | MobKind::Spider | MobKind::Slime | MobKind::MagmaCube | MobKind::Bogged => 16.0,
            MobKind::Creaking => 1.0,
            MobKind::Vex | MobKind::Sniffer | MobKind::Axolotl => 14.0,
            MobKind::Zombie
            | MobKind::Husk
            | MobKind::ZombieVillager
            | MobKind::Drowned
            | MobKind::Skeleton
            | MobKind::Stray
            | MobKind::WitherSkeleton
            | MobKind::ZombifiedPiglin
            | MobKind::Creeper
            | MobKind::Villager
            | MobKind::Allay
            | MobKind::Blaze
            | MobKind::Phantom
            | MobKind::WanderingTrader
            | MobKind::Strider => 20.0,
            MobKind::Horse | MobKind::Donkey | MobKind::Mule | MobKind::Llama | MobKind::TraderLlama => 22.0,
            MobKind::Camel => 32.0,
            MobKind::Pillager | MobKind::Vindicator | MobKind::Evoker => 24.0,
            MobKind::Witch => 26.0,
            MobKind::Shulker | MobKind::Guardian | MobKind::Breeze | MobKind::Turtle => 30.0,
            MobKind::Enderman | MobKind::Hoglin | MobKind::Zoglin => 40.0,
            MobKind::PiglinBrute => 50.0,
            MobKind::ElderGuardian => 80.0,
            MobKind::IronGolem | MobKind::Ravager => 100.0,
            MobKind::Wither => 300.0,
            MobKind::Warden => 500.0,
        }
    }

    pub const fn half_width(self) -> f64 {
        match self {
            MobKind::Pufferfish | MobKind::Allay => 0.175,
            MobKind::Chicken | MobKind::Endermite | MobKind::Silverfish | MobKind::Vex | MobKind::Rabbit => 0.2,
            MobKind::CopperGolem => 0.245,
            MobKind::Frog | MobKind::Parrot | MobKind::Bat => 0.25,
            MobKind::SnowGolem | MobKind::Bee | MobKind::Armadillo | MobKind::CaveSpider | MobKind::WitherSkeleton => 0.35,
            MobKind::Axolotl => 0.375,
            MobKind::Squid | MobKind::GlowSquid => 0.4,
            MobKind::Guardian => 0.425,
            MobKind::ElderGuardian => 0.99875,
            MobKind::Turtle => 0.6,
            MobKind::Fox | MobKind::Wolf | MobKind::Ocelot => 0.3,
            MobKind::Warden | MobKind::Creaking | MobKind::Wither | MobKind::Phantom | MobKind::Dolphin | MobKind::Strider | MobKind::Goat | MobKind::Llama | MobKind::TraderLlama
            | MobKind::Sheep | MobKind::Cow | MobKind::Mooshroom | MobKind::Pig => 0.45,
            MobKind::Shulker => 0.5,
            MobKind::Ghast => 2.0,
            MobKind::IronGolem => 0.7,
            MobKind::Ravager => 0.975,
            MobKind::Sniffer => 0.95,
            MobKind::Horse | MobKind::Donkey | MobKind::Mule => 0.69825,
            MobKind::Camel => 0.85,
            MobKind::Tadpole => 0.2,
            MobKind::Spider | MobKind::Hoglin | MobKind::Zoglin => 0.7,
            MobKind::Slime | MobKind::MagmaCube => 0.52,
            _ => 0.3,
        }
    }

    pub const fn height(self) -> f64 {
        match self {
            MobKind::Endermite | MobKind::Silverfish | MobKind::Tadpole => 0.3,
            MobKind::Pufferfish => 0.35,
            MobKind::Turtle => 0.4,
            MobKind::Axolotl => 0.42,
            MobKind::Frog | MobKind::Phantom | MobKind::CaveSpider | MobKind::Rabbit => 0.5,
            MobKind::Allay | MobKind::Bee | MobKind::Dolphin => 0.6,
            MobKind::Armadillo => 0.65,
            MobKind::Chicken | MobKind::Cat | MobKind::Ocelot | MobKind::Fox => 0.7,
            MobKind::Vex | MobKind::Squid | MobKind::GlowSquid => 0.8,
            MobKind::Guardian | MobKind::Wolf => 0.85,
            MobKind::ElderGuardian => 1.9975,
            MobKind::Pig | MobKind::Spider | MobKind::Parrot | MobKind::Bat => 0.9,
            MobKind::CopperGolem => 0.98,
            MobKind::Slime | MobKind::MagmaCube | MobKind::Shulker => 1.0,
            MobKind::Sheep | MobKind::Goat => 1.3,
            MobKind::Cow | MobKind::Mooshroom | MobKind::Hoglin | MobKind::Zoglin => 1.4,
            MobKind::Creeper | MobKind::Strider => 1.7,
            MobKind::Sniffer => 1.75,
            MobKind::Breeze => 1.77,
            MobKind::Blaze => 1.8,
            MobKind::SnowGolem => 1.9,
            MobKind::Zombie
            | MobKind::Husk
            | MobKind::ZombieVillager
            | MobKind::Drowned
            | MobKind::Villager
            | MobKind::Witch
            | MobKind::Piglin
            | MobKind::PiglinBrute
            | MobKind::ZombifiedPiglin
            | MobKind::Pillager
            | MobKind::Vindicator
            | MobKind::WanderingTrader
            | MobKind::Evoker => 1.95,
            MobKind::Horse | MobKind::Mule => 1.6,
            MobKind::Donkey => 1.5,
            MobKind::Camel => 2.375,
            MobKind::Llama | MobKind::TraderLlama => 1.87,
            MobKind::Skeleton | MobKind::Stray | MobKind::Bogged => 1.99,
            MobKind::Ravager => 2.2,
            MobKind::WitherSkeleton => 2.4,
            MobKind::IronGolem | MobKind::Creaking => 2.7,
            MobKind::Enderman | MobKind::Warden => 2.9,
            MobKind::Wither => 3.5,
            MobKind::Ghast => 4.0,
        }
    }

    /// Wave 19 Gap #10: Dynamic half-width accounting for Pufferfish 3-stage inflation (`0.35 -> 0.50 -> 0.70`).
    #[inline]
    pub fn dynamic_half_width(self, meta: Option<&EntityMeta>) -> f64 {
        if self == MobKind::Pufferfish {
            match meta.map(|m| m.puffer_state).unwrap_or(0) {
                0 => 0.175,
                1 => 0.25,
                _ => 0.35,
            }
        } else {
            self.half_width()
        }
    }

    /// Wave 19 Gap #10: Dynamic height accounting for Pufferfish 3-stage inflation (`0.35 -> 0.50 -> 0.70`).
    #[inline]
    pub fn dynamic_height(self, meta: Option<&EntityMeta>) -> f64 {
        if self == MobKind::Pufferfish {
            match meta.map(|m| m.puffer_state).unwrap_or(0) {
                0 => 0.35,
                1 => 0.50,
                _ => 0.70,
            }
        } else if self == MobKind::Camel && meta.map(|m| m.camel_sitting).unwrap_or(false) {
            CAMEL_SITTING_HEIGHT
        } else {
            self.height()
        }
    }

    /// Maximum block height the mob walks up without jumping (vanilla `step_height` attribute).
    #[inline]
    pub const fn step_height(self) -> f64 {
        match self {
            MobKind::Camel => 1.5,
            MobKind::Horse | MobKind::Donkey | MobKind::Mule | MobKind::Llama | MobKind::TraderLlama => 1.0,
            _ => 0.6,
        }
    }

    /// `AbstractHorse`: horses, donkeys, mules, camels and llamas.
    #[inline]
    pub const fn is_mount(self) -> bool {
        matches!(self, MobKind::Horse | MobKind::Donkey | MobKind::Mule | MobKind::Camel) || self.is_llama()
    }

    #[inline]
    pub const fn is_llama(self) -> bool {
        matches!(self, MobKind::Llama | MobKind::TraderLlama)
    }

    /// Animals and villagers: a baby grows up after 24000 ticks.
    #[inline]
    pub const fn grows_up(self) -> bool {
        self.is_mount()
            || matches!(
                self,
                MobKind::Armadillo
                    | MobKind::Axolotl
                    | MobKind::Bee
                    | MobKind::Cat
                    | MobKind::Chicken
                    | MobKind::Cow
                    | MobKind::Dolphin
                    | MobKind::Fox
                    | MobKind::GlowSquid
                    | MobKind::Goat
                    | MobKind::Hoglin
                    | MobKind::Mooshroom
                    | MobKind::Ocelot
                    | MobKind::Pig
                    | MobKind::Rabbit
                    | MobKind::Sheep
                    | MobKind::Sniffer
                    | MobKind::Squid
                    | MobKind::Strider
                    | MobKind::Turtle
                    | MobKind::Villager
                    | MobKind::Wolf
            )
    }

    /// Base hitbox scale of the baby form. Camels are the one mob here that is not half size.
    #[inline]
    pub const fn baby_scale(self) -> f64 {
        match self {
            MobKind::Camel => 0.45,
            _ => 0.5,
        }
    }

    /// Complete vanilla Conduit hostile-mob target classification (all 28 hostile mobs!).
    pub const fn is_hostile_for_conduit(self) -> bool {
        matches!(
            self,
            MobKind::Zombie
                | MobKind::Husk
                | MobKind::ZombieVillager
                | MobKind::Drowned
                | MobKind::Skeleton
                | MobKind::Stray
                | MobKind::WitherSkeleton
                | MobKind::Bogged
                | MobKind::Creeper
                | MobKind::Spider
                | MobKind::CaveSpider
                | MobKind::Guardian
                | MobKind::ElderGuardian
                | MobKind::Witch
                | MobKind::Slime
                | MobKind::MagmaCube
                | MobKind::Breeze
                | MobKind::Silverfish
                | MobKind::Endermite
                | MobKind::Pillager
                | MobKind::Vindicator
                | MobKind::Evoker
                | MobKind::Ravager
                | MobKind::Vex
                | MobKind::Phantom
                | MobKind::PiglinBrute
                | MobKind::Blaze
                | MobKind::Ghast
                | MobKind::Warden
        )
    }

    pub const fn is_raider(self) -> bool {
        matches!(
            self,
            MobKind::Pillager | MobKind::Vindicator | MobKind::Evoker | MobKind::Ravager | MobKind::Witch
        )
    }

    pub const fn immune_to_fall_damage(self) -> bool {
        matches!(
            self,
            MobKind::Chicken
                | MobKind::IronGolem
                | MobKind::Allay
                | MobKind::Blaze
                | MobKind::CopperGolem
                | MobKind::Cat
                | MobKind::Ocelot
                | MobKind::Shulker
                | MobKind::Bee
                | MobKind::MagmaCube
                | MobKind::Breeze
                | MobKind::Wither
                | MobKind::Vex
                | MobKind::Ghast
                | MobKind::Phantom
                | MobKind::Parrot
                | MobKind::Bat
        )
    }

    pub const fn immune_to_fire(self) -> bool {
        matches!(
            self,
            MobKind::Blaze
                | MobKind::WitherSkeleton
                | MobKind::ZombifiedPiglin
                | MobKind::MagmaCube
                | MobKind::Warden
                | MobKind::Wither
                | MobKind::Ghast
                | MobKind::Strider
        )
    }

    pub const fn is_aquatic(self) -> bool {
        matches!(
            self,
            MobKind::Squid
                | MobKind::GlowSquid
                | MobKind::Dolphin
                | MobKind::Guardian
                | MobKind::ElderGuardian
                | MobKind::Turtle
                | MobKind::Pufferfish
                | MobKind::Axolotl
                | MobKind::Tadpole
        )
    }

    /// Wave 20: Alias for `is_aquatic()` used by Java/Bedrock Impaling & Axolotl checks.
    #[inline]
    pub const fn is_aquatic_mob(self) -> bool {
        self.is_aquatic()
    }

    /// Wave 20: Vanilla natural mob armor points (Zombie/Husk/Drowned/ZombieVillager = 2.0; Killer Bunny adds 8.0 via meta).
    #[inline]
    pub const fn natural_armor(self) -> f32 {
        match self {
            MobKind::Zombie | MobKind::Husk | MobKind::Drowned | MobKind::ZombieVillager => 2.0,
            _ => 0.0,
        }
    }

    pub const fn is_undead_mob(self) -> bool {
        matches!(
            self,
            MobKind::Zombie
                | MobKind::Husk
                | MobKind::ZombieVillager
                | MobKind::Drowned
                | MobKind::Skeleton
                | MobKind::Stray
                | MobKind::WitherSkeleton
                | MobKind::Bogged
                | MobKind::ZombifiedPiglin
                | MobKind::Zoglin
                | MobKind::Wither
                | MobKind::Phantom
        )
    }

    pub const fn breathes_air(self) -> bool {
        !self.is_undead_mob()
            && !self.is_aquatic()
            && !matches!(
                self,
                MobKind::IronGolem
                    | MobKind::SnowGolem
                    | MobKind::CopperGolem
                    | MobKind::Warden
                    | MobKind::Creaking
                    | MobKind::Blaze
                    | MobKind::MagmaCube
                    | MobKind::Ghast
                    | MobKind::Vex
                    | MobKind::Shulker
                    | MobKind::Allay
            )
    }

    pub const fn knockback_resistance(self) -> f64 {
        match self {
            MobKind::IronGolem | MobKind::Warden | MobKind::Shulker => 1.0,
            MobKind::Ravager => 0.75,
            MobKind::Hoglin | MobKind::Zoglin => 0.6,
            _ => 0.0,
        }
    }

    pub fn iron_golem_crackiness(health: f32, max_health: f32) -> &'static str {
        let ratio = if max_health > 0.0 { health / max_health } else { 1.0 };
        if ratio > 0.75 {
            "none"
        } else if ratio > 0.50 {
            "low"
        } else if ratio > 0.25 {
            "medium"
        } else {
            "high"
        }
    }

    pub fn slime_size_of(max_health: f32, meta: Option<&EntityMeta>) -> u8 {
        if let Some(m) = meta {
            if m.slime_size > 0 {
                return m.slime_size;
            }
        }
        if max_health >= 16.0 {
            4
        } else if max_health >= 4.0 {
            2
        } else {
            1
        }
    }

    pub fn death_loot_sized(self, sheared: bool, cooked: bool, slime_size: u8) -> Vec<(&'static str, u16)> {
        match self {
            MobKind::Slime => {
                if slime_size <= 1 {
                    vec![("slime_ball", 2)]
                } else {
                    vec![]
                }
            }
            MobKind::MagmaCube => {
                // Exact vanilla Mojang: Medium (2) & Large (4) Magma Cubes drop magma_cream; Tiny (1) drops ZERO!
                if slime_size > 1 {
                    vec![("magma_cream", 1)]
                } else {
                    vec![]
                }
            }
            _ => self.death_loot(sheared, cooked),
        }
    }

    pub const fn xp_value_sized(self, slime_size: u8) -> u16 {
        match self {
            MobKind::Slime | MobKind::MagmaCube => if slime_size > 1 { slime_size as u16 } else { 1 },
            _ => self.xp_value(),
        }
    }

    pub const fn is_undead_sun_burn(self) -> bool {
        matches!(
            self,
            MobKind::Zombie
                | MobKind::ZombieVillager
                | MobKind::Drowned
                | MobKind::Skeleton
                | MobKind::Stray
                | MobKind::Bogged
                | MobKind::Phantom
        )
    }

    /// Authentic vanilla loot drops on death `(item_name, count)` (fire-cooked when `cooked == true`).
    pub fn death_loot(self, sheared: bool, cooked: bool) -> Vec<(&'static str, u16)> {
        match self {
            MobKind::IronGolem => vec![("iron_ingot", 4), ("poppy", 1)],
            MobKind::Sheep => {
                let mut v = vec![(if cooked { "cooked_mutton" } else { "mutton" }, 2)];
                if !sheared {
                    v.push(("white_wool", 1));
                }
                v
            }
            MobKind::Chicken => vec![
                (if cooked { "cooked_chicken" } else { "chicken" }, 1),
                ("feather", 1),
            ],
            MobKind::Cow | MobKind::Mooshroom => vec![
                (if cooked { "cooked_beef" } else { "beef" }, 2),
                ("leather", 1),
            ],
            MobKind::Pig => vec![(if cooked { "cooked_porkchop" } else { "porkchop" }, 2)],
            MobKind::Hoglin => vec![
                (if cooked { "cooked_porkchop" } else { "porkchop" }, 3),
                ("leather", 1),
            ],
            MobKind::Zoglin => vec![("rotten_flesh", 2)],
            MobKind::Zombie | MobKind::Husk | MobKind::ZombieVillager => vec![("rotten_flesh", 1)],
            MobKind::Drowned => vec![("rotten_flesh", 1), ("copper_ingot", 1)],
            MobKind::Skeleton => vec![("bone", 1), ("arrow", 1)],
            MobKind::Stray => vec![("bone", 1), ("tipped_arrow", 1)],
            MobKind::Bogged => vec![("bone", 1), ("tipped_arrow", 1)],
            MobKind::WitherSkeleton => vec![("coal", 1), ("bone", 1)],
            MobKind::Creeper => vec![("gunpowder", 1)],
            MobKind::Spider | MobKind::Cat => vec![("string", 1)],
            MobKind::CaveSpider => vec![("string", 1), ("spider_eye", 1)],
            MobKind::Dolphin => vec![("cod", 1)],
            MobKind::Strider => vec![("string", 3)],
            MobKind::Squid => vec![("ink_sac", 2)],
            MobKind::GlowSquid => vec![("glow_ink_sac", 2)],
            MobKind::Witch => vec![
                ("redstone", 1),
                ("glowstone_dust", 1),
                ("sugar", 1),
                ("gunpowder", 1),
                ("glass_bottle", 1),
                ("spider_eye", 1),
                ("stick", 1),
            ],
            MobKind::Piglin => vec![("gold_nugget", 2)],
            MobKind::ZombifiedPiglin => vec![("gold_nugget", 2), ("rotten_flesh", 1)],
            MobKind::Enderman => vec![("ender_pearl", 1)],
            MobKind::Blaze => vec![("blaze_rod", 1)],
            MobKind::Slime => vec![("slime_ball", 2)],
            MobKind::MagmaCube => vec![("magma_cream", 1)],
            MobKind::Shulker => vec![("shulker_shell", 1)],
            MobKind::SnowGolem => vec![("snowball", 4)],
            MobKind::CopperGolem => vec![("copper_ingot", 2)],
            MobKind::Guardian => vec![("prismarine_shard", 2), ("prismarine_crystals", 1)],
            MobKind::ElderGuardian => vec![("wet_sponge", 1), ("prismarine_shard", 2), ("prismarine_crystals", 1)],
            MobKind::Turtle => vec![("seagrass", 1)],
            MobKind::Breeze => vec![("breeze_rod", 2)],
            MobKind::Warden => vec![("sculk_catalyst", 1)],
            MobKind::Wither => vec![("nether_star", 1)],
            MobKind::Pillager => vec![("arrow", 1)],
            MobKind::Vindicator => vec![("emerald", 1)],
            MobKind::Evoker => vec![("totem_of_undying", 1), ("emerald", 1)],
            MobKind::Ravager => vec![("saddle", 1)],
            MobKind::Ghast => vec![("ghast_tear", 1), ("gunpowder", 2)],
            MobKind::Phantom => vec![("phantom_membrane", 1)],
            MobKind::Pufferfish => vec![("pufferfish", 1)],
            MobKind::Parrot => vec![("feather", 2)],
            MobKind::Rabbit => vec![
                ("rabbit_hide", 1),
                (if cooked { "cooked_rabbit" } else { "rabbit" }, 1),
            ],
            MobKind::Villager
            | MobKind::Allay
            | MobKind::Bee
            | MobKind::Endermite
            | MobKind::Frog
            | MobKind::Fox
            | MobKind::Wolf
            | MobKind::Silverfish
            | MobKind::Creaking
            | MobKind::Vex
            | MobKind::PiglinBrute
            | MobKind::Armadillo
            | MobKind::Sniffer
            | MobKind::Goat
            | MobKind::Ocelot
            | MobKind::Camel
            | MobKind::Tadpole
            | MobKind::WanderingTrader
            | MobKind::Bat
            | MobKind::Axolotl => vec![],
            MobKind::Horse | MobKind::Donkey | MobKind::Mule | MobKind::Llama | MobKind::TraderLlama => vec![("leather", 1)],
        }
    }

    pub const fn xp_value(self) -> u16 {
        match self {
            MobKind::Villager
            | MobKind::IronGolem
            | MobKind::Allay
            | MobKind::CopperGolem
            | MobKind::SnowGolem
            | MobKind::Creaking
            | MobKind::Tadpole
            | MobKind::WanderingTrader
            | MobKind::Bat
            | MobKind::Sniffer => 0,
            MobKind::Sheep
            | MobKind::Chicken
            | MobKind::Cow
            | MobKind::Mooshroom
            | MobKind::Pig
            | MobKind::Cat
            | MobKind::Bee
            | MobKind::Frog
            | MobKind::Turtle
            | MobKind::Fox
            | MobKind::Wolf
            | MobKind::Armadillo
            | MobKind::Dolphin
            | MobKind::Strider
            | MobKind::Squid
            | MobKind::GlowSquid
            | MobKind::Goat
            | MobKind::Ocelot
            | MobKind::Pufferfish
            | MobKind::Parrot
            | MobKind::Axolotl
            | MobKind::Horse
            | MobKind::Donkey
            | MobKind::Mule
            | MobKind::Camel
            | MobKind::Llama
            | MobKind::TraderLlama
            | MobKind::Rabbit => 2,
            MobKind::Endermite | MobKind::Vex => 3,
            MobKind::Blaze | MobKind::Guardian | MobKind::ElderGuardian | MobKind::Breeze | MobKind::Evoker => 10,
            MobKind::Ravager | MobKind::PiglinBrute => 20,
            MobKind::Wither => 50,
            _ => 5,
        }
    }
}

/// Non-arrow projectile entities (Trident killers, Egg chicken farms, Snowball knockback, Ender Pearl stasis & chunk loading, 1.21+ Wind Charge wireless redstone!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProjectileKind {
    Trident,
    Egg,
    Snowball,
    EnderPearl,
    WindCharge,
    SmallFireball,
    LargeFireball,
    WitherSkull,
    FireworkRocket,
    ExperienceBottle,
    FishingBobber,
    SplashPotion,
    LingeringPotion,
    ShulkerBullet,
    DragonFireball,
    LlamaSpit,
}

impl ProjectileKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ProjectileKind::Trident => "trident",
            ProjectileKind::Egg => "egg",
            ProjectileKind::Snowball => "snowball",
            ProjectileKind::EnderPearl => "ender_pearl",
            ProjectileKind::WindCharge => "wind_charge",
            ProjectileKind::SmallFireball => "small_fireball",
            ProjectileKind::LargeFireball => "large_fireball",
            ProjectileKind::WitherSkull => "wither_skull",
            ProjectileKind::FireworkRocket => "firework_rocket",
            ProjectileKind::ExperienceBottle => "experience_bottle",
            ProjectileKind::FishingBobber => "fishing_bobber",
            ProjectileKind::SplashPotion => "splash_potion",
            ProjectileKind::LingeringPotion => "lingering_potion",
            ProjectileKind::ShulkerBullet => "shulker_bullet",
            ProjectileKind::DragonFireball => "dragon_fireball",
            ProjectileKind::LlamaSpit => "llama_spit",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let clean = low.strip_prefix("minecraft:").unwrap_or(&low);
        match clean {
            "trident" => Some(ProjectileKind::Trident),
            "egg" => Some(ProjectileKind::Egg),
            "snowball" => Some(ProjectileKind::Snowball),
            "ender_pearl" => Some(ProjectileKind::EnderPearl),
            "wind_charge" => Some(ProjectileKind::WindCharge),
            "small_fireball" | "fire_charge" => Some(ProjectileKind::SmallFireball),
            "large_fireball" | "fireball" | "ghast_fireball" => Some(ProjectileKind::LargeFireball),
            "wither_skull" => Some(ProjectileKind::WitherSkull),
            "firework_rocket" | "firework" => Some(ProjectileKind::FireworkRocket),
            "experience_bottle" | "thrown_exp_bottle" | "xp_bottle" => Some(ProjectileKind::ExperienceBottle),
            "fishing_bobber" | "fishing_hook" => Some(ProjectileKind::FishingBobber),
            "splash_potion" | "potion" | "thrown_potion" => Some(ProjectileKind::SplashPotion),
            "lingering_potion" => Some(ProjectileKind::LingeringPotion),
            "shulker_bullet" => Some(ProjectileKind::ShulkerBullet),
            "dragon_fireball" => Some(ProjectileKind::DragonFireball),
            "llama_spit" => Some(ProjectileKind::LlamaSpit),
            _ => None,
        }
    }
}

/// Dynamic 3D Physics & Farm Entities (FallingBlocks, PrimedTNT, Items, Projectiles, Minecarts, Mobs, Boats, ArmorStands, XP Orbs).
#[derive(Debug, Clone, PartialEq)]
pub enum EntityKind {
    FallingBlock { kind: GravityKind },
    PrimedTnt { fuse: u16 },
    Item { name: String, count: u16 },
    Arrow { stuck: bool },
    Projectile { kind: ProjectileKind, stuck: bool },
    Minecart {
        axis: RailAxis,
        variant: MinecartKind,
        inventory: Option<Inventory>,
        fuse: Option<u16>,
    },
    Mob {
        mob_type: MobKind,
        health: f32,
        max_health: f32,
        sheared: bool,
        baby: bool,
        ai_timer: u16,
        fall_distance: f32,
        hurt_cooldown: u8,
        on_fire: u16,
    },
    Boat {
        wood: String,
        inventory: Option<Inventory>,
    },
    ItemFrame {
        facing: Dir,
        has_item: bool,
        rotation: u8,
        glow: bool,
    },
    ArmorStand,
    XpOrb { value: u16 },
    EndCrystal {
        show_bottom: bool,
        beam_target: Option<Pos>,
    },
    AreaEffectCloud {
        effect: String,
        radius: f32,
        radius_per_tick: f32,
        radius_on_use: f32,
        duration: u16,
        wait_time: u16,
        reapplication_delay: u16,
        is_dragon_breath: bool,
    },
    EvokerFangs {
        warmup: u8,
        life: u8,
        owner_id: u32,
    },
}

/// Sidecar runtime physics metadata keyed by `Entity::id` (portal cooldown, Wither/Powder Snow freeze,
/// Stray conversion, Piglin bartering, Wind Charge launch-altitude fall reset, Mace armor/toughness,
/// falling-block/TNT-minecart fall distance, and Ender Pearl owner).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntityMeta {
    pub portal_cooldown: u16,
    pub wither_ticks: u16,
    pub freeze_ticks: u16,
    pub stray_convert_ticks: u16,
    pub barter_timer: u16,
    pub wind_launch_y: Option<f64>,
    /// Optional override for Wind Charge burst block radius (`0.0` = default 2.5, Breeze sets `3.0`).
    pub wind_burst_radius: f32,
    pub armor: f32,
    pub armor_toughness: f32,
    /// Total Protection enchantment points (EPF) across armor pieces (`4%` each, capped at `20` = 80%; full Protection IV = `16`).
    pub protection_points: u8,
    pub fall_distance: f32,
    pub owner: Option<String>,
    /// Slime / MagmaCube size tier (`1` tiny, `2` medium, `4` large; `0` = default 2).
    pub slime_size: u8,
    /// Vehicle / passenger riding link (Minecart / Boat passenger system!).
    pub passenger: Option<u32>,
    pub vehicle: Option<u32>,
    /// 1.21 Trial Chamber potion effects remaining ticks:
    /// - `infested_ticks`: 10% chance per damage event -> 1-2 Silverfish (Silverfish immune!)
    /// - `oozing_ticks`: on death -> 2 medium Slimes (size=2), capped at 24 in 5x5x5 (Slime immune!)
    /// - `weaving_ticks`: 0.5x/0.25x cobweb speed; on death -> places 2-3 cobwebs!
    /// - `wind_charged_ticks`: on death -> 3.5-block Wind Burst (knockback + wireless redstone toggle!)
    pub infested_ticks: u16,
    pub oozing_ticks: u16,
    pub weaving_ticks: u16,
    pub wind_charged_ticks: u16,
    /// Java 26.1 Copper Golem oxidation stage (`0=unaffected..=3=oxidized`), waxed flag & timer.
    pub copper_oxidation: u8,
    pub copper_waxed: bool,
    pub copper_ox_timer: u32,
    /// Post-dismount cooldown (`20 GT` after Activator Rail eject so minecart doesn't instantly re-mount!).
    pub dismount_cooldown: u8,
    /// 2nd passenger slot for vanilla 2-seat Boats (Chest Boats hold 1).
    pub passenger2: Option<u32>,
    /// Boat rowing thrust vector `[x, z]` (`0.04 blk/GT` -> 72.7 m/s on Blue Ice, 40 m/s on Packed Ice!).
    pub boat_thrust: [f32; 2],
    /// Boat bubble-column shake counter (60 GT on Magma column -> sink & eject passengers!).
    pub boat_bubble_ticks: u16,
    /// Underwater drowning / Zombie->Drowned conversion counter (600 GT total).
    pub drown_ticks: u16,
    /// Nether mob Overworld zombification counter (Piglin->ZombifiedPiglin / Hoglin, 300 GT).
    pub zombify_ticks: u16,
    /// Frog variant (`0`=Temperate->Ochre, `1`=Cold->Verdant, `2`=Warm->Pearlescent Froglight!).
    pub frog_variant: u8,
    /// Allay 600-GT Note Block memory, held-item non-stackable filter, carried pickup & 60-GT throw cooldown!
    pub allay_note_pos: Option<Pos>,
    pub allay_note_timer: u16,
    pub allay_held_item: Option<String>,
    pub allay_carrying: Option<(String, u16)>,
    pub allay_throw_cooldown: u16,
    /// Mooshroom variant (`false` = red, `true` = brown after lightning conversion!).
    pub mooshroom_brown: bool,
    /// Bee pollen / Beehive pollination state.
    pub bee_pollen: bool,
    /// Creeper charged/powered state (explosion power 6.0 vs 3.0).
    pub charged: bool,
    /// Preserved Shulker Box inventory on dropped `shulker_box` item entities!
    pub shulker_contents: Option<crate::storage::Inventory>,
    /// Latched HopperMinecart activator-rail lock (`true` after crossing powered Activator Rail until unpowered Activator Rail).
    pub hopper_disabled: bool,
    /// Java Furnace Minecart remaining fuel ticks (coal/charcoal adds 3600 GT, max 32000 GT).
    pub furnace_fuel: u32,
    /// Bedrock Hopper Minecart 2-GT container suction cooldown (`0` on Java, `1` on Bedrock).
    pub cart_suction_cooldown: u8,
    /// 1.21.4 Pale Garden: linked `creaking_heart` block position & 100-GT resin farm cooldown.
    pub creaking_heart_pos: Option<Pos>,
    pub resin_cooldown: u16,
    /// Wither boss: 220-GT spawn invulnerability countdown & Blue Skull (`charged = true`) obsidian-breaker flag.
    pub wither_invuln_ticks: u16,
    pub wither_skull_charged: bool,
    /// Villager / ZombieVillager trading-hall state: Weakness, Golden Apple curing timer (`3600..=6000` GT), cure count, profession, food & sleep tick.
    pub weakness_ticks: u16,
    pub weakness_amp: u8,
    pub cure_ticks: u16,
    pub cured_count: u8,
    pub villager_profession: Option<String>,
    pub villager_food: u16,
    pub last_slept_gt: u64,
    /// Warden real AI: anger `0..=150`, target entity ID, 1200-GT calm dig-down counter, 60-GT Sonic Boom cooldown & 34-GT charge.
    pub warden_anger: u8,
    pub warden_target: Option<u32>,
    pub warden_calm_ticks: u16,
    pub warden_sonic_cd: u16,
    pub warden_sonic_charge: u8,
    /// Glowing status effect remaining ticks (Bell highlights Raiders for `60 GT`).
    pub glowing_ticks: u16,
    /// FireworkRocket flight timer (`life` / `lifetime`, default 25 GT).
    pub firework_life: u16,
    pub firework_lifetime: u16,
    /// FishingBobber hooked mob/item entity ID.
    pub hooked_entity: Option<u32>,
    /// Wave 15: Undead/mob helmet protection & durability (`u16::MAX` for carved_pumpkin/skulls).
    pub helmet: Option<String>,
    pub helmet_durability: u16,
    /// Wave 15: Zombie->Drowned 2-stage shaking conversion (`600 GT` submerged -> `drown_converting=true` -> `300 GT` -> `Drowned`).
    pub drown_converting: bool,
    /// Wave 15: Piglin/Hoglin `IsImmuneToZombification` flag.
    pub is_immune_to_zombification: bool,
    /// Wave 15: Baby mob maturation countdown (e.g., Baby Turtle drops `turtle_scute` on maturation).
    pub baby_grow_ticks: u32,
    /// Wave 15: Thrown `SplashPotion` / `LingeringPotion` effect name (`"water"`, `"weakness"`, `"wind_charged"`, etc.).
    pub potion_effect: Option<String>,
    /// Wave 15: Guardian / Elder Guardian 80/60-GT 3D-LOS laser charge counter & locked target entity ID.
    pub guardian_beam_ticks: u8,
    pub guardian_target: Option<u32>,
    /// Wave 16: Villager Job-Site Workstation claiming, daily restocks (`max 2/day` during `2000..=9000` GT) & trade uses/demand.
    pub workstation_pos: Option<Pos>,
    pub restocks_today: u8,
    pub last_restock_day: u32,
    pub trade_uses: u8,
    pub max_trade_uses: u8,
    pub total_trades: u16,
    pub trade_demand: i16,
    /// Wave 16: Equipped boots (`leather_boots` grants powder-snow walkability) & leather armor piece count (freeze immunity).
    pub boots: Option<String>,
    pub leather_armor_pieces: u8,
    /// Wave 16: Flaming Arrow state (ignited passing through Lava/Fire; extinguishes in Water).
    pub arrow_on_fire: bool,
    /// Wave 17: Skeleton/Stray/Bogged bow shooter tracking, arrow status effects & last attacker for Music Disc drops.
    pub arrow_shooter_kind: Option<MobKind>,
    pub arrow_effect: Option<String>,
    pub last_attacker_kind: Option<MobKind>,
    pub slowness_ticks: u16,
    pub poison_ticks: u16,
    /// Wave 17: Frost Walker enchantment level (`0`, `1`, `2`) for temporary `frosted_ice` water freezing.
    pub frost_walker_level: u8,
    /// Wave 17: Silverfish `SilverfishWakeUpFriendsGoal` 20-GT call-for-help countdown (`21x11x21` infested-block cascade).
    pub silverfish_call_ticks: u8,
    /// Wave 17: Piglin gold-armor neutrality piece count (`>= 1` neutral) & provocation/aggro timer (`600 GT`).
    pub gold_armor_pieces: u8,
    pub piglin_angry_ticks: u16,
    /// Wave 17: Armadillo undead-threat roll-up state, 80-GT unroll countdown & passive scute shedding timer (`6000..=10800 GT`).
    pub armadillo_rolled: bool,
    pub armadillo_unroll_timer: u8,
    pub scute_shed_timer: u16,
    /// Wave 17: Ghast `LargeFireball` reflection state ("Return to Sender" 1000-dmg instant Ghast kill) & source Ghast ID.
    pub fireball_reflected: bool,
    pub fireball_source_id: Option<u32>,
    /// Wave 18: General mob air supply (`0` = full 300 GT air, `>= 300` drowning), 20-GT drown cadence,
    /// Water Breathing, Fire Resistance, Swiftness, Levitation & Dolphin's Grace timers.
    pub air_lost: u16,
    pub drown_dmg_timer: u8,
    pub water_breathing_ticks: u16,
    pub fire_resistance_ticks: u16,
    pub swiftness_ticks: u16,
    pub levitation_ticks: u16,
    pub dolphins_grace_ticks: u16,
    /// Wave 18: Witch 32-GT potion-drinking state machine & currently held drinking potion.
    pub witch_drink_ticks: u8,
    pub witch_drinking_potion: Option<String>,
    /// Wave 18: Blaze 60-GT flame charge + 3-SmallFireball 6-GT burst + 100-GT recharge state machine.
    pub blaze_attack_step: u8,
    pub blaze_charge_ticks: u8,
    /// Wave 18: Zombified Piglin 35-block anger timer (`400..=799 GT`) & player-hit credit (`100 GT`).
    pub zombified_piglin_anger: u16,
    pub last_hurt_by_player_ticks: u16,
    /// Wave 18: Shulker shell peek (`0` closed = +20 armor & projectile deflection, `30` idle peek, `100` open) & homing bullet target.
    pub shulker_peek: u8,
    pub shulker_bullet_target: Option<u32>,
    /// Wave 18: Dolphin dry-out timer (`2400 GT`), Strider shivering state, Sniffer dig state/cooldown/20-pos history.
    pub dolphin_dry_ticks: u16,
    pub strider_shivering: bool,
    pub sniffer_dig_ticks: u8,
    pub sniffer_cooldown: u16,
    pub sniffer_dug_history: Vec<Pos>,
    /// Wave 18: Enderman `#enderman_holdable` carried block ID (persists & drops on death).
    pub enderman_held_block: Option<String>,
    /// Wave 18: Bedrock `underwater_tnt` flag on `PrimedTnt` (destroys submerged blocks without Sand).
    pub underwater_tnt: bool,
    /// Wave 19 Gap #1: Per-entity `AreaEffectCloud` reapplication cooldown map (`entity_id -> next_eligible_gt`).
    pub cloud_victims: BTreeMap<u32, u64>,
    /// Wave 19 Gap #2: Autonomous Creeper 30-GT proximity swell (`0..=30`) & flint-and-steel force-ignite lock.
    pub creeper_swell: u8,
    pub creeper_ignited: bool,
    /// Wave 19 Gap #3: Evoker spell cooldowns (`fangs`, `vex`, `wololo`) & Vex 30..119s starvation countdown.
    pub vex_life_ticks: Option<u16>,
    pub evoker_spell_cd: u16,
    pub evoker_vex_cd: u16,
    pub evoker_wololo_cd: u16,
    /// Wave 19 Gap #4: Offhand item (`"totem_of_undying"`) & real combat status effects (Regen, Absorption, Strength, Resistance).
    pub offhand_item: Option<String>,
    pub regeneration_ticks: u16,
    pub regeneration_amp: u8,
    pub absorption_hp: f32,
    pub absorption_ticks: u16,
    pub strength_ticks: u16,
    pub strength_amp: u8,
    pub resistance_ticks: u16,
    pub resistance_amp: u8,
    /// Wave 19 Gap #5: Bee nectar crop-growth counter (`0..=10`), anger timer, stung flag & 200..1200 GT post-sting death timer.
    pub bee_crops_grown: u8,
    pub bee_angry_ticks: u16,
    pub bee_has_stung: bool,
    pub bee_death_timer: u16,
    /// Wave 19 Gap #6: Ravager 40-GT shield stun, 20-GT roar countdown, attack cooldown & Goat ramming/horns!
    pub ravager_stun_ticks: u16,
    pub ravager_roar_ticks: u16,
    pub ravager_attack_cd: u8,
    pub goat_left_horn_lost: bool,
    pub goat_right_horn_lost: bool,
    pub goat_screaming: bool,
    pub goat_ram_target: Option<[f64; 3]>,
    pub goat_ram_cd: u16,
    /// Wave 19 Gap #8: Villager 6000-GT breeding cooldown & Iron Golem 600-GT last-seen tick.
    pub breed_cooldown: u16,
    pub last_golem_seen_gt: u64,
    /// Wave 19 Gap #3: Sheep wool color (`0`=white, `11`=blue, `14`=red for Evoker Wololo!).
    pub sheep_color: u8,
    /// Wave 19 Gap #10: Pufferfish 3-stage proximity inflation (`0=0.35`, `1=0.50`, `2=0.70`) & inflate/deflate timers.
    pub puffer_state: u8,
    pub puffer_inflate_ticks: u16,
    pub puffer_deflate_ticks: u16,
    /// Wave 20 Gap #1: Allay dancing near playing Jukebox (<=3 blks) & 6000-GT Amethyst Shard duplication cooldown.
    pub allay_dancing: bool,
    pub allay_duplication_cooldown: u16,
    /// Wave 20 Gap #2: Parrot jukebox dancing, seed taming, 20-block hostile mimicry & Bedrock Fatal Poison (`20000 GT`).
    pub parrot_dancing: bool,
    pub parrot_tamed: bool,
    pub parrot_mimic_kind: Option<MobKind>,
    pub fatal_poison_ticks: u16,
    /// Wave 20 Gap #3: Husk difficulty-scaled Hunger melee effect (`140`/`280`/`420 GT`).
    pub hunger_ticks: u16,
    /// Wave 20 Gap #4: Axolotl variant (`0..=4`), 6000-GT dry-out counter, 200-GT Play Dead & Mining Fatigue timer.
    pub axolotl_variant: u8,
    pub axolotl_dry_ticks: u16,
    pub play_dead_ticks: u16,
    pub mining_fatigue_ticks: u16,
    /// Wave 20 Gap #5: Rabbit fur variant (`0..=5`, `99` = Killer Bunny) & 40-GT carrot-raid cooldown.
    pub rabbit_variant: u8,
    pub rabbit_more_carrot_ticks: u16,
    /// Wave 20 Gap #8: Crossbow Piercing (`0..=4`), Java-only Spectral Arrow, pierced IDs, Shield raise/disable (`100 GT`).
    pub arrow_piercing: u8,
    pub arrow_is_spectral: bool,
    pub arrow_pierced_ids: Vec<u32>,
    pub shield_raised_ticks: u8,
    pub shield_disabled_ticks: u16,
    /// Wave 20 Gap #9: Trident `Impaling I-V` & `Loyalty I-III` return flight state.
    pub trident_impaling: u8,
    pub trident_loyalty: u8,
    pub trident_owner_pos: Option<[f64; 3]>,
    pub trident_returning: bool,
    pub trident_returned: bool,
    /// Wave 21: `AbstractHorse` state (horse, donkey, camel).
    pub tamed: bool,
    pub saddled: bool,
    /// Ridden jump strength attribute (`0.0` = species default: horse 0.7, donkey 0.5, camel 0.42).
    pub horse_jump_strength: f32,
    /// Movement speed attribute (`0.0` = species default: horse 0.225, donkey 0.175, camel 0.09).
    pub horse_speed: f32,
    pub horse_armor: Option<String>,
    /// Mojang encoding: coat colour `0..=6` in the low byte, markings `0..=4` in the high byte.
    pub horse_variant: u16,
    pub has_chest: bool,
    /// Contents of a donkey's or mule's 15-slot chest, or a llama's 3 slots per point of strength.
    pub mob_inventory: Option<crate::storage::Inventory>,
    /// `AbstractHorse` temper: food raises it, and it is the chance (out of 100, llamas 30) that a ride tames.
    pub temper: u8,
    /// Llamas: strength `1..=5` (`0` counts as 3), coat `0..=3` (creamy, white, brown, gray) and carpet.
    pub llama_strength: u8,
    pub llama_variant: u8,
    pub llama_carpet: Option<String>,
    /// Llamas: who it is spitting at and ticks until the next spit.
    pub spit_target: Option<u32>,
    pub spit_cooldown: u8,
    /// Llama caravan links: the llama it follows, and the one that follows it.
    pub caravan_head: Option<u32>,
    pub caravan_tail: Option<u32>,
    /// Lead: held by another entity, or tied to the fence at this position.
    pub leash_holder: Option<u32>,
    pub leash_knot: Option<Pos>,
    /// Bats: awake and flying instead of hanging from the block above.
    pub bat_flying: bool,
    /// `NoAI`: the mob has no goals and never moves by itself.
    pub no_ai: bool,
    /// Cell a bat flies to, a turtle nests in, or a pregnant frog walks to.
    pub walk_target: Option<Pos>,
    /// Turtles: carries an egg, ticks spent digging the nest, and the beach it returns to. Frogs: carries spawn.
    pub has_egg: bool,
    pub lay_egg_ticks: u8,
    pub home_pos: Option<Pos>,
    pub frog_pregnant: bool,
    pub camel_sitting: bool,
    /// Remaining ticks of the sit-down (40) or stand-up (52) pose change; the camel cannot walk or dash meanwhile.
    pub camel_pose_ticks: u8,
    pub camel_dash_cooldown: u8,
    /// Ticks until an idle camel sits down or gets up by itself (`0` = not decided yet).
    pub camel_rest_ticks: u16,
    /// Tamed wolves and cats: told to sit, and whether their owner has left the world (they sit down then too).
    pub pet_sitting: bool,
    pub owner_offline: bool,
    /// Tadpole growth `0..=24000`.
    pub tadpole_age: u16,
    /// Wandering trader: Invisibility left, current 32 GT drink, and despawn delay (`0` = never, as with a spawn egg).
    pub invisibility_ticks: u16,
    pub drink_timer: u8,
    pub drinking_item: Option<String>,
    pub trader_despawn_ticks: u32,
    /// Wandering trader trade list, rolled the first time someone looks at it.
    pub trader_offers: Vec<crate::trades::TradeOffer>,
    /// Breeding: love left (`0..=600`), chosen partner (a baby: the adult it follows), and courtship progress
    /// (camels, goats and other brain-driven animals: ticks until the birth).
    /// `breed_cooldown` is the 6000 GT wait afterwards.
    pub in_love_ticks: u16,
    pub mate: Option<u32>,
    pub court_ticks: u8,
    /// Name tag text. A named mob is persistent.
    pub custom_name: Option<String>,
    /// Latched once a vindicator was named exactly `Johnny`.
    pub vindicator_johnny: bool,
    /// Raid vindicator door breaking: progress `0..=240` and the lower door half being hit.
    pub door_break_ticks: u16,
    pub door_break_pos: Option<Pos>,
    pub melee_cooldown: u8,
    pub trident_channeling: bool,
    /// Fishing bobber: rod enchantments, open-water result and the wait -> approach -> bite countdowns.
    pub fishing_lure: u8,
    pub fishing_luck: u8,
    pub fishing_open_water: bool,
    pub fishing_wait_ticks: u16,
    pub fishing_hook_ticks: u8,
    pub fishing_bite_ticks: u8,
}

impl EntityMeta {
    /// Saddle, horse armour, chest and chest contents that a dying mount drops.
    pub fn mount_drops(&self) -> Vec<(String, u16)> {
        let mut out = Vec::new();
        if self.saddled {
            out.push(("saddle".to_string(), 1));
        }
        if let Some(armor) = &self.horse_armor {
            out.push((armor.clone(), 1));
        }
        if let Some(carpet) = &self.llama_carpet {
            out.push((carpet.clone(), 1));
        }
        if self.has_chest {
            out.push(("chest".to_string(), 1));
        }
        if let Some(inv) = &self.mob_inventory {
            out.extend(inv.slots.iter().flatten().map(|s| (s.item.clone(), s.count as u16)));
        }
        out
    }
}

/// Armour points and toughness of a horse armour item.
pub fn horse_armor_points(item: &str) -> Option<(f32, f32)> {
    match item {
        "leather_horse_armor" => Some((3.0, 0.0)),
        "iron_horse_armor" => Some((5.0, 0.0)),
        "golden_horse_armor" => Some((7.0, 0.0)),
        "diamond_horse_armor" => Some((11.0, 2.0)),
        _ => None,
    }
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
    pub fn mob_kind(&self) -> Option<MobKind> {
        match self.kind {
            EntityKind::Mob { mob_type, .. } => Some(mob_type),
            _ => None,
        }
    }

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
            EntityKind::Projectile { kind, .. } => kind.as_str(),
            EntityKind::Minecart { variant, .. } => variant.as_str(),
            EntityKind::Mob { .. } => "mob",
            EntityKind::Boat { inventory, .. } => {
                if inventory.is_some() {
                    "chest_boat"
                } else {
                    "boat"
                }
            }
            EntityKind::ItemFrame { glow, .. } => {
                if *glow {
                    "glow_item_frame"
                } else {
                    "item_frame"
                }
            }
            EntityKind::ArmorStand => "armor_stand",
            EntityKind::XpOrb { .. } => "xp_orb",
            EntityKind::EndCrystal { .. } => "end_crystal",
            EntityKind::AreaEffectCloud { .. } => "area_effect_cloud",
            EntityKind::EvokerFangs { .. } => "evoker_fangs",
        }
    }

    pub fn new_end_crystal(id: u32, pos: [f64; 3], show_bottom: bool) -> Self {
        Self {
            id,
            pos,
            vel: [0.0, 0.0, 0.0],
            kind: EntityKind::EndCrystal {
                show_bottom,
                beam_target: None,
            },
            age: 0,
            on_ground: true,
            alive: true,
        }
    }

    pub fn new_chest_boat(id: u32, pos: [f64; 3], vel: [f64; 3], wood: impl Into<String>) -> Self {
        Self {
            id,
            pos,
            vel,
            kind: EntityKind::Boat {
                wood: wood.into(),
                inventory: Some(Inventory::new(27)),
            },
            age: 0,
            on_ground: false,
            alive: true,
        }
    }

    pub fn new_minecart(id: u32, pos: [f64; 3], vel: [f64; 3], axis: RailAxis, variant: MinecartKind) -> Self {
        Self {
            id,
            pos,
            vel,
            kind: EntityKind::Minecart {
                axis,
                variant,
                inventory: variant.default_inventory(),
                fuse: None,
            },
            age: 0,
            on_ground: false,
            alive: true,
        }
    }

    pub fn new_mob(id: u32, pos: [f64; 3], vel: [f64; 3], mob_type: MobKind) -> Self {
        let mh = mob_type.max_health();
        Self {
            id,
            pos,
            vel,
            kind: EntityKind::Mob {
                mob_type,
                health: mh,
                max_health: mh,
                sheared: false,
                baby: false,
                // For sheep this counts the grass-eating animation, which a new one is not in.
                ai_timer: if mob_type == MobKind::Sheep { 0 } else { 10 },
                fall_distance: 0.0,
                hurt_cooldown: 0,
                on_fire: 0,
            },
            age: 0,
            on_ground: false,
            alive: true,
        }
    }

    pub fn half_width(&self) -> f64 {
        match &self.kind {
            EntityKind::PrimedTnt { .. } | EntityKind::FallingBlock { .. } => 0.49, // Exact vanilla 0.98x0.98x0.98 hitbox!
            EntityKind::Minecart { .. } => 0.49, // 0.98 wide, like in the recordings of carts against a wall.
            EntityKind::Boat { .. } => 0.6875, // Exact vanilla 1.375-wide Boat / Chest Boat!
            EntityKind::EndCrystal { .. } => 1.0, // Exact vanilla 2.0x2.0 End Crystal hitbox!
            EntityKind::ArmorStand => 0.25,
            EntityKind::Item { .. } => 0.125,  // Exact vanilla 0.25-wide Item entity (0.875 Honey/Chest alignment!)
            EntityKind::Projectile { kind: ProjectileKind::LargeFireball, .. } => 0.5, // Vanilla 1.0x1.0 Ghast fireball!
            EntityKind::Projectile { kind: ProjectileKind::ShulkerBullet, .. } => 0.15625, // Vanilla 0.3125x0.3125 ShulkerBullet!
            EntityKind::Mob { mob_type, baby, max_health, .. } => {
                if matches!(mob_type, MobKind::Slime | MobKind::MagmaCube) {
                    // Exact Mojang Slime/MagmaCube bounding box: width = 0.5202 * size (half = 0.2601 * size)!
                    let sz = if *max_health >= 16.0 { 4.0 } else if *max_health >= 4.0 { 2.0 } else { 1.0 };
                    return 0.2601 * sz;
                }
                let base = mob_type.half_width();
                if *baby {
                    if *mob_type == MobKind::Turtle { 0.18 } else { base * mob_type.baby_scale() }
                } else {
                    base
                }
            }
            EntityKind::AreaEffectCloud { radius, .. } => *radius as f64,
            EntityKind::EvokerFangs { .. } => 0.5,
            _ => 0.15,
        }
    }

    /// Wave 19 Gap #10: Dynamic half-width accounting for `EntityMeta` (e.g., Pufferfish 3-stage inflation).
    #[inline]
    pub fn half_width_with_meta(&self, meta: Option<&EntityMeta>) -> f64 {
        if let EntityKind::Mob { mob_type: MobKind::Pufferfish, .. } = &self.kind {
            MobKind::Pufferfish.dynamic_half_width(meta)
        } else {
            self.half_width()
        }
    }

    /// Wave 19 Gap #10: Dynamic height accounting for `EntityMeta` (e.g., Pufferfish 3-stage inflation).
    #[inline]
    pub fn height_with_meta(&self, meta: Option<&EntityMeta>) -> f64 {
        if let EntityKind::Mob { mob_type: MobKind::Pufferfish, .. } = &self.kind {
            MobKind::Pufferfish.dynamic_height(meta)
        } else if let EntityKind::Mob { mob_type: MobKind::Camel, baby, .. } = &self.kind {
            MobKind::Camel.dynamic_height(meta) * if *baby { MobKind::Camel.baby_scale() } else { 1.0 }
        } else {
            self.height()
        }
    }

    pub fn height(&self) -> f64 {
        match &self.kind {
            EntityKind::PrimedTnt { .. } | EntityKind::FallingBlock { .. } => 0.98,
            EntityKind::Minecart { .. } => 0.7,
            EntityKind::Boat { .. } => 0.5625,
            EntityKind::EndCrystal { .. } => 2.0,
            EntityKind::ArmorStand => 1.97,
            EntityKind::Projectile { kind: ProjectileKind::LargeFireball, .. } => 1.0, // Vanilla 1.0x1.0 Ghast fireball!
            EntityKind::Projectile { kind: ProjectileKind::ShulkerBullet, .. } => 0.3125, // Vanilla 0.3125x0.3125 ShulkerBullet!
            EntityKind::Mob { mob_type, baby, max_health, .. } => {
                if matches!(mob_type, MobKind::Slime | MobKind::MagmaCube) {
                    // Exact Mojang Slime/MagmaCube bounding box: height = 0.5202 * size!
                    let sz = if *max_health >= 16.0 { 4.0 } else if *max_health >= 4.0 { 2.0 } else { 1.0 };
                    return 0.5202 * sz;
                }
                let base = mob_type.height();
                if *baby {
                    if *mob_type == MobKind::Turtle { 0.12 } else { base * mob_type.baby_scale() }
                } else {
                    base
                }
            }
            EntityKind::AreaEffectCloud { .. } => 0.5,
            EntityKind::EvokerFangs { .. } => 0.8,
            _ => 0.25,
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
    pub environment: Option<crate::world_logic::WorldEnvironment>,
    pub blocks: BTreeMap<Pos, Block>,
    pub waterlogged: std::collections::BTreeSet<Pos>,
    pub inventories: BTreeMap<Pos, Inventory>,
    pub entities: Vec<Entity>,
    pub entity_meta: BTreeMap<u32, EntityMeta>,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

impl Circuit {
    /// The same circuit with oxidised and waxed copper bulbs as plain ones, or `None` if it has none of them.
    /// Redstone cannot tell them apart; the compilers only know the plain bulb.
    pub fn with_plain_bulbs(&self) -> Option<Self> {
        let is_variant = |b: &Block| matches!(b, Block::Custom { id, .. } if id.ends_with("copper_bulb"));
        if !self.blocks.values().any(is_variant) {
            return None;
        }
        let mut plain = self.clone();
        for b in plain.blocks.values_mut().filter(|b| is_variant(b)) {
            if let Block::Custom { props, .. } = b {
                let on = |key: &str| props.get(key).map(String::as_str) == Some("true");
                *b = Block::CopperBulb { lit: on("lit"), powered: on("powered") };
            }
        }
        Some(plain)
    }

    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: MinecraftVersion::Java1_21_4,
            world_time: 6000, // Noon default
            environment: None,
            blocks: BTreeMap::new(),
            waterlogged: std::collections::BTreeSet::new(),
            inventories: BTreeMap::new(),
            entities: Vec::new(),
            entity_meta: BTreeMap::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
        }
    }

    pub fn set_entity_meta(&mut self, entity_id: u32, meta: EntityMeta) -> &mut Self {
        self.entity_meta.insert(entity_id, meta);
        self
    }

    pub fn waterlog(&mut self, pos: Pos) -> &mut Self {
        self.waterlogged.insert(pos);
        self
    }

    pub fn effective_environment(&self) -> crate::world_logic::WorldEnvironment {
        match &self.environment {
            Some(env) => {
                let mut e = env.clone();
                if self.world_time != 6000 && e.time_of_day == 6000 {
                    e.time_of_day = (self.world_time % 24000) as u32;
                }
                e
            }
            None => crate::world_logic::WorldEnvironment::from_circuit(self),
        }
    }

    pub fn set_environment(&mut self, env: crate::world_logic::WorldEnvironment) {
        self.world_time = (env.time_of_day % 24000) as u64;
        self.environment = Some(env);
    }

    pub fn set_inventory(&mut self, pos: Pos, inv: Inventory) {
        if let Some(blk) = self.blocks.get_mut(&pos) {
            crate::storage::sync_block_from_inventory(blk, &inv);
        }
        self.inventories.insert(pos, inv);
    }

    pub fn with_version(mut self, version: MinecraftVersion) -> Self {
        self.version = version;
        self
    }

    pub fn set(&mut self, pos: Pos, block: Block) {
        if matches!(block, Block::Air) {
            self.blocks.remove(&pos);
            self.waterlogged.remove(&pos);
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

    pub fn add_entity(&mut self, pos: [f64; 3], vel: [f64; 3], kind: EntityKind) -> u32 {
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
        id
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
            .filter(|b| !matches!(b, Block::Air | Block::Solid { .. } | Block::Custom { .. }))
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
        if let Some(env) = &self.environment {
            let mut ne = env.clone();
            if let Some(p) = &mut ne.player_pos {
                p[0] += dx as f64;
                p[1] += dy as f64;
                p[2] += dz as f64;
            }
            if let Some(fy) = &mut ne.light_floor_y {
                *fy += dy;
            }
            out.environment = Some(ne);
        }
        for (&pos, blk) in &self.blocks {
            out.blocks.insert(pos.add(dx, dy, dz), blk.clone());
        }
        for &pos in &self.waterlogged {
            out.waterlogged.insert(pos.add(dx, dy, dz));
        }
        for (&pos, inv) in &self.inventories {
            out.inventories.insert(pos.add(dx, dy, dz), inv.clone());
        }
        for e in &self.entities {
            let mut ne = e.clone();
            ne.pos[0] += dx as f64;
            ne.pos[1] += dy as f64;
            ne.pos[2] += dz as f64;
            out.entities.push(ne);
        }
        // Wave 14 Gap #10: Preserve all EntityMeta and shift stored world Pos fields by (dx, dy, dz)!
        for (&eid, meta) in &self.entity_meta {
            let mut nm = meta.clone();
            if let Some(p) = nm.allay_note_pos {
                nm.allay_note_pos = Some(p.add(dx, dy, dz));
            }
            if let Some(p) = nm.creaking_heart_pos {
                nm.creaking_heart_pos = Some(p.add(dx, dy, dz));
            }
            if let Some(p) = nm.workstation_pos {
                nm.workstation_pos = Some(p.add(dx, dy, dz));
            }
            nm.home_pos = nm.home_pos.map(|p| p.add(dx, dy, dz));
            if let Some(wy) = nm.wind_launch_y {
                nm.wind_launch_y = Some(wy + dy as f64);
            }
            out.entity_meta.insert(eid, nm);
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
