use std::collections::{BTreeMap, VecDeque};

use crate::fast_hash::{
    fast_map, fast_map_with_capacity, fast_set_with_capacity, DenseGrid3D, FastMap, FastSet,
};
use crate::storage::{double_chest_comparator_signal, Inventory};
use crate::types::*;
use crate::versions::{MinecraftVersion, VersionRules};

/// O(1) flat 3D cache of dust pointing masks (0..=15) backed by `DenseGrid3D<u8>` (0xFF = unset)
/// with automatic `FastMap` fallback for unbounded sparse schematics.
#[derive(Debug, Clone)]
pub struct PointingCache {
    pub grid: DenseGrid3D<u8>,
    pub overflow: FastMap<Pos, u8>,
    pub tiny: [(Pos, u8); 4],
    pub tiny_len: u8,
    pub use_tiny: bool,
}

impl Default for PointingCache {
    fn default() -> Self {
        Self {
            grid: DenseGrid3D::empty(),
            overflow: fast_map(),
            tiny: [(Pos::new(0, 0, 0), 0xFF); 4],
            tiny_len: 0,
            use_tiny: false,
        }
    }
}

impl PointingCache {
    #[inline]
    pub fn clear(&mut self) {
        self.tiny_len = 0;
        if !self.use_tiny {
            self.grid.clear_fill(0xFF);
        }
        self.overflow.clear();
    }

    #[inline]
    pub fn init_tiny(&mut self) {
        self.use_tiny = true;
        self.tiny_len = 0;
        self.overflow.clear();
    }

    pub fn init_bounds(&mut self, min: Pos, max: Pos) {
        self.use_tiny = false;
        self.tiny_len = 0;
        self.overflow.clear();
        let sx = (max.x as i64 - min.x as i64 + 1).max(0) as u64;
        let sy = (max.y as i64 - min.y as i64 + 1).max(0) as u64;
        let sz = (max.z as i64 - min.z as i64 + 1).max(0) as u64;
        let vol = sx.saturating_mul(sy).saturating_mul(sz);
        if vol > 0 && vol <= 65_536 {
            self.grid.reset_bounds_fill(min, max, 0xFF);
        } else {
            self.grid = DenseGrid3D::empty();
        }
    }

    #[inline]
    pub fn insert(&mut self, pos: Pos, mask: u8) {
        if self.use_tiny {
            let len = self.tiny_len as usize;
            for i in 0..len {
                if self.tiny[i].0 == pos {
                    self.tiny[i].1 = mask;
                    return;
                }
            }
            if len < 4 {
                self.tiny[len] = (pos, mask);
                self.tiny_len = (len + 1) as u8;
            } else {
                self.overflow.insert(pos, mask);
            }
            return;
        }
        if !self.grid.set_if_in_bounds(pos, mask) {
            self.overflow.insert(pos, mask);
        }
    }

    #[inline(always)]
    pub fn get(&self, pos: &Pos) -> Option<u8> {
        if self.use_tiny {
            let len = self.tiny_len as usize;
            for i in 0..len {
                if self.tiny[i].0 == *pos {
                    return Some(self.tiny[i].1);
                }
            }
            if !self.overflow.is_empty() {
                return self.overflow.get(pos).copied();
            }
            return None;
        }
        if let Some(&v) = self.grid.get(*pos) {
            if v != 0xFF {
                return Some(v);
            }
        }
        if !self.overflow.is_empty() {
            self.overflow.get(pos).copied()
        } else {
            None
        }
    }
}

// ============================================================================
// 8-byte Copy `FastCell` & `FastBlockView` (L1-resident mirror of `blocks`)
// ============================================================================

pub const FC_AIR: u8 = 0;
pub const FC_STATIC: u8 = 1;
pub const FC_DUST: u8 = 2;
pub const FC_LEVER: u8 = 3;
pub const FC_BUTTON: u8 = 4;
pub const FC_RBLOCK: u8 = 5;
pub const FC_REPEATER: u8 = 6;
pub const FC_COMPARATOR: u8 = 7;
pub const FC_TORCH: u8 = 8;
pub const FC_OBSERVER: u8 = 9;
pub const FC_LAMP: u8 = 10;
pub const FC_TARGET: u8 = 11;
pub const FC_BULB: u8 = 12;
pub const FC_PISTON: u8 = 13;
pub const FC_RAIL: u8 = 14;
pub const FC_PLATE: u8 = 15;
pub const FC_TRIPWIRE: u8 = 16;
pub const FC_DAYLIGHT: u8 = 17;
pub const FC_SCULK: u8 = 18;
pub const FC_TNT: u8 = 19;
pub const FC_HOPPER: u8 = 20;
pub const FC_DROPPER: u8 = 21;
pub const FC_DISPENSER: u8 = 22;
pub const FC_LEAVES: u8 = 23;
pub const FC_LOG: u8 = 24;
pub const FC_NOTEBLOCK: u8 = 25;
pub const FC_MOVING_PISTON: u8 = 26;
pub const FC_FALLBACK: u8 = 31;

const FC_BIT_COND: u64 = 1u64 << 24;
const FC_BIT_REACTIVE: u64 = 1u64 << 25;
pub const FC_BIT_COLLIDABLE: u64 = 1u64 << 26;
pub const FC_BIT_FULL_CUBE: u64 = 1u64 << 27;
pub const FC_BIT_SLIME: u64 = 1u64 << 28;
pub const FC_BIT_WATER: u64 = 1u64 << 29;
pub const FC_BIT_LAVA: u64 = 1u64 << 30;
pub const FC_BIT_BUBBLE_UP: u64 = 1u64 << 31;
pub const FC_BIT_BUBBLE_DOWN: u64 = 1u64 << 32;
pub const FC_BIT_SUFFOCATING: u64 = 1u64 << 33;
pub const FC_BIT_HAZARD: u64 = 1u64 << 34;
pub const FC_BIT_STURDY_TOP: u64 = 1u64 << 35;
pub const FC_BIT_PISTON_MOVABLE: u64 = 1u64 << 36;
pub const FC_BIT_PISTON_BREAKS: u64 = 1u64 << 37;
pub const FC_BIT_PISTON_PULLABLE: u64 = 1u64 << 38;
pub const FC_BIT_SLIME_STICKY: u64 = 1u64 << 39;
pub const FC_BIT_HONEY_STICKY: u64 = 1u64 << 40;
pub const FC_BIT_DEPENDENT: u64 = 1u64 << 41;
pub const FC_BIT_SYNC_DIRTY: u64 = 1u64 << 42;
pub const FC_BIT_TIMELINE_DIRTY: u64 = 1u64 << 43;
pub const FC_BIT_ANALOG: u64 = 1u64 << 44;
pub const FC_PRESERVE_META_MASK: u64 = FC_BIT_SYNC_DIRTY | FC_BIT_TIMELINE_DIRTY;
pub const FC_ENV_CHECK_MASK: u64 = FC_BIT_SLIME
    | FC_BIT_WATER
    | FC_BIT_LAVA
    | FC_BIT_BUBBLE_UP
    | FC_BIT_BUBBLE_DOWN
    | FC_BIT_SUFFOCATING
    | FC_BIT_HAZARD;
const FC_BIT_B0: u64 = 1u64 << 14;
const FC_BIT_B1: u64 = 1u64 << 15;

#[inline(always)]
const fn dir_to_u8(d: Dir) -> u8 {
    match d {
        Dir::North => 0,
        Dir::East => 1,
        Dir::South => 2,
        Dir::West => 3,
        Dir::Up => 4,
        Dir::Down => 5,
    }
}

#[inline(always)]
const fn u8_to_dir(v: u8) -> Dir {
    match v {
        0 => Dir::North,
        1 => Dir::East,
        2 => Dir::South,
        3 => Dir::West,
        4 => Dir::Up,
        _ => Dir::Down,
    }
}

#[inline]
pub fn is_reactive_target_block(b: &Block) -> bool {
    match b {
        Block::Tnt
        | Block::Repeater { .. }
        | Block::Comparator { .. }
        | Block::Torch { .. }
        | Block::Lamp { .. }
        | Block::CopperBulb { .. }
        | Block::Piston { .. }
        | Block::Hopper { .. }
        | Block::Dropper { .. }
        | Block::Dispenser { .. }
        | Block::Container {
            kind: ContainerKind::Crafter,
            ..
        }
        | Block::NoteBlock { .. }
        | Block::Door { .. }
        | Block::Trapdoor { .. }
        | Block::FenceGate { .. }
        | Block::Target { .. }
        | Block::Leaves { .. } => true,
        Block::Custom { id, .. } => {
            id.ends_with("_trapdoor")
                || id.ends_with("_door")
                || id.ends_with("_fence_gate")
                || id.ends_with("copper_bulb")
                || id.ends_with("_wall")
                || id.ends_with("_leaves")
                || id == "scaffolding"
                || id == "bell"
                || id == "crafter"
                || id == "tnt"
                || id == "redstone_lamp"
                || id == "note_block"
                || id == "big_dripleaf"
        }
        _ => false,
    }
}

/// Compact 8-byte `Copy` encoding of any `Block` for L1-resident `DenseGrid3D<FastCell>` lookups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FastCell(pub u64);

impl FastCell {
    pub const AIR: Self = Self(0);

    #[inline(always)]
    const fn pack(tag: u8, dir: u8, sig: u8, bools: u64, sub: u8, flags: u64) -> Self {
        Self(
            (tag as u64)
                | ((dir as u64) << 6)
                | ((sig as u64) << 10)
                | bools
                | ((sub as u64) << 18)
                | flags,
        )
    }

    #[inline(always)]
    pub const fn dust(power: u8, dot: bool) -> Self {
        Self::pack(
            FC_DUST,
            0,
            power & 15,
            if dot { FC_BIT_B0 } else { 0 },
            0,
            FC_BIT_PISTON_MOVABLE | FC_BIT_PISTON_BREAKS | FC_BIT_DEPENDENT,
        )
    }

    #[inline]
    pub fn from_block(blk: &Block, rules: VersionRules) -> Self {
        const FULL_SOLID_BASE: u64 = FC_BIT_COLLIDABLE | FC_BIT_FULL_CUBE | FC_BIT_SUFFOCATING | FC_BIT_STURDY_TOP;
        const MOVABLE_PULLABLE: u64 = FC_BIT_PISTON_MOVABLE | FC_BIT_PISTON_PULLABLE;
        const BREAKABLE_DEP: u64 = FC_BIT_PISTON_MOVABLE | FC_BIT_PISTON_BREAKS | FC_BIT_DEPENDENT;
        match blk {
            Block::Air => Self::AIR,
            Block::Solid { material } => {
                let mut f = FC_BIT_COLLIDABLE | FC_BIT_STURDY_TOP;
                if material.is_conductor() {
                    f |= FC_BIT_COND;
                }
                if !material.is_immovable() {
                    f |= MOVABLE_PULLABLE;
                }
                if !matches!(material, Material::SoulSand) {
                    f |= FC_BIT_FULL_CUBE | FC_BIT_SUFFOCATING;
                } else {
                    f |= FC_BIT_HAZARD;
                }
                if matches!(material, Material::MagmaBlock) {
                    f |= FC_BIT_HAZARD;
                }
                let tag = if matches!(material, Material::OakLog) { FC_LOG } else { FC_STATIC };
                Self::pack(tag, 0, 0, 0, 0, f)
            }
            Block::Glass => {
                let f = FC_BIT_COLLIDABLE
                    | FC_BIT_FULL_CUBE
                    | MOVABLE_PULLABLE
                    | if rules.glass_supports_dust { FC_BIT_STURDY_TOP } else { 0 };
                Self::pack(FC_STATIC, 0, 0, 0, 0, f)
            }
            Block::TopSlab => Self::pack(
                FC_STATIC,
                0,
                0,
                0,
                0,
                FC_BIT_COLLIDABLE | FC_BIT_STURDY_TOP | MOVABLE_PULLABLE,
            ),
            Block::Glowstone => Self::pack(
                FC_STATIC,
                0,
                0,
                0,
                0,
                FC_BIT_COLLIDABLE | FC_BIT_FULL_CUBE | FC_BIT_STURDY_TOP | MOVABLE_PULLABLE,
            ),
            Block::Obsidian => Self::pack(FC_STATIC, 0, 0, 0, 0, FC_BIT_COND | FULL_SOLID_BASE),
            Block::GlazedTerracotta => {
                Self::pack(FC_STATIC, 0, 0, 0, 0, FC_BIT_COND | FULL_SOLID_BASE | FC_BIT_PISTON_MOVABLE)
            }
            Block::Slime => Self::pack(
                FC_STATIC,
                0,
                0,
                0,
                0,
                FC_BIT_COND | FC_BIT_COLLIDABLE | FC_BIT_FULL_CUBE | FC_BIT_SLIME | FC_BIT_STURDY_TOP | MOVABLE_PULLABLE | FC_BIT_SLIME_STICKY,
            ),
            Block::Honey => {
                let f = FC_BIT_COLLIDABLE
                    | FC_BIT_HAZARD
                    | MOVABLE_PULLABLE
                    | FC_BIT_HONEY_STICKY
                    | if rules.honey_is_conductor {
                        FC_BIT_COND | FC_BIT_STURDY_TOP
                    } else {
                        0
                    };
                Self::pack(FC_STATIC, 0, 0, 0, 0, f)
            }
            Block::Dust { power, dot } => Self::dust(*power, *dot),
            Block::Lever { attached, powered } => Self::pack(
                FC_LEVER,
                dir_to_u8(*attached),
                0,
                if *powered { FC_BIT_B0 } else { 0 },
                0,
                BREAKABLE_DEP,
            ),
            Block::Button { attached, powered, .. } => Self::pack(
                FC_BUTTON,
                dir_to_u8(*attached),
                0,
                if *powered { FC_BIT_B0 } else { 0 },
                0,
                BREAKABLE_DEP,
            ),
            Block::RedstoneBlock => Self::pack(FC_RBLOCK, 0, 15, 0, 0, FULL_SOLID_BASE | MOVABLE_PULLABLE),
            Block::Repeater {
                facing,
                delay,
                powered,
                locked,
            } => Self::pack(
                FC_REPEATER,
                dir_to_u8(*facing),
                *delay & 7,
                (if *powered { FC_BIT_B0 } else { 0 }) | (if *locked { FC_BIT_B1 } else { 0 }),
                0,
                FC_BIT_REACTIVE | BREAKABLE_DEP,
            ),
            Block::Comparator { facing, mode, output } => Self::pack(
                FC_COMPARATOR,
                dir_to_u8(*facing),
                *output & 15,
                if matches!(mode, ComparatorMode::Subtract) { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_REACTIVE | BREAKABLE_DEP,
            ),
            Block::Torch { attached, lit } => Self::pack(
                FC_TORCH,
                dir_to_u8(*attached),
                0,
                if *lit { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_REACTIVE | BREAKABLE_DEP,
            ),
            Block::Observer { facing, powered } => Self::pack(
                FC_OBSERVER,
                dir_to_u8(*facing),
                0,
                if *powered { FC_BIT_B0 } else { 0 },
                0,
                FULL_SOLID_BASE | MOVABLE_PULLABLE,
            ),
            Block::Lamp { lit } => Self::pack(
                FC_LAMP,
                0,
                0,
                if *lit { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_COND | FC_BIT_REACTIVE | FULL_SOLID_BASE | MOVABLE_PULLABLE,
            ),
            Block::Target { power } => Self::pack(
                FC_TARGET,
                0,
                *power & 15,
                0,
                0,
                FC_BIT_COND | FC_BIT_REACTIVE | FULL_SOLID_BASE | MOVABLE_PULLABLE,
            ),
            Block::CopperBulb { lit, powered } => Self::pack(
                FC_BULB,
                0,
                0,
                (if *lit { FC_BIT_B0 } else { 0 }) | (if *powered { FC_BIT_B1 } else { 0 }),
                0,
                FC_BIT_REACTIVE | FULL_SOLID_BASE | MOVABLE_PULLABLE,
            ),
            Block::Piston {
                sticky,
                facing,
                extended,
            } => {
                let mut f = FC_BIT_REACTIVE | FC_BIT_COLLIDABLE | FC_BIT_FULL_CUBE;
                if !*extended {
                    f |= FC_BIT_STURDY_TOP | MOVABLE_PULLABLE;
                } else if matches!(facing, Dir::Down) || (rules.version.is_bedrock() && !matches!(facing, Dir::Up)) {
                    f |= FC_BIT_STURDY_TOP;
                }
                Self::pack(
                    FC_PISTON,
                    dir_to_u8(*facing),
                    0,
                    (if *sticky { FC_BIT_B0 } else { 0 }) | (if *extended { FC_BIT_B1 } else { 0 }),
                    0,
                    f,
                )
            }
            Block::PistonHead { .. } => Self::pack(FC_STATIC, 0, 0, 0, 0, FC_BIT_COLLIDABLE),
            Block::MovingPiston { .. } => Self::pack(FC_MOVING_PISTON, 0, 0, 0, 0, 0),
            Block::NoteBlock { powered, note } => {
                let f = FC_BIT_COND
                    | FC_BIT_REACTIVE
                    | FULL_SOLID_BASE
                    | if rules.movable_noteblock { MOVABLE_PULLABLE } else { 0 };
                Self::pack(FC_NOTEBLOCK, 0, 0, if *powered { FC_BIT_B0 } else { 0 }, (*note).min(24), f)
            }
            Block::Rail { kind, powered, .. } => {
                let sub = match kind {
                    RailKind::Normal => 0,
                    RailKind::Powered => 1,
                    RailKind::Detector => 2,
                    RailKind::Activator => 3,
                };
                let brk = matches!(
                    rules.version,
                    MinecraftVersion::JavaBeta1_7 | MinecraftVersion::Java1_5 | MinecraftVersion::Java1_8
                );
                let f = FC_BIT_PISTON_MOVABLE
                    | FC_BIT_DEPENDENT
                    | if brk { FC_BIT_PISTON_BREAKS } else { FC_BIT_PISTON_PULLABLE };
                Self::pack(FC_RAIL, 0, 0, if *powered { FC_BIT_B0 } else { 0 }, sub, f)
            }
            Block::PressurePlate { power, .. } => Self::pack(FC_PLATE, 0, *power & 15, 0, 0, BREAKABLE_DEP),
            Block::Tripwire { triggered } => Self::pack(
                FC_TRIPWIRE,
                0,
                0,
                if *triggered { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_PISTON_MOVABLE | FC_BIT_PISTON_BREAKS,
            ),
            Block::DaylightDetector { inverted, power } => Self::pack(
                FC_DAYLIGHT,
                0,
                *power & 15,
                if *inverted { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_COLLIDABLE | if rules.movable_tile_entities { MOVABLE_PULLABLE } else { 0 },
            ),
            Block::SculkSensor {
                calibrated,
                facing,
                power,
                ..
            } => Self::pack(
                FC_SCULK,
                dir_to_u8(*facing),
                *power & 15,
                if *calibrated { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_COLLIDABLE | FC_BIT_ANALOG,
            ),
            Block::Tnt => Self::pack(FC_TNT, 0, 0, 0, 0, FC_BIT_REACTIVE | FULL_SOLID_BASE | MOVABLE_PULLABLE),
            Block::Hopper { facing, locked, .. } => Self::pack(
                FC_HOPPER,
                dir_to_u8(*facing),
                0,
                if *locked { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_REACTIVE
                    | FC_BIT_COLLIDABLE
                    | FC_BIT_STURDY_TOP
                    | FC_BIT_ANALOG
                    | if rules.movable_tile_entities { MOVABLE_PULLABLE } else { 0 },
            ),
            Block::Dropper { facing, triggered, .. } => Self::pack(
                FC_DROPPER,
                dir_to_u8(*facing),
                0,
                if *triggered { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_COND
                    | FC_BIT_REACTIVE
                    | FULL_SOLID_BASE
                    | FC_BIT_ANALOG
                    | if rules.movable_tile_entities { MOVABLE_PULLABLE } else { 0 },
            ),
            Block::Dispenser { facing, triggered, .. } => Self::pack(
                FC_DISPENSER,
                dir_to_u8(*facing),
                0,
                if *triggered { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_COND
                    | FC_BIT_REACTIVE
                    | FULL_SOLID_BASE
                    | FC_BIT_ANALOG
                    | if rules.movable_tile_entities { MOVABLE_PULLABLE } else { 0 },
            ),
            Block::Trapdoor { .. } => {
                let f = FC_BIT_REACTIVE
                    | FC_BIT_COLLIDABLE
                    | FC_BIT_PISTON_MOVABLE
                    | if rules.trapdoor_breaks_when_pushed {
                        FC_BIT_PISTON_BREAKS
                    } else {
                        FC_BIT_PISTON_PULLABLE
                    };
                Self::pack(FC_STATIC, 0, 0, 0, 0, f)
            }
            Block::Door { open, .. } => Self::pack(
                FC_STATIC,
                0,
                0,
                0,
                0,
                FC_BIT_REACTIVE
                    | FC_BIT_PISTON_MOVABLE
                    | FC_BIT_PISTON_BREAKS
                    | if !*open { FC_BIT_COLLIDABLE } else { 0 },
            ),
            Block::FenceGate { open } => Self::pack(
                FC_STATIC,
                0,
                0,
                0,
                0,
                FC_BIT_REACTIVE | MOVABLE_PULLABLE | if !*open { FC_BIT_COLLIDABLE } else { 0 },
            ),
            Block::Fluid { kind, .. } => Self::pack(
                FC_FALLBACK,
                0,
                0,
                0,
                0,
                FC_BIT_PISTON_MOVABLE
                    | FC_BIT_PISTON_BREAKS
                    | match kind {
                        FluidKind::Water => FC_BIT_WATER,
                        FluidKind::Lava => FC_BIT_LAVA | FC_BIT_HAZARD,
                    },
            ),
            Block::BubbleColumn { upward } => Self::pack(
                FC_FALLBACK,
                0,
                0,
                0,
                0,
                FC_BIT_PISTON_MOVABLE
                    | FC_BIT_PISTON_BREAKS
                    | FC_BIT_WATER
                    | if *upward { FC_BIT_BUBBLE_UP } else { FC_BIT_BUBBLE_DOWN },
            ),
            Block::Falling { kind } => {
                let solid_f = !matches!(kind, GravityKind::Anvil | GravityKind::PointedDripstone);
                let f = FC_BIT_COLLIDABLE
                    | FC_BIT_FULL_CUBE
                    | FC_BIT_SUFFOCATING
                    | MOVABLE_PULLABLE
                    | if solid_f { FC_BIT_COND | FC_BIT_STURDY_TOP } else { 0 };
                Self::pack(FC_STATIC, 0, 0, 0, 0, f)
            }
            Block::Container { kind, items, .. } => {
                let mut f = FC_BIT_COLLIDABLE | FC_BIT_STURDY_TOP | FC_BIT_ANALOG;
                if kind.is_conductor() {
                    f |= FC_BIT_COND;
                }
                if matches!(kind, ContainerKind::Crafter) {
                    f |= FC_BIT_REACTIVE;
                }
                if matches!(
                    kind,
                    ContainerKind::Barrel
                        | ContainerKind::Furnace
                        | ContainerKind::Crafter
                        | ContainerKind::ShulkerBox
                        | ContainerKind::Composter
                        | ContainerKind::Cauldron
                        | ContainerKind::Lectern
                        | ContainerKind::Shelf
                ) {
                    f |= FC_BIT_FULL_CUBE;
                    if matches!(kind, ContainerKind::Barrel | ContainerKind::Furnace | ContainerKind::Crafter) {
                        f |= FC_BIT_SUFFOCATING;
                    }
                }
                if matches!(kind, ContainerKind::ShulkerBox) {
                    f |= FC_BIT_PISTON_MOVABLE | FC_BIT_PISTON_BREAKS;
                } else if !kind.is_tile_entity() || rules.movable_tile_entities {
                    f |= MOVABLE_PULLABLE;
                }
                let tag = if matches!(kind, ContainerKind::Lectern) && *items > 0 {
                    FC_FALLBACK
                } else {
                    FC_STATIC
                };
                Self::pack(tag, 0, 0, 0, 0, f)
            }
            Block::Leaves {
                distance,
                persistent,
                ..
            } => Self::pack(
                FC_LEAVES,
                0,
                (*distance).min(7),
                if *persistent { FC_BIT_B0 } else { 0 },
                0,
                FC_BIT_REACTIVE
                    | FC_BIT_COLLIDABLE
                    | FC_BIT_FULL_CUBE
                    | FC_BIT_PISTON_MOVABLE
                    | FC_BIT_PISTON_BREAKS,
            ),
            Block::Custom { id, props, .. } => {
                let mut flags = 0u64;
                if blk.is_conductor_in(rules) {
                    flags |= FC_BIT_COND;
                }
                if is_reactive_target_block(blk) {
                    flags |= FC_BIT_REACTIVE;
                }
                if blk.is_collidable() {
                    flags |= FC_BIT_COLLIDABLE;
                }
                if blk.has_sturdy_top_in(rules) {
                    flags |= FC_BIT_STURDY_TOP;
                }
                if blk.is_piston_movable_in(rules) {
                    flags |= FC_BIT_PISTON_MOVABLE;
                }
                if blk.breaks_when_pushed_in(rules) {
                    flags |= FC_BIT_PISTON_BREAKS;
                }
                if blk.is_pullable_in(rules) {
                    flags |= FC_BIT_PISTON_PULLABLE;
                }
                if id == "slime_block" {
                    flags |= FC_BIT_SLIME_STICKY | FC_BIT_SLIME;
                } else if id == "honey_block" {
                    flags |= FC_BIT_HONEY_STICKY;
                }
                if blk.support_dir().is_some() {
                    flags |= FC_BIT_DEPENDENT;
                }
                // Wave 19 Perf: O(1) first-byte filter covering 100% of `Block::analog_output()` custom IDs!
                let maybe_analog = match id.as_bytes().first().copied().unwrap_or(0) {
                    b'b' => matches!(id.as_str(), "barrel" | "beehive" | "bee_nest" | "blast_furnace" | "brewing_stand")
                        || id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake")
                        || id.ends_with("_shelf"),
                    b'c' => matches!(
                        id.as_str(),
                        "chest"
                            | "copper_chest"
                            | "copper_golem_statue"
                            | "crafter"
                            | "composter"
                            | "cauldron"
                            | "cake"
                            | "candle_cake"
                            | "chiseled_bookshelf"
                            | "creaking_heart"
                            | "calibrated_sculk_sensor"
                            | "command_block"
                            | "chain_command_block"
                    ) || id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake")
                        || id.ends_with("_copper_chest")
                        || id.ends_with("_shelf"),
                    b'd' => matches!(id.as_str(), "dropper" | "dispenser" | "decorated_pot") || id.ends_with("_shelf"),
                    b'e' => id == "end_portal_frame"
                        || id.ends_with("_copper_chest")
                        || id.ends_with("copper_golem_statue"),
                    b'f' => id == "furnace",
                    b'h' => id == "hopper",
                    b'j' => id == "jukebox" || id.ends_with("_shelf"),
                    b'l' => matches!(id.as_str(), "lectern" | "lava_cauldron")
                        || id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake"),
                    b'm' => id.ends_with("_shelf") || id.ends_with("_shulker_box") || id.ends_with("_candle_cake"),
                    b'o' => id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake")
                        || id.ends_with("_copper_chest")
                        || id.ends_with("copper_golem_statue")
                        || id.ends_with("_shelf"),
                    b'p' => matches!(id.as_str(), "potion_cauldron" | "powder_snow_cauldron")
                        || id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake")
                        || id.ends_with("_shelf"),
                    b'r' => matches!(id.as_str(), "respawn_anchor" | "repeating_command_block")
                        || id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake"),
                    b's' => matches!(id.as_str(), "shulker_box" | "smoker" | "shelf" | "sculk_sensor")
                        || id.ends_with("_shelf"),
                    b't' => id == "trapped_chest",
                    b'w' => id == "water_cauldron"
                        || id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake")
                        || id.ends_with("_copper_chest")
                        || id.ends_with("copper_golem_statue")
                        || id.ends_with("_shelf"),
                    _ => id.ends_with("_shulker_box")
                        || id.ends_with("_candle_cake")
                        || id.ends_with("_copper_chest")
                        || id.ends_with("copper_golem_statue")
                        || id.ends_with("_shelf"),
                };
                if maybe_analog {
                    flags |= FC_BIT_ANALOG;
                }
                let is_open_trap = id.ends_with("_trapdoor")
                    && props.get("open").map(String::as_str) == Some("true");
                if is_open_trap {
                    flags |= FC_BIT_COLLIDABLE;
                }
                let is_non_full_custom = is_open_trap
                    || (id == "snow" && props.get("layers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1) < 8)
                    || id.ends_with("_trapdoor")
                    || id.ends_with("_slab")
                    || id.ends_with("_carpet")
                    || id.ends_with("_bed")
                    || id.ends_with("_fence")
                    || id.ends_with("_wall")
                    || id.ends_with("_glass_pane")
                    || matches!(
                        id.as_str(),
                        "honey_block"
                            | "cactus"
                            | "chest"
                            | "trapped_chest"
                            | "ender_chest"
                            | "soul_sand"
                            | "mud"
                            | "glass_pane"
                            | "iron_bars"
                            | "chain"
                            | "sea_pickle"
                            | "farmland"
                            | "dirt_path"
                            | "enchanting_table"
                            | "campfire"
                            | "soul_campfire"
                            | "cake"
                            | "sculk_sensor"
                            | "calibrated_sculk_sensor"
                            | "daylight_detector"
                    );
                if (flags & FC_BIT_COLLIDABLE) != 0 && !is_non_full_custom {
                    flags |= FC_BIT_FULL_CUBE;
                    if (flags & FC_BIT_COND) != 0 {
                        flags |= FC_BIT_SUFFOCATING;
                    }
                }
                if matches!(
                    id.as_str(),
                    "campfire"
                        | "soul_campfire"
                        | "magma_block"
                        | "powder_snow"
                        | "cobweb"
                        | "sweet_berry_bush"
                        | "wither_rose"
                        | "nether_portal"
                        | "cactus"
                        | "vine"
                        | "ladder"
                        | "scaffolding"
                        | "soul_sand"
                        | "honey_block"
                        | "fire"
                        | "soul_fire"
                        | "pointed_dripstone"
                        | "water_cauldron"
                        | "lava_cauldron"
                        | "powder_snow_cauldron"
                ) {
                    flags |= FC_BIT_HAZARD;
                }
                if id.ends_with("_leaves") {
                    let dist = props
                        .get("distance")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(7)
                        .min(7);
                    let pers = props.get("persistent").map(String::as_str) == Some("true");
                    Self::pack(FC_LEAVES, 0, dist, if pers { FC_BIT_B0 } else { 0 }, 0, flags)
                } else if id.ends_with("_log")
                    || id.ends_with("_wood")
                    || id.ends_with("_stem")
                    || id.ends_with("_hyphae")
                {
                    Self::pack(FC_LOG, 0, 0, 0, 0, flags)
                } else if id == "daylight_detector" {
                    let p = props
                        .get("power")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(15);
                    let inv = props.get("inverted").map(String::as_str) == Some("true");
                    Self::pack(FC_DAYLIGHT, 0, p, if inv { FC_BIT_B0 } else { 0 }, 0, flags)
                } else if !matches!(
                    id.as_str(),
                    "lightning_rod" | "trapped_chest" | "tripwire_hook" | "lectern" | "jukebox" | "daylight_detector"
                ) && !id.ends_with("_lightning_rod")
                {
                    Self::pack(FC_STATIC, 0, 0, 0, 0, flags)
                } else {
                    Self::pack(FC_FALLBACK, 0, 0, 0, 0, flags)
                }
            }
        }
    }

    #[inline(always)]
    pub const fn tag(self) -> u8 {
        (self.0 & 0x3F) as u8
    }

    #[inline(always)]
    pub const fn dir(self) -> Dir {
        u8_to_dir(((self.0 >> 6) & 0xF) as u8)
    }

    #[inline(always)]
    pub const fn sig(self) -> u8 {
        ((self.0 >> 10) & 0xF) as u8
    }

    #[inline(always)]
    pub const fn b0(self) -> bool {
        (self.0 & FC_BIT_B0) != 0
    }

    #[inline(always)]
    pub const fn b1(self) -> bool {
        (self.0 & FC_BIT_B1) != 0
    }

    #[inline(always)]
    pub const fn is_collidable(self) -> bool {
        (self.0 & FC_BIT_COLLIDABLE) != 0
    }

    #[inline(always)]
    pub const fn is_full_cube(self) -> bool {
        (self.0 & FC_BIT_FULL_CUBE) != 0
    }

    #[inline(always)]
    pub const fn is_slime(self) -> bool {
        (self.0 & FC_BIT_SLIME) != 0
    }

    #[inline(always)]
    pub const fn is_water(self) -> bool {
        (self.0 & FC_BIT_WATER) != 0
    }

    #[inline(always)]
    pub const fn is_lava(self) -> bool {
        (self.0 & FC_BIT_LAVA) != 0
    }

    #[inline(always)]
    pub const fn is_bubble_up(self) -> bool {
        (self.0 & FC_BIT_BUBBLE_UP) != 0
    }

    #[inline(always)]
    pub const fn is_bubble_down(self) -> bool {
        (self.0 & FC_BIT_BUBBLE_DOWN) != 0
    }

    #[inline(always)]
    pub const fn is_suffocating(self) -> bool {
        (self.0 & FC_BIT_SUFFOCATING) != 0
    }

    #[inline(always)]
    pub const fn is_hazard(self) -> bool {
        (self.0 & FC_BIT_HAZARD) != 0
    }

    #[inline(always)]
    pub const fn has_sturdy_top(self) -> bool {
        (self.0 & FC_BIT_STURDY_TOP) != 0
    }

    #[inline(always)]
    pub const fn sub(self) -> u8 {
        ((self.0 >> 18) & 0x3F) as u8
    }

    #[inline(always)]
    pub const fn is_air(self) -> bool {
        self.tag() == FC_AIR
    }

    #[inline(always)]
    pub const fn is_conductor(self) -> bool {
        (self.0 & FC_BIT_COND) != 0
    }

    #[inline(always)]
    pub const fn has_analog(self) -> bool {
        (self.0 & FC_BIT_ANALOG) != 0
    }

    #[inline(always)]
    pub const fn is_reactive(self) -> bool {
        (self.0 & FC_BIT_REACTIVE) != 0
    }

    #[inline(always)]
    pub const fn is_qc_block(self) -> bool {
        matches!(self.tag(), FC_PISTON | FC_DROPPER | FC_DISPENSER)
    }

    #[inline(always)]
    pub const fn is_piston_movable(self) -> bool {
        self.is_air() || (self.0 & FC_BIT_PISTON_MOVABLE) != 0
    }

    #[inline(always)]
    pub const fn breaks_when_pushed(self) -> bool {
        (self.0 & FC_BIT_PISTON_BREAKS) != 0
    }

    #[inline(always)]
    pub const fn is_pullable(self) -> bool {
        (self.0 & FC_BIT_PISTON_PULLABLE) != 0
    }

    #[inline(always)]
    pub const fn is_slime_sticky(self) -> bool {
        (self.0 & FC_BIT_SLIME_STICKY) != 0
    }

    #[inline(always)]
    pub const fn is_honey_sticky(self) -> bool {
        (self.0 & FC_BIT_HONEY_STICKY) != 0
    }

    #[inline(always)]
    pub const fn is_sticky_block(self) -> bool {
        (self.0 & (FC_BIT_SLIME_STICKY | FC_BIT_HONEY_STICKY)) != 0
    }

    #[inline(always)]
    pub const fn sticks_to(self, other: FastCell) -> bool {
        if self.is_slime_sticky() {
            !other.is_honey_sticky() && other.is_pullable()
        } else if self.is_honey_sticky() {
            !other.is_slime_sticky() && other.is_pullable()
        } else {
            false
        }
    }

    #[inline(always)]
    pub const fn is_dependent(self) -> bool {
        (self.0 & FC_BIT_DEPENDENT) != 0
    }

    #[inline(always)]
    pub const fn with_b0(self, v: bool) -> Self {
        Self(if v { self.0 | FC_BIT_B0 } else { self.0 & !FC_BIT_B0 })
    }

    #[inline(always)]
    pub const fn with_b1(self, v: bool) -> Self {
        Self(if v { self.0 | FC_BIT_B1 } else { self.0 & !FC_BIT_B1 })
    }

    #[inline(always)]
    pub const fn with_sig(self, s: u8) -> Self {
        Self((self.0 & !(0xFu64 << 10)) | (((s & 15) as u64) << 10))
    }

    #[inline(always)]
    pub const fn is_sync_dirty(self) -> bool {
        (self.0 & FC_BIT_SYNC_DIRTY) != 0
    }

    #[inline(always)]
    pub const fn with_sync_dirty(self, v: bool) -> Self {
        Self(if v { self.0 | FC_BIT_SYNC_DIRTY } else { self.0 & !FC_BIT_SYNC_DIRTY })
    }

    #[inline(always)]
    pub const fn is_timeline_dirty(self) -> bool {
        (self.0 & FC_BIT_TIMELINE_DIRTY) != 0
    }

    #[inline(always)]
    pub const fn with_timeline_dirty(self, v: bool) -> Self {
        Self(if v { self.0 | FC_BIT_TIMELINE_DIRTY } else { self.0 & !FC_BIT_TIMELINE_DIRTY })
    }

    #[inline(always)]
    pub const fn preserving_meta_from(self, prev: Self) -> Self {
        Self((self.0 & !FC_PRESERVE_META_MASK) | (prev.0 & FC_PRESERVE_META_MASK))
    }

    /// True if this block can EVER act as a strong redstone emitter into an adjacent conductor
    /// (used for Wave 14 P0a distance-2 `dust_adj` bit-0x02 filtering: logs/leaves/air/pistons/slime are all `false`!).
    #[inline(always)]
    pub const fn is_potential_strong_emitter_any(self) -> bool {
        matches!(
            self.tag(),
            FC_REPEATER
                | FC_COMPARATOR
                | FC_OBSERVER
                | FC_TORCH
                | FC_LEVER
                | FC_BUTTON
                | FC_PLATE
                | FC_RAIL
                | FC_FALLBACK
        )
    }

    /// Exact dust-topology signature for Wave 14 P0a: changes ONLY when a block mutation can alter
    /// dust connectivity, climbing, pointing mask, or external emitter graph (ignores `Lamp.lit`,
    /// `Leaves.distance`, `Dispenser.triggered`, `NoteBlock.powered`, `Dust.power`, `Torch.lit`, etc.!).
    #[inline(always)]
    pub const fn dust_topo_sig(self) -> u32 {
        let tag = self.tag();
        if tag == FC_FALLBACK {
            return u32::MAX;
        }
        let cond = self.is_conductor() as u32;
        let sturdy = self.has_sturdy_top() as u32;
        let extra = match tag {
            FC_REPEATER | FC_COMPARATOR | FC_OBSERVER | FC_PISTON => self.dir() as u32,
            FC_SCULK => (self.dir() as u32) | ((self.b0() as u32) << 3),
            FC_DUST => self.b0() as u32, // dot mode
            FC_RAIL => (self.sub() == 2) as u32, // detector rail
            _ => 0,
        };
        (tag as u32) | (cond << 6) | (sturdy << 7) | (extra << 8)
    }

    #[inline(always)]
    pub fn connects_to_dust_fast(self, dir_from_dust: Dir, rules: VersionRules) -> Option<bool> {
        match self.tag() {
            FC_AIR | FC_STATIC | FC_LAMP | FC_BULB | FC_TNT | FC_HOPPER | FC_DROPPER | FC_DISPENSER
            | FC_LEAVES | FC_LOG | FC_NOTEBLOCK => Some(false),
            FC_DUST | FC_TORCH | FC_RBLOCK | FC_COMPARATOR | FC_LEVER | FC_BUTTON | FC_TARGET
            | FC_DAYLIGHT | FC_PLATE | FC_TRIPWIRE => Some(true),
            FC_RAIL => Some(self.sub() == 2),
            FC_REPEATER => {
                let f = self.dir();
                Some(dir_from_dust == f || dir_from_dust == f.opposite())
            }
            FC_OBSERVER => Some(dir_from_dust == self.dir()),
            // Wave 19 Bug #2: Match `block_connects_to_dust_v` — both Sculk & Calibrated Sculk connect dust on all 4 horizontal sides!
            FC_SCULK => Some(true),
            FC_PISTON => Some(rules.dust_redirects_into_pistons),
            _ => None,
        }
    }
}

/// Zero-hash L1-resident view of `blocks` backed by `DenseGrid3D<FastCell>` with transparent `BTreeMap` fallback.
#[derive(Clone, Copy)]
pub struct FastBlockView<'a> {
    pub grid: &'a DenseGrid3D<FastCell>,
    pub blocks: &'a BTreeMap<Pos, Block>,
    pub grid_valid: bool,
    pub has_dust: bool,
    pub rules: VersionRules,
}

impl<'a> FastBlockView<'a> {
    #[inline(always)]
    pub fn new(
        grid: &'a DenseGrid3D<FastCell>,
        blocks: &'a BTreeMap<Pos, Block>,
        grid_valid: bool,
        rules: VersionRules,
    ) -> Self {
        Self {
            grid,
            blocks,
            grid_valid,
            has_dust: true,
            rules,
        }
    }

    #[inline(always)]
    pub fn new_with_dust(
        grid: &'a DenseGrid3D<FastCell>,
        blocks: &'a BTreeMap<Pos, Block>,
        grid_valid: bool,
        has_dust: bool,
        rules: VersionRules,
    ) -> Self {
        Self {
            grid,
            blocks,
            grid_valid,
            has_dust,
            rules,
        }
    }

    #[inline(always)]
    pub fn cell(&self, pos: Pos) -> FastCell {
        if self.grid_valid {
            self.grid.get(pos).copied().unwrap_or(FastCell::AIR)
        } else {
            FastCell::from_block(get_block(self.blocks, pos), self.rules)
        }
    }
}

/// Compact CSR cached redstone dust topology graph (rebuilt ONLY on block placement/break/piston move!).
/// Pre-indexes direction-filtered external emitters partitioned by weakly-connected dust component so
/// `recompute_dirty()` only updates the 1-2 components actually touched by `newly_changed` (O(component)
/// instead of O(whole circuit), and O(1) instant return on pass 1 / non-emitter updates!).
#[derive(Debug, Clone, Default)]
pub struct DustGraph {
    pub positions: Vec<Pos>,
    pub adj_offsets: Vec<u32>,
    pub adj_targets: Vec<u32>,
    pub ext_dust_indices: Vec<u32>,
    /// Pre-indexed direction-filtered emitter queries `(dust_idx, emitter_pos, dir_arg, is_direct)`.
    pub ext_sources: Vec<(u32, Pos, Dir, bool)>,
    /// Weakly-connected dust component CSR (`comp_id` per dust node, dust nodes & emitters per component).
    pub num_comps: usize,
    pub comp_dust_offsets: Vec<u32>,
    pub comp_dust_nodes: Vec<u32>,
    pub comp_ext_offsets: Vec<u32>,
    pub comp_ext_sources: Vec<(u32, Pos, Dir, bool)>,
    /// Reverse index: `emitter_pos -> (start, len)` into `emitter_comp_ids` (O(1) flat grid + map fallback).
    pub emitter_comp_grid: DenseGrid3D<(u32, u32)>,
    pub emitter_comp_ranges: FastMap<Pos, (u32, u32)>,
    pub emitter_comp_ids: Vec<u32>,
    pub pointing_masks: PointingCache,
    /// Full 8-bit dust connection shape (`pointing_mask | (climb_mask << 4)`) for shape-only Observer detection.
    pub prev_dust_shapes: FastMap<Pos, u8>,
    pub last_shape_changed: Vec<Pos>,
    /// Java 1.21.2+ `experimental_wire_order` arrival orientation per dust node (`0=N,1=E,2=S,3=W,0xFF=none`).
    pub dust_orient: Vec<u8>,
    pub pos_to_idx: FastMap<Pos, u32>,
    pub prev_powers: Vec<u8>,
    pub powers: Vec<u8>,
    pub buckets: [Vec<u32>; 16],
    /// Padded ±2 bounding box + exact 33-cell neighborhood mask around all dust nodes for O(1) surgical `dust_graph_dirty` checks.
    pub min_pad: Pos,
    pub max_pad: Pos,
    pub has_bounds: bool,
    pub dust_adj: DenseGrid3D<u8>,
    touched_comp_stamp: Vec<u32>,
    touched_comp_list: Vec<u32>,
    touched_stamp_cur: u32,
    /// Reusable scratch buffers for zero-allocation steady-state `DustGraph::rebuild()`.
    tmp_fwd_edges: Vec<(u32, u32)>,
    tmp_undir_edges: Vec<(u32, u32)>,
    tmp_counts: Vec<u32>,
    tmp_cursors: Vec<u32>,
    tmp_undir_offsets: Vec<u32>,
    tmp_undir_targets: Vec<u32>,
    tmp_node_comp: Vec<u32>,
    tmp_stack: Vec<u32>,
    tmp_em_pairs: Vec<(Pos, u32)>,
    tmp_new_shapes: FastMap<Pos, u8>,
}

#[inline]
fn is_potential_dust_direct_source_dir(b: &Block, dir_from_dust: Dir) -> bool {
    match b {
        Block::RedstoneBlock
        | Block::Torch { .. }
        | Block::Lever { .. }
        | Block::Button { .. }
        | Block::PressurePlate { .. }
        | Block::DaylightDetector { .. }
        | Block::Target { .. } => true,
        Block::SculkSensor { calibrated, facing, .. } => {
            !(*calibrated && facing.opposite() == dir_from_dust.opposite())
        }
        Block::Repeater { facing, .. } | Block::Comparator { facing, .. } => {
            *facing == dir_from_dust.opposite()
        }
        Block::Observer { facing, .. } => facing.opposite() == dir_from_dust.opposite(),
        Block::Rail { kind: RailKind::Detector, .. } => true,
        Block::Container { kind: ContainerKind::Lectern, .. } => true,
        Block::Custom { id, .. } => matches!(
            id.as_str(),
            "lightning_rod" | "trapped_chest" | "tripwire_hook" | "lectern" | "jukebox" | "daylight_detector"
        ) || id.ends_with("_lightning_rod"),
        _ => false,
    }
}

#[inline]
fn is_potential_strong_emitter_toward(b: &Block, toward: Dir) -> bool {
    match b {
        Block::Repeater { facing, .. } | Block::Comparator { facing, .. } => *facing == toward,
        Block::Observer { facing, .. } => facing.opposite() == toward,
        Block::Torch { .. } => toward == Dir::Up,
        Block::Lever { attached, .. } | Block::Button { attached, .. } => *attached == toward,
        Block::PressurePlate { .. } => toward == Dir::Down,
        Block::Rail { kind: RailKind::Detector, .. } => toward == Dir::Down,
        Block::Container { kind: ContainerKind::Lectern, .. } => toward == Dir::Down,
        Block::Custom { id, .. } => matches!(
            id.as_str(),
            "lightning_rod" | "trapped_chest" | "tripwire_hook" | "lectern"
        ) || id.ends_with("_lightning_rod"),
        _ => false,
    }
}

/// True when a Jukebox holds a record AND is actively playing (`playing != "false"`).
/// Backward compatible with tests/circuits that set `has_record="true"` without an explicit `playing` key.
#[inline]
pub fn jukebox_is_playing(props: &BTreeMap<String, String>) -> bool {
    if props.get("has_record").map(String::as_str) != Some("true") {
        return false;
    }
    props.get("playing").map(String::as_str) != Some("false")
}

impl DustGraph {
    /// Reset all transient and topological state while preserving allocated heap buffers for `SIM_BUF_POOL`.
    pub fn clear_retaining_capacity(&mut self) {
        self.positions.clear();
        self.adj_offsets.clear();
        self.adj_targets.clear();
        self.ext_dust_indices.clear();
        self.ext_sources.clear();
        self.num_comps = 0;
        self.comp_dust_offsets.clear();
        self.comp_dust_nodes.clear();
        self.comp_ext_offsets.clear();
        self.comp_ext_sources.clear();
        self.emitter_comp_ranges.clear();
        self.emitter_comp_ids.clear();
        self.pointing_masks.clear();
        self.prev_dust_shapes.clear();
        self.last_shape_changed.clear();
        self.dust_orient.clear();
        self.pos_to_idx.clear();
        self.prev_powers.clear();
        self.powers.clear();
        for b in &mut self.buckets {
            b.clear();
        }
        self.has_bounds = false;
        self.touched_comp_stamp.clear();
        self.touched_comp_list.clear();
        self.touched_stamp_cur = 0;
        self.tmp_fwd_edges.clear();
        self.tmp_undir_edges.clear();
        self.tmp_counts.clear();
        self.tmp_cursors.clear();
        self.tmp_undir_offsets.clear();
        self.tmp_undir_targets.clear();
        self.tmp_node_comp.clear();
        self.tmp_stack.clear();
        self.tmp_em_pairs.clear();
        self.tmp_new_shapes.clear();
    }

    #[inline]
    pub fn reset_powers(&mut self) {
        self.prev_powers.fill(0);
    }

    /// Returns 2-bit dust adjacency mask:
    /// - bit `0x01`: inside 3×3×3 cube of any dust cell (checks `dust_topo_sig`)
    /// - bit `0x02`: strictly at axial distance 2 from any dust cell (checks strong-emitter capability only)
    #[inline(always)]
    pub fn dust_adj_mask(&self, p: Pos) -> u8 {
        if !self.has_bounds
            || p.x < self.min_pad.x
            || p.x > self.max_pad.x
            || p.y < self.min_pad.y
            || p.y > self.max_pad.y
            || p.z < self.min_pad.z
            || p.z > self.max_pad.z
        {
            return 0;
        }
        // Wave 18 P1.4: For tiny dust graphs (<= 4 dust), check positions directly in L1 registers (0 DenseGrid3D traffic)!
        if self.positions.len() <= 4 {
            let mut m = 0u8;
            for &dp in &self.positions {
                let dx = (p.x - dp.x).abs();
                let dy = (p.y - dp.y).abs();
                let dz = (p.z - dp.z).abs();
                if dx <= 1 && dy <= 1 && dz <= 1 {
                    m |= 0x01;
                } else if (dx == 2 && dy == 0 && dz == 0)
                    || (dy == 2 && dx == 0 && dz == 0)
                    || (dz == 2 && dx == 0 && dy == 0)
                {
                    m |= 0x02;
                }
            }
            return m;
        }
        if !self.dust_adj.is_empty() {
            self.dust_adj.get(p).copied().unwrap_or(0)
        } else {
            0x03
        }
    }

    #[inline(always)]
    pub fn pos_near_dust(&self, p: Pos) -> bool {
        self.dust_adj_mask(p) != 0
    }

    #[inline]
    pub fn rebuild(&mut self, blocks: &BTreeMap<Pos, Block>, rules: VersionRules) {
        self.rebuild_with_fast_opts(blocks, None, rules, true);
    }

    #[inline]
    pub fn rebuild_with_fast(
        &mut self,
        blocks: &BTreeMap<Pos, Block>,
        fast_grid: Option<&DenseGrid3D<FastCell>>,
        rules: VersionRules,
    ) {
        self.rebuild_with_fast_opts(blocks, fast_grid, rules, true);
    }

    pub fn rebuild_with_fast_opts(
        &mut self,
        blocks: &BTreeMap<Pos, Block>,
        fast_grid: Option<&DenseGrid3D<FastCell>>,
        rules: VersionRules,
        positions_dirty: bool,
    ) {
        self.adj_offsets.clear();
        self.adj_targets.clear();
        self.ext_dust_indices.clear();
        self.ext_sources.clear();
        self.num_comps = 0;
        self.comp_dust_offsets.clear();
        self.comp_dust_nodes.clear();
        self.comp_ext_offsets.clear();
        self.comp_ext_sources.clear();
        self.emitter_comp_ranges.clear();
        self.emitter_comp_ids.clear();
        self.last_shape_changed.clear();

        let reuse_positions = !positions_dirty && fast_grid.is_some() && !self.positions.is_empty();
        if reuse_positions {
            let fg = fast_grid.unwrap();
            let n = self.positions.len();
            self.prev_powers.resize(n, 0);
            for (i, &p) in self.positions.iter().enumerate() {
                self.prev_powers[i] = fg.get(p).map_or(0, |c| c.sig());
            }
            self.powers.resize(n, 0);
            self.dust_orient.resize(n, 0xFF);
        } else {
            self.positions.clear();
            self.pos_to_idx.clear();
            self.prev_powers.clear();
            let mut min_p = Pos::new(i32::MAX, i32::MAX, i32::MAX);
            let mut max_p = Pos::new(i32::MIN, i32::MIN, i32::MIN);
            for (&p, b) in blocks {
                if let Block::Dust { power, .. } = b {
                    self.positions.push(p);
                    self.prev_powers.push(*power);
                    min_p.x = min_p.x.min(p.x);
                    min_p.y = min_p.y.min(p.y);
                    min_p.z = min_p.z.min(p.z);
                    max_p.x = max_p.x.max(p.x);
                    max_p.y = max_p.y.max(p.y);
                    max_p.z = max_p.z.max(p.z);
                }
            }
            let n = self.positions.len();
            self.powers.resize(n, 0);
            self.dust_orient.resize(n, 0xFF);
            if n == 0 {
                self.adj_offsets.push(0);
                self.prev_dust_shapes.clear();
                self.pointing_masks.clear();
                self.emitter_comp_grid.clear_fill((0, 0));
                self.has_bounds = false;
                self.dust_adj.clear_fill(0u8);
                return;
            }
            self.min_pad = min_p.add(-2, -2, -2);
            self.max_pad = max_p.add(2, 2, 2);
            self.has_bounds = true;
            if n <= 4 {
                // Wave 18 P1.4: Tiny-dust fast path skips DenseGrid3D allocations/memsets completely!
                self.dust_adj = DenseGrid3D::empty();
                self.pointing_masks.init_tiny();
            } else {
                let pad_vol = ((self.max_pad.x as i64 - self.min_pad.x as i64 + 1).max(0) as u64)
                    .saturating_mul((self.max_pad.y as i64 - self.min_pad.y as i64 + 1).max(0) as u64)
                    .saturating_mul((self.max_pad.z as i64 - self.min_pad.z as i64 + 1).max(0) as u64);
                if pad_vol > 0 && pad_vol <= 65_536 {
                    self.dust_adj.reset_bounds_fill(self.min_pad, self.max_pad, 0u8);
                    for &dp in &self.positions {
                        for dy in -1..=1i32 {
                            for dz in -1..=1i32 {
                                for dx in -1..=1i32 {
                                    let p3 = dp.add(dx, dy, dz);
                                    let prev = self.dust_adj.get(p3).copied().unwrap_or(0);
                                    self.dust_adj.set_if_in_bounds(p3, prev | 0x01);
                                }
                            }
                        }
                        // Strictly axial distance-2 cells (can only affect dust via strong emission into an adjacent conductor!)
                        for &(dx, dy, dz) in &[
                            (2, 0, 0), (-2, 0, 0), (0, 2, 0), (0, -2, 0), (0, 0, 2), (0, 0, -2),
                        ] {
                            let p2 = dp.add(dx, dy, dz);
                            let prev = self.dust_adj.get(p2).copied().unwrap_or(0);
                            self.dust_adj.set_if_in_bounds(p2, prev | 0x02);
                        }
                    }
                } else {
                    self.dust_adj = DenseGrid3D::empty();
                }
                self.pointing_masks.init_bounds(min_p, max_p);
            }
            self.pos_to_idx.reserve(n);
            for (i, &p) in self.positions.iter().enumerate() {
                self.pos_to_idx.insert(p, i as u32);
            }
        }
        let n = self.positions.len();
        let had_prev_shapes = !self.prev_dust_shapes.is_empty();
        self.tmp_new_shapes.clear();
        if self.tmp_new_shapes.capacity() < n {
            self.tmp_new_shapes.reserve(n - self.tmp_new_shapes.capacity());
        }
        self.tmp_fwd_edges.clear();
        self.tmp_undir_edges.clear();
        self.tmp_counts.clear();
        self.tmp_counts.resize(n, 0);
        let mut buf = [Pos::new(0, 0, 0); 12];
        #[inline(always)]
        fn cell_potential_direct(c: FastCell, dir_from_dust: Dir) -> Option<bool> {
            match c.tag() {
                FC_AIR | FC_STATIC | FC_DUST | FC_LAMP | FC_BULB | FC_PISTON | FC_TRIPWIRE | FC_TNT
                | FC_HOPPER | FC_DROPPER | FC_DISPENSER | FC_LEAVES | FC_LOG | FC_NOTEBLOCK => Some(false),
                FC_RBLOCK | FC_TORCH | FC_LEVER | FC_BUTTON | FC_PLATE | FC_DAYLIGHT | FC_TARGET => Some(true),
                FC_SCULK => Some(!(c.b0() && c.dir().opposite() == dir_from_dust.opposite())),
                FC_REPEATER | FC_COMPARATOR => Some(c.dir() == dir_from_dust.opposite()),
                FC_OBSERVER => Some(c.dir().opposite() == dir_from_dust.opposite()),
                FC_RAIL => Some(c.sub() == 2),
                _ => None,
            }
        }
        #[inline(always)]
        fn cell_potential_strong(c: FastCell, toward: Dir) -> Option<bool> {
            match c.tag() {
                FC_AIR | FC_STATIC | FC_DUST | FC_RBLOCK | FC_LAMP | FC_TARGET | FC_BULB | FC_PISTON
                | FC_TRIPWIRE | FC_DAYLIGHT | FC_SCULK | FC_TNT | FC_HOPPER | FC_DROPPER | FC_DISPENSER
                | FC_LEAVES | FC_LOG | FC_NOTEBLOCK => Some(false),
                FC_REPEATER | FC_COMPARATOR => Some(c.dir() == toward),
                FC_OBSERVER => Some(c.dir().opposite() == toward),
                FC_TORCH => Some(toward == Dir::Up),
                FC_LEVER | FC_BUTTON => Some(c.dir() == toward),
                FC_PLATE => Some(toward == Dir::Down),
                FC_RAIL => Some(c.sub() == 2 && toward == Dir::Down),
                _ => None,
            }
        }
        let java_down_dust = rules.transparent_blocks_downward_dust && !rules.copper_bulb_cuts_wire;
        for (dst_idx, &dst) in self.positions.iter().enumerate() {
            let (cnt, pmask, above_cuts) = if let (Some(fg), true) = (fast_grid, java_down_dust) {
                let self_c = fg.get(dst).copied().unwrap_or(FastCell::AIR);
                let dot = self_c.tag() == FC_DUST && self_c.b0() && rules.dust_dot_toggle;
                let up_c = fg.get(dst.offset(Dir::Up)).copied().unwrap_or(FastCell::AIR);
                let ac = if up_c.tag() == FC_FALLBACK {
                    get_block(blocks, dst.offset(Dir::Up)).cuts_dust_in(rules)
                } else {
                    up_c.is_conductor()
                };
                let mut s_len = 0usize;
                let mut pm = 0u8;
                for d in Dir::HORIZONTAL {
                    let side = dst.offset(d);
                    let sc = fg.get(side).copied().unwrap_or(FastCell::AIR);
                    let side_cuts = if sc.tag() == FC_FALLBACK {
                        get_block(blocks, side).cuts_dust_in(rules)
                    } else {
                        sc.is_conductor()
                    };
                    if sc.tag() == FC_DUST {
                        buf[s_len] = side;
                        s_len += 1;
                    }
                    let up_p = side.offset(Dir::Up);
                    let up_is_dust = !ac && fg.get(up_p).map_or(false, |c| c.tag() == FC_DUST);
                    if side_cuts && up_is_dust {
                        buf[s_len] = up_p;
                        s_len += 1;
                    }
                    let down_p = side.offset(Dir::Down);
                    let down_is_dust = !side_cuts && fg.get(down_p).map_or(false, |c| c.tag() == FC_DUST);
                    if down_is_dust {
                        buf[s_len] = down_p;
                        s_len += 1;
                    }
                    let can_climb_up = if rules.dust_climb_transparent_bends {
                        if sc.tag() == FC_FALLBACK {
                            get_block(blocks, side).has_sturdy_top_in(rules)
                        } else {
                            sc.has_sturdy_top()
                        }
                    } else {
                        side_cuts
                    };
                    let conn = if up_is_dust && can_climb_up {
                        true
                    } else if sc.connects_to_dust_fast(d, rules).unwrap_or_else(|| block_connects_to_dust_v(get_block(blocks, side), d, rules)) {
                        true
                    } else {
                        down_is_dust
                    };
                    if conn {
                        pm |= dir_bit(d);
                    }
                }
                let final_pm = if pm == 0 {
                    if dot { 0 } else { 0b1111 }
                } else if pm.count_ones() == 1 {
                    let opp = match pm {
                        1 => 4,
                        2 => 8,
                        4 => 1,
                        8 => 2,
                        _ => 0,
                    };
                    pm | opp
                } else {
                    pm
                };
                (s_len, final_pm, ac)
            } else {
                let c = dust_signal_sources_buf_v(blocks, dst, rules, &mut buf);
                let pm = dust_pointing_mask_v(blocks, dst, rules);
                let ac = get_block(blocks, dst.offset(Dir::Up)).cuts_dust_in(rules);
                (c, pm, ac)
            };
            for &src in &buf[..cnt] {
                if let Some(&src_idx) = self.pos_to_idx.get(&src) {
                    self.tmp_fwd_edges.push((src_idx, dst_idx as u32));
                    self.tmp_counts[src_idx as usize] += 1;
                    self.tmp_undir_edges.push((src_idx, dst_idx as u32));
                    self.tmp_undir_edges.push((dst_idx as u32, src_idx));
                }
            }
            self.pointing_masks.insert(dst, pmask);
            // Compute exact 8-bit shape (horizontal pointing + climb-up bitmask) for shape-only Observer detection!
            let mut climb_mask = 0u8;
            if !above_cuts {
                for d in Dir::HORIZONTAL {
                    let up_p = dst.offset(d).offset(Dir::Up);
                    let is_dust = if let Some(fg) = fast_grid {
                        fg.get(up_p).map_or(false, |c| c.tag() == FC_DUST)
                    } else {
                        matches!(get_block(blocks, up_p), Block::Dust { .. })
                    };
                    if is_dust {
                        climb_mask |= dir_bit(d);
                    }
                }
            }
            let full_shape = (pmask & 0x0F) | (climb_mask << 4);
            if had_prev_shapes {
                if let Some(&old_shape) = self.prev_dust_shapes.get(&dst) {
                    if old_shape != full_shape {
                        self.last_shape_changed.push(dst);
                    }
                }
            }
            self.tmp_new_shapes.insert(dst, full_shape);
            // Pre-index exact direction-filtered external emitter positions feeding dust cell `dst_idx`!
            let mut has_ext = false;
            for d in Dir::ALL {
                let npos = dst.offset(d);
                let (is_direct, is_cond) = if let Some(fg) = fast_grid {
                    let nc = fg.get(npos).copied().unwrap_or(FastCell::AIR);
                    let dir_ok = cell_potential_direct(nc, d)
                        .unwrap_or_else(|| is_potential_dust_direct_source_dir(get_block(blocks, npos), d));
                    (dir_ok, nc.is_conductor())
                } else {
                    let nblk = get_block(blocks, npos);
                    (is_potential_dust_direct_source_dir(nblk, d), nblk.is_conductor_in(rules))
                };
                if is_direct {
                    self.ext_sources.push((dst_idx as u32, npos, d, true));
                    has_ext = true;
                }
                if is_cond {
                    for d2 in Dir::ALL {
                        let cpos = npos.offset(d2);
                        let toward = d2.opposite();
                        let strong_ok = if let Some(fg) = fast_grid {
                            let cc = fg.get(cpos).copied().unwrap_or(FastCell::AIR);
                            cell_potential_strong(cc, toward)
                                .unwrap_or_else(|| is_potential_strong_emitter_toward(get_block(blocks, cpos), toward))
                        } else {
                            is_potential_strong_emitter_toward(get_block(blocks, cpos), toward)
                        };
                        if strong_ok {
                            self.ext_sources.push((dst_idx as u32, cpos, toward, false));
                            has_ext = true;
                        }
                    }
                }
            }
            if has_ext {
                self.ext_dust_indices.push(dst_idx as u32);
            }
        }
        // Flat CSR build for directed `adj_offsets`/`adj_targets` (zero Vec<Vec> allocs!)
        self.adj_offsets.reserve(n + 1);
        self.tmp_cursors.clear();
        self.tmp_cursors.reserve(n);
        let mut offset = 0u32;
        for &c in &self.tmp_counts {
            self.adj_offsets.push(offset);
            self.tmp_cursors.push(offset);
            offset += c;
        }
        self.adj_offsets.push(offset);
        self.adj_targets.resize(offset as usize, 0);
        for &(src_idx, dst_idx) in &self.tmp_fwd_edges {
            let slot = self.tmp_cursors[src_idx as usize] as usize;
            self.adj_targets[slot] = dst_idx;
            self.tmp_cursors[src_idx as usize] = (slot + 1) as u32;
        }

        // Flat CSR build for undirected edges (weakly-connected components)
        self.tmp_counts.fill(0);
        for &(u, _) in &self.tmp_undir_edges {
            self.tmp_counts[u as usize] += 1;
        }
        self.tmp_undir_offsets.clear();
        self.tmp_undir_offsets.reserve(n + 1);
        self.tmp_cursors.clear();
        let mut uoff = 0u32;
        for &c in &self.tmp_counts {
            self.tmp_undir_offsets.push(uoff);
            self.tmp_cursors.push(uoff);
            uoff += c;
        }
        self.tmp_undir_offsets.push(uoff);
        self.tmp_undir_targets.resize(uoff as usize, 0);
        for &(u, v) in &self.tmp_undir_edges {
            let slot = self.tmp_cursors[u as usize] as usize;
            self.tmp_undir_targets[slot] = v;
            self.tmp_cursors[u as usize] = (slot + 1) as u32;
        }

        // Partition dust into weakly-connected components so single-emitter toggles only recompute 1 component!
        self.tmp_node_comp.clear();
        self.tmp_node_comp.resize(n, u32::MAX);
        self.tmp_stack.clear();
        let mut comp_count = 0u32;
        self.comp_dust_offsets.push(0);
        for start in 0..n {
            if self.tmp_node_comp[start] != u32::MAX {
                continue;
            }
            let cid = comp_count;
            comp_count += 1;
            self.tmp_node_comp[start] = cid;
            self.tmp_stack.push(start as u32);
            while let Some(u) = self.tmp_stack.pop() {
                self.comp_dust_nodes.push(u);
                let us = self.tmp_undir_offsets[u as usize] as usize;
                let ue = self.tmp_undir_offsets[u as usize + 1] as usize;
                for &v in &self.tmp_undir_targets[us..ue] {
                    if self.tmp_node_comp[v as usize] == u32::MAX {
                        self.tmp_node_comp[v as usize] = cid;
                        self.tmp_stack.push(v);
                    }
                }
            }
            self.comp_dust_offsets.push(self.comp_dust_nodes.len() as u32);
        }
        self.num_comps = comp_count as usize;
        if self.touched_comp_stamp.len() < self.num_comps {
            self.touched_comp_stamp.resize(self.num_comps, 0);
        }

        // Group `ext_sources` by component AND build compact `emitter_pos -> [comp_id]` CSR index (zero Vec<Vec>!)
        self.tmp_counts.clear();
        self.tmp_counts.resize(self.num_comps, 0);
        self.tmp_em_pairs.clear();
        self.tmp_em_pairs.reserve(self.ext_sources.len());
        for &(d_idx, src_pos, _, _) in &self.ext_sources {
            let cid = self.tmp_node_comp[d_idx as usize];
            self.tmp_counts[cid as usize] += 1;
            self.tmp_em_pairs.push((src_pos, cid));
        }
        self.comp_ext_offsets.reserve(self.num_comps + 1);
        self.tmp_cursors.clear();
        self.tmp_cursors.reserve(self.num_comps);
        let mut eoff = 0u32;
        for &c in &self.tmp_counts {
            self.comp_ext_offsets.push(eoff);
            self.tmp_cursors.push(eoff);
            eoff += c;
        }
        self.comp_ext_offsets.push(eoff);
        self.comp_ext_sources
            .resize(eoff as usize, (0, Pos::new(0, 0, 0), Dir::North, false));
        for &(d_idx, src_pos, dir_arg, is_direct) in &self.ext_sources {
            let cid = self.tmp_node_comp[d_idx as usize] as usize;
            let slot = self.tmp_cursors[cid] as usize;
            self.comp_ext_sources[slot] = (d_idx, src_pos, dir_arg, is_direct);
            self.tmp_cursors[cid] = (slot + 1) as u32;
        }

        if n <= 4 {
            // Wave 18 P1.4: Skip DenseGrid3D<(u32, u32)> allocation/memset for tiny dust graphs!
            self.emitter_comp_grid = DenseGrid3D::empty();
        } else {
            let em_min = self.min_pad.add(-1, -1, -1);
            let em_max = self.max_pad.add(1, 1, 1);
            let em_sx = (em_max.x as i64 - em_min.x as i64 + 1).max(0) as u64;
            let em_sy = (em_max.y as i64 - em_min.y as i64 + 1).max(0) as u64;
            let em_sz = (em_max.z as i64 - em_min.z as i64 + 1).max(0) as u64;
            let em_vol = em_sx.saturating_mul(em_sy).saturating_mul(em_sz);
            if em_vol > 0 && em_vol <= 65_536 {
                self.emitter_comp_grid.reset_bounds_fill(em_min, em_max, (0, 0));
            } else {
                self.emitter_comp_grid = DenseGrid3D::empty();
            }
        }
        self.tmp_em_pairs.sort_unstable();
        self.tmp_em_pairs.dedup();
        let mut idx_p = 0usize;
        while idx_p < self.tmp_em_pairs.len() {
            let epos = self.tmp_em_pairs[idx_p].0;
            let start = self.emitter_comp_ids.len() as u32;
            while idx_p < self.tmp_em_pairs.len() && self.tmp_em_pairs[idx_p].0 == epos {
                self.emitter_comp_ids.push(self.tmp_em_pairs[idx_p].1);
                idx_p += 1;
            }
            let len = (self.emitter_comp_ids.len() as u32) - start;
            if !self.emitter_comp_grid.set_if_in_bounds(epos, (start, len)) {
                self.emitter_comp_ranges.insert(epos, (start, len));
            }
        }
        // Clear scratch vectors so `DustGraph::clone` stays O(1) while preserving capacity in `self`!
        self.tmp_fwd_edges.clear();
        self.tmp_undir_edges.clear();
        self.tmp_counts.clear();
        self.tmp_cursors.clear();
        self.tmp_undir_offsets.clear();
        self.tmp_undir_targets.clear();
        self.tmp_node_comp.clear();
        self.tmp_stack.clear();
        self.tmp_em_pairs.clear();
        std::mem::swap(&mut self.prev_dust_shapes, &mut self.tmp_new_shapes);
        self.tmp_new_shapes.clear();
    }

    #[inline]
    pub fn orient_at(&self, pos: Pos) -> Option<Dir> {
        let idx = *self.pos_to_idx.get(&pos)? as usize;
        let o = *self.dust_orient.get(idx)?;
        if o < 4 { Some(u8_to_dir(o)) } else { None }
    }

    #[inline]
    pub fn recompute(&mut self, blocks: &mut BTreeMap<Pos, Block>, rules: VersionRules, out_changed: &mut Vec<Pos>) {
        self.recompute_dirty_fast(blocks, None, false, rules, &[], true, out_changed, None, None);
    }

    #[inline]
    pub fn recompute_dirty(
        &mut self,
        blocks: &mut BTreeMap<Pos, Block>,
        rules: VersionRules,
        newly_changed: &[Pos],
        force_all: bool,
        out_changed: &mut Vec<Pos>,
    ) {
        self.recompute_dirty_fast(blocks, None, false, rules, newly_changed, force_all, out_changed, None, None);
    }

    /// Incremental connected-component dust solver with L1 `FastCell` reads, Java 1.21.2+ orientation-relative
    /// BFS order (`rules.experimental_wire_order`), optional deferred `blocks` sync (`defer_sync`), and
    /// zero-cost `dirty_orig` tracking for O(K) `Timeline::step_delta`!
    #[allow(clippy::too_many_arguments)]
    pub fn recompute_dirty_fast(
        &mut self,
        blocks: &mut BTreeMap<Pos, Block>,
        mut fast_grid: Option<&mut DenseGrid3D<FastCell>>,
        fast_grid_valid: bool,
        rules: VersionRules,
        newly_changed: &[Pos],
        force_all: bool,
        out_changed: &mut Vec<Pos>,
        mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
        mut defer_sync: Option<&mut Vec<u32>>,
    ) {
        let n = self.positions.len();
        if n == 0 {
            return;
        }

        if !force_all {
            self.touched_comp_list.clear();
            self.touched_stamp_cur = self.touched_stamp_cur.wrapping_add(1);
            if self.touched_stamp_cur == 0 {
                self.touched_comp_stamp.fill(0);
                self.touched_stamp_cur = 1;
            }
            let stamp = self.touched_stamp_cur;
            for &cpos in newly_changed {
                let rng = if let Some(&(s, l)) = self.emitter_comp_grid.get(cpos) {
                    if l > 0 { Some((s, l)) } else { None }
                } else if !self.emitter_comp_ranges.is_empty() {
                    self.emitter_comp_ranges.get(&cpos).copied()
                } else {
                    None
                };
                if let Some((start, len)) = rng {
                    let s = start as usize;
                    let e = s + len as usize;
                    for &cid in &self.emitter_comp_ids[s..e] {
                        let cu = cid as usize;
                        if self.touched_comp_stamp[cu] != stamp {
                            self.touched_comp_stamp[cu] = stamp;
                            self.touched_comp_list.push(cid);
                        }
                    }
                }
            }
            if self.touched_comp_list.is_empty() {
                return;
            }
        }

        #[inline(always)]
        fn eval_ext_source_fast(
            blocks: &BTreeMap<Pos, Block>,
            grid: Option<&DenseGrid3D<FastCell>>,
            grid_valid: bool,
            src_pos: Pos,
            dir_arg: Dir,
            is_direct: bool,
            rules: VersionRules,
        ) -> u8 {
            if let (Some(g), true) = (grid, grid_valid) {
                let c = g.get(src_pos).copied().unwrap_or(FastCell::AIR);
                if c.tag() != FC_FALLBACK {
                    if is_direct {
                        return match c.tag() {
                            FC_RBLOCK => 15,
                            FC_TORCH | FC_LEVER | FC_BUTTON if c.b0() => 15,
                            FC_PLATE | FC_DAYLIGHT | FC_TARGET => c.sig(),
                            FC_SCULK => {
                                if c.b0() && c.dir().opposite() == dir_arg.opposite() {
                                    0
                                } else {
                                    c.sig()
                                }
                            }
                            FC_REPEATER if c.b0() && c.dir() == dir_arg.opposite() => 15,
                            FC_COMPARATOR if c.dir() == dir_arg.opposite() => c.sig(),
                            FC_OBSERVER if c.b0() && c.dir().opposite() == dir_arg.opposite() => 15,
                            FC_RAIL if c.sub() == 2 && c.b0() => 15,
                            _ => 0,
                        };
                    } else {
                        return match c.tag() {
                            FC_REPEATER if c.b0() && c.dir() == dir_arg => 15,
                            FC_COMPARATOR if c.dir() == dir_arg => c.sig(),
                            FC_OBSERVER if c.b0() && c.dir().opposite() == dir_arg => 15,
                            FC_TORCH if c.b0() && dir_arg == Dir::Up => 15,
                            FC_LEVER | FC_BUTTON if c.b0() && c.dir() == dir_arg => 15,
                            FC_PLATE if dir_arg == Dir::Down => c.sig(),
                            FC_RAIL if c.sub() == 2 && c.b0() && dir_arg == Dir::Down => 15,
                            _ => 0,
                        };
                    }
                }
            }
            let _ = rules;
            if is_direct {
                match get_block(blocks, src_pos) {
                    Block::RedstoneBlock => 15,
                    Block::Torch { lit: true, .. } => 15,
                    Block::Lever { powered: true, .. } => 15,
                    Block::Button { powered: true, .. } => 15,
                    Block::PressurePlate { power, .. } => *power,
                    Block::SculkSensor {
                        calibrated,
                        facing,
                        power,
                        ..
                    } => {
                        if *calibrated && facing.opposite() == dir_arg.opposite() {
                            0
                        } else {
                            *power
                        }
                    }
                    Block::DaylightDetector { power, .. } => *power,
                    Block::Custom { id, props, .. } if id == "daylight_detector" => props
                        .get("power")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(15),
                    Block::Custom { id, props, .. }
                        if (id == "lightning_rod" || id.ends_with("_lightning_rod"))
                            && props.get("powered").map(String::as_str) == Some("true") =>
                    {
                        15
                    }
                    Block::Custom { id, props, .. } if id == "trapped_chest" => props
                        .get("viewers")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        .min(15),
                    Block::Custom { id, props, .. }
                        if id == "tripwire_hook"
                            && props.get("powered").map(String::as_str) == Some("true") =>
                    {
                        15
                    }
                    Block::Container { kind: ContainerKind::Lectern, items, .. } if *items > 0 => 15,
                    Block::Custom { id, props, .. }
                        if id == "lectern"
                            && props.get("powered").map(String::as_str) == Some("true") =>
                    {
                        15
                    }
                    Block::Custom { id, props, .. }
                        if id == "jukebox" && jukebox_is_playing(props) =>
                    {
                        15
                    }
                    Block::Repeater {
                        facing,
                        powered: true,
                        ..
                    } if *facing == dir_arg.opposite() => 15,
                    Block::Comparator { facing, output, .. } if *facing == dir_arg.opposite() => *output,
                    Block::Observer {
                        facing,
                        powered: true,
                    } if facing.opposite() == dir_arg.opposite() => 15,
                    Block::Rail {
                        kind: RailKind::Detector,
                        powered: true,
                        ..
                    } => 15,
                    Block::Target { power } => *power,
                    _ => 0,
                }
            } else {
                emitted_strong_power(blocks, src_pos, dir_arg)
            }
        }

        let exp_order = rules.experimental_wire_order;

        // Ultra-fast O(1) path: single-dust touched component(s) with no wire neighbors (common in pipelines & clocks)!
        if !force_all && !exp_order {
            let mut all_singleton = true;
            for &cid in &self.touched_comp_list {
                let cu = cid as usize;
                if self.comp_dust_offsets[cu + 1] - self.comp_dust_offsets[cu] != 1 {
                    all_singleton = false;
                    break;
                }
            }
            if all_singleton {
                for &cid in &self.touched_comp_list {
                    let cu = cid as usize;
                    let ds = self.comp_dust_offsets[cu] as usize;
                    let i = self.comp_dust_nodes[ds] as usize;
                    let es = self.comp_ext_offsets[cu] as usize;
                    let ee = self.comp_ext_offsets[cu + 1] as usize;
                    let mut pmax = 0u8;
                    let grid_ref: Option<&DenseGrid3D<FastCell>> = fast_grid.as_deref();
                    for &(_, src_pos, dir_arg, is_direct) in &self.comp_ext_sources[es..ee] {
                        let p = eval_ext_source_fast(
                            blocks,
                            grid_ref,
                            fast_grid_valid,
                            src_pos,
                            dir_arg,
                            is_direct,
                            rules,
                        );
                        if p > pmax {
                            pmax = p;
                            if pmax == 15 {
                                break;
                            }
                        }
                    }
                    self.powers[i] = pmax;
                    let old_p = self.prev_powers[i];
                    if pmax != old_p {
                        let pos = self.positions[i];
                        self.prev_powers[i] = pmax;
                        if fast_grid_valid && dirty_orig.is_none() {
                            if let (Some(g), Some(slist)) = (fast_grid.as_deref_mut(), defer_sync.as_deref_mut()) {
                                if let Some(idx) = g.index_of(pos) {
                                    let prev_c = g.get_idx_copy(idx);
                                    if prev_c.tag() == FC_DUST {
                                        if !prev_c.is_sync_dirty() {
                                            slist.push(idx as u32);
                                        }
                                        *g.get_idx_mut(idx) = prev_c.with_sig(pmax).with_sync_dirty(true);
                                        out_changed.push(pos);
                                        continue;
                                    }
                                }
                            }
                        }
                        if let Some(Block::Dust { power, dot }) = blocks.get_mut(&pos) {
                            let d_flag = *dot;
                            if let Some(dmap) = dirty_orig.as_deref_mut() {
                                dmap.entry(pos).or_insert(Some(Block::Dust {
                                    power: old_p,
                                    dot: d_flag,
                                }));
                            }
                            *power = pmax;
                            if let Some(g) = fast_grid.as_deref_mut() {
                                if let Some(c) = g.get_mut(pos) {
                                    *c = FastCell::dust(pmax, d_flag).preserving_meta_from(*c);
                                }
                            }
                            out_changed.push(pos);
                        }
                    }
                }
                return;
            }
        }

        for b in &mut self.buckets {
            b.clear();
        }

        let mut active_buckets: u16 = 0;
        {
            let grid_ref: Option<&DenseGrid3D<FastCell>> = fast_grid.as_deref();
            if force_all {
                self.powers.fill(0);
                if exp_order {
                    self.dust_orient.fill(0xFF);
                }
                for &(idx_u32, src_pos, dir_arg, is_direct) in &self.ext_sources {
                    let i = idx_u32 as usize;
                    if self.powers[i] == 15 {
                        continue;
                    }
                    let p = eval_ext_source_fast(blocks, grid_ref, fast_grid_valid, src_pos, dir_arg, is_direct, rules);
                    if p > self.powers[i] {
                        self.powers[i] = p;
                        if exp_order {
                            let d = if is_direct { dir_arg.opposite() } else { dir_arg };
                            if d.is_horizontal() {
                                self.dust_orient[i] = dir_to_u8(d);
                            }
                        }
                    }
                }
                for &idx_u32 in &self.ext_dust_indices {
                    let ext = self.powers[idx_u32 as usize];
                    if ext > 0 {
                        self.buckets[ext as usize].push(idx_u32);
                        active_buckets |= 1u16 << ext;
                    }
                }
            } else {
                for &cid in &self.touched_comp_list {
                    let cu = cid as usize;
                    let ds = self.comp_dust_offsets[cu] as usize;
                    let de = self.comp_dust_offsets[cu + 1] as usize;
                    for &d_u32 in &self.comp_dust_nodes[ds..de] {
                        self.powers[d_u32 as usize] = 0;
                        if exp_order {
                            self.dust_orient[d_u32 as usize] = 0xFF;
                        }
                    }
                    let es = self.comp_ext_offsets[cu] as usize;
                    let ee = self.comp_ext_offsets[cu + 1] as usize;
                    for &(idx_u32, src_pos, dir_arg, is_direct) in &self.comp_ext_sources[es..ee] {
                        let i = idx_u32 as usize;
                        if self.powers[i] == 15 {
                            continue;
                        }
                        let p = eval_ext_source_fast(blocks, grid_ref, fast_grid_valid, src_pos, dir_arg, is_direct, rules);
                        if p > self.powers[i] {
                            self.powers[i] = p;
                            if exp_order {
                                let d = if is_direct { dir_arg.opposite() } else { dir_arg };
                                if d.is_horizontal() {
                                    self.dust_orient[i] = dir_to_u8(d);
                                }
                            }
                        }
                    }
                    for &d_u32 in &self.comp_dust_nodes[ds..de] {
                        let ext = self.powers[d_u32 as usize];
                        if ext > 0 {
                            self.buckets[ext as usize].push(d_u32);
                            active_buckets |= 1u16 << ext;
                        }
                    }
                }
            }
        }

        if exp_order {
            // Exact Mojang 1.21.2+ `ExperimentalRedstoneWireEvaluator` / `Orientation.getDirections`:
            // orientation-relative traversal order: `Back -> Front -> Left -> Right -> Down -> Up`!
            #[inline]
            fn horiz_dir_between(a: Pos, b: Pos) -> u8 {
                let dx = b.x - a.x;
                let dz = b.z - a.z;
                if dz < 0 { 0 } else if dx > 0 { 1 } else if dz > 0 { 2 } else if dx < 0 { 3 } else { 0xFF }
            }
            #[inline]
            fn exp_rel_rank(front: u8, step_dir: u8, dy: i32) -> u8 {
                if step_dir >= 4 {
                    return if dy < 0 { 12 } else { 13 };
                }
                let f = if front < 4 { front } else { 0 };
                let back = (f + 2) & 3;
                let left = (f + 3) & 3;
                let right = (f + 1) & 3;
                let rank = if step_dir == back {
                    0
                } else if step_dir == f {
                    1
                } else if step_dir == left {
                    2
                } else if step_dir == right {
                    3
                } else {
                    4
                };
                // Vertical sub-order: Down -> Level -> Up
                rank * 3 + if dy < 0 { 0 } else if dy == 0 { 1 } else { 2 }
            }
            let mut rem = active_buckets & !0b11u16;
            while rem != 0 {
                let level = (15 - rem.leading_zeros()) as usize;
                rem &= !(1u16 << level);
                let mut idx = 0;
                while idx < self.buckets[level].len() {
                    let u = self.buckets[level][idx] as usize;
                    idx += 1;
                    if self.powers[u] != level as u8 {
                        continue;
                    }
                    let upos = self.positions[u];
                    let front = self.dust_orient[u];
                    let start = self.adj_offsets[u] as usize;
                    let end = self.adj_offsets[u + 1] as usize;
                    let next_lvl = (level - 1) as u8;
                    let mut nbrs: [(u8, u32, u8); 12] = [(255, 0, 0xFF); 12];
                    let mut ncnt = 0usize;
                    for &v_u32 in &self.adj_targets[start..end] {
                        let v = v_u32 as usize;
                        if next_lvl > self.powers[v] {
                            let vpos = self.positions[v];
                            let sd = horiz_dir_between(upos, vpos);
                            let rk = exp_rel_rank(front, sd, vpos.y - upos.y);
                            if ncnt < 12 {
                                nbrs[ncnt] = (rk, v_u32, sd);
                                ncnt += 1;
                            }
                        }
                    }
                    nbrs[..ncnt].sort_unstable_by_key(|&(rk, _, _)| rk);
                    for &(_, v_u32, sd) in &nbrs[..ncnt] {
                        let v = v_u32 as usize;
                        if next_lvl > self.powers[v] {
                            self.powers[v] = next_lvl;
                            self.dust_orient[v] = sd;
                            self.buckets[next_lvl as usize].push(v_u32);
                            active_buckets |= 1u16 << next_lvl;
                            if next_lvl >= 2 {
                                rem |= 1u16 << next_lvl;
                            }
                        }
                    }
                }
            }
        } else {
            let mut rem = active_buckets & !0b11u16;
            while rem != 0 {
                let level = (15 - rem.leading_zeros()) as usize;
                rem &= !(1u16 << level);
                let mut idx = 0;
                while idx < self.buckets[level].len() {
                    let u = self.buckets[level][idx] as usize;
                    idx += 1;
                    if self.powers[u] != level as u8 {
                        continue;
                    }
                    let start = self.adj_offsets[u] as usize;
                    let end = self.adj_offsets[u + 1] as usize;
                    let next_lvl = (level - 1) as u8;
                    for &v_u32 in &self.adj_targets[start..end] {
                        let v = v_u32 as usize;
                        if next_lvl > self.powers[v] {
                            self.powers[v] = next_lvl;
                            self.buckets[next_lvl as usize].push(v_u32);
                            active_buckets |= 1u16 << next_lvl;
                            if next_lvl >= 2 {
                                rem |= 1u16 << next_lvl;
                            }
                        }
                    }
                }
            }
        }

        // Emit changed dust in propagation order (high power -> low power along BFS buckets, then unpowered)!
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn write_dust_power(
            blocks: &mut BTreeMap<Pos, Block>,
            fast_grid: &mut Option<&mut DenseGrid3D<FastCell>>,
            fast_grid_valid: bool,
            dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
            defer_sync: &mut Option<&mut Vec<u32>>,
            p: Pos,
            old_p: u8,
            target_p: u8,
            out_changed: &mut Vec<Pos>,
        ) {
            if fast_grid_valid && dirty_orig.is_none() {
                if let (Some(g), Some(slist)) = (fast_grid.as_deref_mut(), defer_sync.as_deref_mut()) {
                    if let Some(idx) = g.index_of(p) {
                        let prev_c = g.get_idx_copy(idx);
                        if prev_c.tag() == FC_DUST {
                            if !prev_c.is_sync_dirty() {
                                slist.push(idx as u32);
                            }
                            *g.get_idx_mut(idx) = prev_c.with_sig(target_p).with_sync_dirty(true);
                            out_changed.push(p);
                            return;
                        }
                    }
                }
            }
            if let Some(Block::Dust { power, dot }) = blocks.get_mut(&p) {
                let d_flag = *dot;
                if let Some(dmap) = dirty_orig.as_deref_mut() {
                    dmap.entry(p).or_insert(Some(Block::Dust {
                        power: old_p,
                        dot: d_flag,
                    }));
                }
                *power = target_p;
                if let Some(g) = fast_grid.as_deref_mut() {
                    if let Some(c) = g.get_mut(p) {
                        *c = FastCell::dust(target_p, d_flag).preserving_meta_from(*c);
                    }
                }
                out_changed.push(p);
            }
        }

        let mut emit_rem = active_buckets & !1u16;
        while emit_rem != 0 {
            let level = (15 - emit_rem.leading_zeros()) as usize;
            emit_rem &= !(1u16 << level);
            for &idx_u32 in &self.buckets[level] {
                let i = idx_u32 as usize;
                let target_p = self.powers[i];
                let old_p = self.prev_powers[i];
                if target_p == level as u8 && target_p != old_p {
                    let p = self.positions[i];
                    self.prev_powers[i] = target_p;
                    write_dust_power(blocks, &mut fast_grid, fast_grid_valid, &mut dirty_orig, &mut defer_sync, p, old_p, target_p, out_changed);
                }
            }
        }
        if force_all {
            for i in 0..n {
                let target_p = self.powers[i];
                let old_p = self.prev_powers[i];
                if target_p != old_p {
                    let p = self.positions[i];
                    self.prev_powers[i] = target_p;
                    write_dust_power(blocks, &mut fast_grid, fast_grid_valid, &mut dirty_orig, &mut defer_sync, p, old_p, target_p, out_changed);
                }
            }
        } else {
            for &cid in &self.touched_comp_list {
                let cu = cid as usize;
                let ds = self.comp_dust_offsets[cu] as usize;
                let de = self.comp_dust_offsets[cu + 1] as usize;
                for &d_u32 in &self.comp_dust_nodes[ds..de] {
                    let i = d_u32 as usize;
                    let target_p = self.powers[i];
                    let old_p = self.prev_powers[i];
                    if target_p != old_p {
                        let p = self.positions[i];
                        self.prev_powers[i] = target_p;
                        write_dust_power(blocks, &mut fast_grid, fast_grid_valid, &mut dirty_orig, &mut defer_sync, p, old_p, target_p, out_changed);
                    }
                }
            }
        }
    }
}

#[inline]
pub const fn dir_bit(d: Dir) -> u8 {
    match d {
        Dir::North => 1,
        Dir::East => 2,
        Dir::South => 4,
        Dir::West => 8,
        _ => 0,
    }
}

#[inline]
pub fn get_block(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> &Block {
    blocks.get(&pos).unwrap_or(&Block::Air)
}

/// Does the block at `neighbor_pos` connect horizontally to dust under `rules`?
pub fn block_connects_to_dust_v(blk: &Block, dir_from_dust: Dir, rules: VersionRules) -> bool {
    match blk {
        Block::Dust { .. }
        | Block::RedstoneBlock
        | Block::Target { .. }
        | Block::Torch { .. }
        | Block::Lever { .. }
        | Block::Button { .. }
        | Block::Comparator { .. }
        | Block::PressurePlate { .. }
        | Block::DaylightDetector { .. } => true,
        Block::SculkSensor { .. } => true,
        Block::Container { kind: ContainerKind::Lectern, .. } => true,
        Block::Custom { id, .. }
            if matches!(id.as_str(), "lightning_rod" | "trapped_chest" | "tripwire_hook" | "jukebox" | "lectern" | "daylight_detector")
                || id.ends_with("_lightning_rod") =>
        {
            true
        }
        Block::Piston { .. } => rules.dust_redirects_into_pistons,
        Block::Repeater { facing, .. } => {
            *facing == dir_from_dust || *facing == dir_from_dust.opposite()
        }
        Block::Observer { facing, .. } => *facing == dir_from_dust,
        Block::Rail {
            kind: RailKind::Detector,
            ..
        } => true,
        _ => false,
    }
}

/// Version-aware dust connection bitmask (bits 0..3 = N,E,S,W).
pub fn dust_pointing_mask_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
) -> u8 {
    let dot = match get_block(blocks, pos) {
        Block::Dust { dot, .. } => *dot && rules.dust_dot_toggle,
        _ => return 0,
    };
    let above_cuts = get_block(blocks, pos.offset(Dir::Up)).cuts_dust_in(rules);
    let mut mask = 0u8;

    for dir in Dir::HORIZONTAL {
        let side_pos = pos.offset(dir);
        let side_blk = get_block(blocks, side_pos);

        // Version-aware `RedStoneWireBlock.getConnectingSide`:
        // 1. Climb UP: in Java 1.16+ & Bedrock (`dust_climb_transparent_bends == true`), bends toward
        //    ANY sturdy-top block (Glass, Glowstone, TopSlab, CopperBulb, Solid, Hopper).
        //    In pre-1.16 Java (`1.7.10`, `1.8.9`, `1.12.2`), only opaque conductors bent bottom wire!
        // 2. Connect horizontally to any redstone-connectable block.
        // 3. Connect DOWN past any non-wire-cutting block.
        let can_climb_up = if rules.dust_climb_transparent_bends {
            side_blk.has_sturdy_top_in(rules)
        } else {
            side_blk.is_conductor_in(rules)
        };
        let connected = if !above_cuts
            && can_climb_up
            && matches!(
                get_block(blocks, side_pos.offset(Dir::Up)),
                Block::Dust { .. }
            )
        {
            true
        } else if block_connects_to_dust_v(side_blk, dir, rules) {
            true
        } else if !side_blk.cuts_dust_in(rules) {
            matches!(
                get_block(blocks, side_pos.offset(Dir::Down)),
                Block::Dust { .. }
            )
        } else {
            false
        };

        if connected {
            mask |= dir_bit(dir);
        }
    }

    if mask == 0 {
        if dot {
            0
        } else {
            0b1111
        }
    } else if mask.count_ones() == 1 {
        let single_dir = match mask {
            1 => Dir::North,
            2 => Dir::East,
            4 => Dir::South,
            8 => Dir::West,
            _ => unreachable!(),
        };
        mask | dir_bit(single_dir.opposite())
    } else {
        mask
    }
}

pub fn dust_pointing_mask(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> u8 {
    dust_pointing_mask_v(blocks, pos, MinecraftVersion::Java1_21.rules())
}

/// Strong power emitted directly by block at `src` INTO `src + toward`.
pub fn emitted_strong_power(blocks: &BTreeMap<Pos, Block>, src: Pos, toward: Dir) -> u8 {
    match get_block(blocks, src) {
        Block::Repeater {
            facing,
            powered: true,
            ..
        } if *facing == toward => 15,
        Block::Comparator { facing, output, .. } if *facing == toward => *output,
        Block::Observer {
            facing,
            powered: true,
        } if facing.opposite() == toward => 15,
        Block::Torch { lit: true, .. } if toward == Dir::Up => 15,
        Block::Lever {
            attached,
            powered: true,
        } if *attached == toward => 15,
        Block::Button {
            attached,
            powered: true,
            ..
        } if *attached == toward => 15,
        Block::PressurePlate { power, .. } if toward == Dir::Down => *power,
        Block::Rail {
            kind: RailKind::Detector,
            powered: true,
            ..
        } if toward == Dir::Down => 15,
        Block::Custom { id, props, .. }
            if (id == "lightning_rod" || id.ends_with("_lightning_rod"))
                && props.get("powered").map(String::as_str) == Some("true") =>
        {
            // Exact vanilla: Lightning Rod strongly powers ONLY the block it is attached to (`facing.opposite()`, default Down)!
            let attached_dir = props
                .get("facing")
                .and_then(|s| Dir::from_str(s))
                .map(Dir::opposite)
                .unwrap_or(Dir::Down);
            if attached_dir == toward { 15 } else { 0 }
        }
        Block::Custom { id, props, .. }
            if id == "trapped_chest" && toward == Dir::Down =>
        {
            props.get("viewers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
        }
        Block::Custom { id, props, .. }
            if id == "tripwire_hook" && props.get("powered").map(String::as_str) == Some("true") =>
        {
            let attached_dir = props
                .get("facing")
                .and_then(|s| Dir::from_str(s))
                .map(Dir::opposite);
            if attached_dir == Some(toward) { 15 } else { 0 }
        }
        Block::Container { kind: ContainerKind::Lectern, items, .. }
            if toward == Dir::Down && *items > 0 =>
        {
            15
        }
        Block::Custom { id, props, .. }
            if id == "lectern" && toward == Dir::Down && props.get("powered").map(String::as_str) == Some("true") =>
        {
            15
        }
        _ => 0,
    }
}

pub fn strong_power_of_block_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
) -> u8 {
    if !get_block(blocks, pos).is_conductor_in(rules) {
        return 0;
    }
    let mut best = 0u8;
    for d in Dir::ALL {
        let p = emitted_strong_power(blocks, pos.offset(d), d.opposite());
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

pub fn strong_power_of_block(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> u8 {
    strong_power_of_block_v(blocks, pos, MinecraftVersion::Java1_21.rules())
}

pub fn weak_power_of_block_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
) -> u8 {
    if !get_block(blocks, pos).is_conductor_in(rules) {
        return 0;
    }
    let mut best = strong_power_of_block_v(blocks, pos, rules);
    if best == 15 {
        return 15;
    }

    if let Block::Dust { power, .. } = get_block(blocks, pos.offset(Dir::Up)) {
        best = best.max(*power);
    }

    for d in Dir::HORIZONTAL {
        let npos = pos.offset(d);
        if let Block::Dust { power, .. } = get_block(blocks, npos) {
            if *power > best {
                let mask = dust_pointing_mask_v(blocks, npos, rules);
                if (mask & dir_bit(d.opposite())) != 0 {
                    best = *power;
                }
            }
        }
    }
    best
}

pub fn weak_power_of_block_cached(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
    dust_masks: &PointingCache,
) -> u8 {
    if !get_block(blocks, pos).is_conductor_in(rules) {
        return 0;
    }
    let mut best = strong_power_of_block_v(blocks, pos, rules);
    if best == 15 {
        return 15;
    }
    if let Block::Dust { power, .. } = get_block(blocks, pos.offset(Dir::Up)) {
        best = best.max(*power);
    }
    for d in Dir::HORIZONTAL {
        let npos = pos.offset(d);
        if let Block::Dust { power, .. } = get_block(blocks, npos) {
            if *power > best {
                let mask = dust_masks
                    .get(&npos)
                    .unwrap_or_else(|| dust_pointing_mask_v(blocks, npos, rules));
                if (mask & dir_bit(d.opposite())) != 0 {
                    best = *power;
                }
            }
        }
    }
    best
}

pub fn component_power_cached(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    skip_dir: Option<Dir>,
    rules: VersionRules,
    dust_masks: &PointingCache,
) -> u8 {
    let mut best = 0u8;
    for d in Dir::ALL {
        if Some(d) == skip_dir {
            continue;
        }
        let npos = pos.offset(d);
        let p = match get_block(blocks, npos) {
            Block::Dust { power, .. } => {
                if d == Dir::Up {
                    *power
                } else if d.is_horizontal() && *power > best {
                    let mask = dust_masks
                        .get(&npos)
                        .unwrap_or_else(|| dust_pointing_mask_v(blocks, npos, rules));
                    if (mask & dir_bit(d.opposite())) != 0 {
                        *power
                    } else {
                        0
                    }
                } else {
                    0
                }
            }
            Block::Target { power } => (*power).max(weak_power_of_block_cached(blocks, npos, rules, dust_masks)),
            b if b.is_conductor_in(rules) => weak_power_of_block_cached(blocks, npos, rules, dust_masks),
            _ => power_from_neighbor_to_component_v(blocks, pos, d, rules),
        };
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

pub fn torch_support_powered_cached(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    attached: Dir,
    rules: VersionRules,
    dust_masks: &PointingCache,
) -> bool {
    let support_pos = pos.offset(attached);
    let support_blk = get_block(blocks, support_pos);
    match support_blk {
        Block::RedstoneBlock => true,
        Block::Target { power } => *power > 0 || weak_power_of_block_cached(blocks, support_pos, rules, dust_masks) > 0,
        Block::Observer { facing, powered: true } if *facing == attached => true,
        Block::Piston { facing, .. } if rules.soft_inversion_piston_torch => {
            component_power_cached(blocks, support_pos, Some(*facing), rules, dust_masks) > 0
        }
        // Wave 19 Bug #3: Match `torch_support_powered_v` — playing Jukebox powers attached Redstone Torches OFF!
        Block::Custom { id, props, .. }
            if id == "jukebox" && props.get("has_record").map(String::as_str) == Some("true") =>
        {
            true
        }
        b if b.is_conductor_in(rules) => weak_power_of_block_cached(blocks, support_pos, rules, dust_masks) > 0,
        _ => false,
    }
}

pub fn diode_rear_signal_cached(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
    dust_masks: &PointingCache,
) -> u8 {
    let rear_pos = pos.offset(facing.opposite());
    match get_block(blocks, rear_pos) {
        Block::Dust { power, .. } => *power,
        Block::Target { power } => (*power).max(weak_power_of_block_cached(blocks, rear_pos, rules, dust_masks)),
        b if b.is_conductor_in(rules) => weak_power_of_block_cached(blocks, rear_pos, rules, dust_masks),
        _ => diode_rear_signal_v(blocks, pos, facing, rules),
    }
}

// --- L1-resident `FastBlockView` power queries (zero BTreeMap lookups on built-in blocks!) ---

#[inline(always)]
fn emitted_strong_power_cell(c: FastCell, src: Pos, toward: Dir, blocks: &BTreeMap<Pos, Block>) -> u8 {
    match c.tag() {
        FC_AIR | FC_STATIC | FC_DUST | FC_RBLOCK | FC_LAMP | FC_TARGET | FC_BULB | FC_PISTON
        | FC_TRIPWIRE | FC_DAYLIGHT | FC_SCULK | FC_TNT | FC_HOPPER | FC_DROPPER | FC_DISPENSER
        | FC_NOTEBLOCK | FC_LOG | FC_LEAVES => 0,
        FC_REPEATER if c.b0() && c.dir() == toward => 15,
        FC_COMPARATOR if c.dir() == toward => c.sig(),
        FC_OBSERVER if c.b0() && c.dir().opposite() == toward => 15,
        FC_TORCH if c.b0() && toward == Dir::Up => 15,
        FC_LEVER | FC_BUTTON if c.b0() && c.dir() == toward => 15,
        FC_PLATE if toward == Dir::Down => c.sig(),
        FC_RAIL if c.sub() == 2 && c.b0() && toward == Dir::Down => 15,
        FC_FALLBACK => emitted_strong_power(blocks, src, toward),
        _ => 0,
    }
}

#[inline(always)]
pub fn emitted_strong_power_fast(view: FastBlockView<'_>, src: Pos, toward: Dir) -> u8 {
    emitted_strong_power_cell(view.cell(src), src, toward, view.blocks)
}

#[inline]
pub fn strong_power_of_block_fast(view: FastBlockView<'_>, pos: Pos) -> u8 {
    if view.grid_valid {
        if let Some((idx, deltas)) = view.grid.interior_idx(pos, 1) {
            let cells = view.grid.as_slice();
            if !cells[idx].is_conductor() {
                return 0;
            }
            let mut best = 0u8;
            const DIRS: [Dir; 6] = [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up, Dir::Down];
            for (di, &d) in DIRS.iter().enumerate() {
                let nc = cells[(idx as isize + deltas[di]) as usize];
                if nc.is_air() {
                    continue;
                }
                let p = if nc.tag() == FC_FALLBACK {
                    emitted_strong_power(view.blocks, pos.offset(d), d.opposite())
                } else {
                    emitted_strong_power_cell(nc, pos, d.opposite(), view.blocks)
                };
                if p > best {
                    best = p;
                    if best == 15 {
                        return 15;
                    }
                }
            }
            return best;
        }
    }
    if !view.cell(pos).is_conductor() {
        return 0;
    }
    let mut best = 0u8;
    for d in Dir::ALL {
        let p = emitted_strong_power_fast(view, pos.offset(d), d.opposite());
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

#[inline]
fn weak_power_at_idx(
    view: FastBlockView<'_>,
    cells: &[FastCell],
    idx: usize,
    pos: Pos,
    deltas: [isize; 6],
    dust_masks: &PointingCache,
) -> u8 {
    let mut best = 0u8;
    const DIRS: [Dir; 6] = [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up, Dir::Down];
    for (di, &d) in DIRS.iter().enumerate() {
        let nc = cells[(idx as isize + deltas[di]) as usize];
        if nc.is_air() {
            continue;
        }
        let p = if nc.tag() == FC_FALLBACK {
            emitted_strong_power(view.blocks, pos.offset(d), d.opposite())
        } else {
            emitted_strong_power_cell(nc, pos, d.opposite(), view.blocks)
        };
        if p > best {
            best = p;
            if best == 15 {
                return 15;
            }
        }
    }
    if view.has_dust {
        let up_c = cells[(idx as isize + deltas[4]) as usize];
        if up_c.tag() == FC_DUST {
            best = best.max(up_c.sig());
            if best == 15 {
                return 15;
            }
        }
        const HDIRS: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];
        for (di, &d) in HDIRS.iter().enumerate() {
            let nc = cells[(idx as isize + deltas[di]) as usize];
            if nc.tag() == FC_DUST {
                let power = nc.sig();
                if power > best {
                    let npos = pos.offset(d);
                    let mask = dust_masks
                        .get(&npos)
                        .unwrap_or_else(|| dust_pointing_mask_v(view.blocks, npos, view.rules));
                    if (mask & dir_bit(d.opposite())) != 0 {
                        best = power;
                    }
                }
            }
        }
    }
    best
}

#[inline]
pub fn weak_power_of_block_fast(
    view: FastBlockView<'_>,
    pos: Pos,
    dust_masks: &PointingCache,
) -> u8 {
    if view.grid_valid {
        if let Some((idx, deltas)) = view.grid.interior_idx(pos, 1) {
            let cells = view.grid.as_slice();
            if !cells[idx].is_conductor() {
                return 0;
            }
            return weak_power_at_idx(view, cells, idx, pos, deltas, dust_masks);
        }
    }
    if !view.cell(pos).is_conductor() {
        return 0;
    }
    let mut best = strong_power_of_block_fast(view, pos);
    if best == 15 || !view.has_dust {
        return best;
    }
    let up_c = view.cell(pos.offset(Dir::Up));
    if up_c.tag() == FC_DUST {
        best = best.max(up_c.sig());
    }
    for d in Dir::HORIZONTAL {
        let npos = pos.offset(d);
        let nc = view.cell(npos);
        if nc.tag() == FC_DUST {
            let power = nc.sig();
            if power > best {
                let mask = dust_masks
                    .get(&npos)
                    .unwrap_or_else(|| dust_pointing_mask_v(view.blocks, npos, view.rules));
                if (mask & dir_bit(d.opposite())) != 0 {
                    best = power;
                }
            }
        }
    }
    best
}

#[inline]
pub fn component_power_fast(
    view: FastBlockView<'_>,
    pos: Pos,
    skip_dir: Option<Dir>,
    dust_masks: &PointingCache,
) -> u8 {
    let interior = if view.grid_valid {
        view.grid.interior_idx_1_or_2(pos)
    } else {
        None
    };
    let cells = view.grid.as_slice();
    let mut best = 0u8;
    const DIRS: [Dir; 6] = [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up, Dir::Down];
    for (di, &d) in DIRS.iter().enumerate() {
        if Some(d) == skip_dir {
            continue;
        }
        let (nc, m2_idx) = if let Some((idx, deltas, m2)) = interior {
            let nidx = (idx as isize + deltas[di]) as usize;
            (cells[nidx], if m2 { Some((nidx, deltas)) } else { None })
        } else {
            (view.cell(pos.offset(d)), None)
        };
        let p = match nc.tag() {
            FC_AIR => 0,
            FC_DUST => {
                let power = nc.sig();
                if d == Dir::Up {
                    power
                } else if d.is_horizontal() && power > best {
                    let npos = pos.offset(d);
                    let mask = dust_masks
                        .get(&npos)
                        .unwrap_or_else(|| dust_pointing_mask_v(view.blocks, npos, view.rules));
                    if (mask & dir_bit(d.opposite())) != 0 { power } else { 0 }
                } else {
                    0
                }
            }
            FC_RBLOCK => 15,
            FC_TORCH if nc.b0() => if nc.dir() == d.opposite() { 0 } else { 15 },
            FC_LEVER | FC_BUTTON if nc.b0() => 15,
            FC_PLATE | FC_DAYLIGHT => nc.sig(),
            FC_SCULK => {
                if nc.b0() && nc.dir().opposite() == d.opposite() { 0 } else { nc.sig() }
            }
            FC_REPEATER if nc.b0() && nc.dir() == d.opposite() => 15,
            FC_COMPARATOR if nc.dir() == d.opposite() => nc.sig(),
            FC_OBSERVER if nc.b0() && nc.dir().opposite() == d.opposite() => 15,
            FC_RAIL if nc.sub() == 2 && nc.b0() => 15,
            FC_TARGET => {
                let wp = if let Some((nidx, deltas)) = m2_idx {
                    weak_power_at_idx(view, cells, nidx, pos.offset(d), deltas, dust_masks)
                } else {
                    weak_power_of_block_fast(view, pos.offset(d), dust_masks)
                };
                nc.sig().max(wp)
            }
            FC_FALLBACK => power_from_neighbor_to_component_v(view.blocks, pos, d, view.rules),
            _ => {
                if nc.is_conductor() {
                    if let Some((nidx, deltas)) = m2_idx {
                        weak_power_at_idx(view, cells, nidx, pos.offset(d), deltas, dust_masks)
                    } else {
                        weak_power_of_block_fast(view, pos.offset(d), dust_masks)
                    }
                } else {
                    0
                }
            }
        };
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

#[inline]
pub fn is_powered_with_qc_fast(
    view: FastBlockView<'_>,
    pos: Pos,
    skip_dir: Option<Dir>,
    dust_masks: &PointingCache,
) -> bool {
    if component_power_fast(view, pos, skip_dir, dust_masks) > 0 {
        return true;
    }
    if !view.rules.quasi_connectivity {
        return false;
    }
    component_power_fast(view, pos.offset(Dir::Up), Some(Dir::Down), dust_masks) > 0
}

#[inline]
pub fn torch_support_powered_fast(
    view: FastBlockView<'_>,
    pos: Pos,
    attached: Dir,
    dust_masks: &PointingCache,
) -> bool {
    let support_pos = pos.offset(attached);
    let sc = view.cell(support_pos);
    match sc.tag() {
        FC_RBLOCK => true,
        FC_TARGET => sc.sig() > 0 || weak_power_of_block_fast(view, support_pos, dust_masks) > 0,
        FC_OBSERVER if sc.b0() && sc.dir() == attached => true,
        FC_PISTON if view.rules.soft_inversion_piston_torch => {
            component_power_fast(view, support_pos, Some(sc.dir()), dust_masks) > 0
        }
        FC_FALLBACK => torch_support_powered_v(view.blocks, pos, attached, view.rules),
        _ if sc.is_conductor() => weak_power_of_block_fast(view, support_pos, dust_masks) > 0,
        _ => false,
    }
}

#[inline]
pub fn diode_rear_signal_fast(
    view: FastBlockView<'_>,
    pos: Pos,
    facing: Dir,
    dust_masks: &PointingCache,
) -> u8 {
    let rear_pos = pos.offset(facing.opposite());
    let rc = view.cell(rear_pos);
    match rc.tag() {
        FC_AIR => 0,
        FC_DUST | FC_PLATE | FC_DAYLIGHT => rc.sig(),
        FC_RBLOCK => 15,
        FC_TORCH | FC_LEVER | FC_BUTTON if rc.b0() => 15,
        FC_SCULK => {
            if rc.b0() && rc.dir().opposite() == facing { 0 } else { rc.sig() }
        }
        FC_REPEATER if rc.b0() && rc.dir() == facing => 15,
        FC_COMPARATOR if rc.dir() == facing => rc.sig(),
        FC_OBSERVER if rc.b0() && rc.dir().opposite() == facing => 15,
        FC_RAIL if rc.sub() == 2 && rc.b0() => 15,
        FC_TARGET => rc.sig().max(weak_power_of_block_fast(view, rear_pos, dust_masks)),
        FC_FALLBACK => diode_rear_signal_v(view.blocks, pos, facing, view.rules),
        _ => {
            if rc.is_conductor() {
                weak_power_of_block_fast(view, rear_pos, dust_masks)
            } else {
                0
            }
        }
    }
}

#[inline]
pub fn repeater_is_locked_fast(view: FastBlockView<'_>, pos: Pos, facing: Dir) -> bool {
    if !view.rules.repeater_locking {
        return false;
    }
    for side_dir in [facing.rotate_ccw(), facing.rotate_cw()] {
        let sc = view.cell(pos.offset(side_dir));
        match sc.tag() {
            FC_REPEATER if sc.b0() && sc.dir() == side_dir.opposite() => return true,
            FC_COMPARATOR if sc.dir() == side_dir.opposite() && sc.sig() > 0 => return true,
            _ => {}
        }
    }
    false
}

pub fn weak_power_of_block(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> u8 {
    weak_power_of_block_v(blocks, pos, MinecraftVersion::Java1_21.rules())
}

/// External (non-dust) power feeding directly into Redstone Dust at `pos`.
pub fn dust_external_power_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
) -> u8 {
    let mut best = 0u8;
    for d in Dir::ALL {
        let npos = pos.offset(d);
        let nblk = get_block(blocks, npos);
        let p = match nblk {
            Block::RedstoneBlock => 15,
            Block::Torch { lit: true, .. } => 15,
            Block::Lever { powered: true, .. } => 15,
            Block::Button { powered: true, .. } => 15,
            Block::PressurePlate { power, .. } => *power,
            Block::SculkSensor {
                calibrated,
                facing,
                power,
                ..
            } => {
                if *calibrated && facing.opposite() == d.opposite() {
                    0
                } else {
                    *power
                }
            }
            Block::DaylightDetector { power, .. } => *power,
            Block::Custom { id, props, .. } if id == "daylight_detector" => {
                props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
            }
            Block::Custom { id, props, .. } if (id == "lightning_rod" || id.ends_with("_lightning_rod")) && props.get("powered").map(String::as_str) == Some("true") => 15,
            Block::Custom { id, props, .. } if id == "trapped_chest" => {
                props.get("viewers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
            }
            Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("powered").map(String::as_str) == Some("true") => 15,
            Block::Container { kind: ContainerKind::Lectern, items, .. } if *items > 0 => 15,
            Block::Custom { id, props, .. } if id == "lectern" && props.get("powered").map(String::as_str) == Some("true") => 15,
            Block::Custom { id, props, .. } if id == "jukebox" && jukebox_is_playing(props) => 15,
            Block::Repeater {
                facing,
                powered: true,
                ..
            } if *facing == d.opposite() => 15,
            Block::Comparator { facing, output, .. } if *facing == d.opposite() => *output,
            Block::Observer {
                facing,
                powered: true,
            } if facing.opposite() == d.opposite() => 15,
            Block::Rail {
                kind: RailKind::Detector,
                powered: true,
                ..
            } => 15,
            Block::Target { power } => (*power).max(strong_power_of_block_v(blocks, npos, rules)),
            b if b.is_conductor_in(rules) => strong_power_of_block_v(blocks, npos, rules),
            _ => 0,
        };
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

pub fn dust_external_power(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> u8 {
    dust_external_power_v(blocks, pos, MinecraftVersion::Java1_21.rules())
}

/// Version-aware dust neighbors from which dust at `pos` receives signal!
/// Live-verified across Java 1.7.10..1.21.4 & Bedrock Dedicated Server:
/// - Java: Glass/TopSlab/Glowstone/CopperBulb/Honey/Piston are upward-only diodes and do NOT cut climbing wire.
/// - Bedrock: Glass/Piston/CopperBulb/Honey allow downward dust, TopSlab/Glowstone STILL block downward,
///   and Honey + CopperBulb cut climbing wire!
/// Stack-allocated dust neighbor signal source collector (zero heap allocations!).
#[inline]
pub fn dust_signal_sources_buf_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
    out: &mut [Pos; 12],
) -> usize {
    let mut len = 0usize;
    let above_cuts = get_block(blocks, pos.offset(Dir::Up)).cuts_dust_in(rules);

    for d in Dir::HORIZONTAL {
        let side = pos.offset(d);
        let side_blk = get_block(blocks, side);

        if matches!(side_blk, Block::Dust { .. }) {
            out[len] = side;
            len += 1;
        }

        if side_blk.allows_downward_dust_in(rules) && !above_cuts {
            let up = side.offset(Dir::Up);
            if matches!(get_block(blocks, up), Block::Dust { .. }) {
                out[len] = up;
                len += 1;
            }
        }

        if !side_blk.cuts_dust_in(rules) {
            let down = side.offset(Dir::Down);
            if matches!(get_block(blocks, down), Block::Dust { .. }) {
                out[len] = down;
                len += 1;
            }
        }
    }
    len
}

pub fn dust_signal_sources_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
) -> Vec<Pos> {
    let mut buf = [Pos::new(0, 0, 0); 12];
    let n = dust_signal_sources_buf_v(blocks, pos, rules, &mut buf);
    buf[..n].to_vec()
}

pub fn dust_signal_sources(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> Vec<Pos> {
    dust_signal_sources_v(blocks, pos, MinecraftVersion::Java1_21.rules())
}

pub fn recompute_all_dust_v(blocks: &mut BTreeMap<Pos, Block>, rules: VersionRules) -> Vec<Pos> {
    let mut g = DustGraph::default();
    g.rebuild(blocks, rules);
    let mut changed = Vec::new();
    g.recompute(blocks, rules, &mut changed);
    changed
}

pub fn power_from_neighbor_to_component_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    d: Dir,
    rules: VersionRules,
) -> u8 {
    let npos = pos.offset(d);
    let nblk = get_block(blocks, npos);
    match nblk {
        Block::RedstoneBlock => 15,
        Block::Torch { attached, lit: true } => {
            if *attached == d.opposite() {
                0
            } else {
                15
            }
        }
        Block::Lever { powered: true, .. } => 15,
        Block::Button { powered: true, .. } => 15,
        Block::PressurePlate { power, .. } => *power,
        Block::SculkSensor {
            calibrated,
            facing,
            power,
            ..
        } => {
            if *calibrated && facing.opposite() == d.opposite() {
                0
            } else {
                *power
            }
        }
        Block::DaylightDetector { power, .. } => *power,
        Block::Custom { id, props, .. } if id == "daylight_detector" => {
            props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
        }
        Block::Custom { id, props, .. } if (id == "lightning_rod" || id.ends_with("_lightning_rod")) && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Custom { id, props, .. } if id == "trapped_chest" => {
            props.get("viewers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
        }
        Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Container { kind: ContainerKind::Lectern, items, .. } if *items > 0 => 15,
        Block::Custom { id, props, .. } if id == "lectern" && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Custom { id, props, .. } if id == "jukebox" && jukebox_is_playing(props) => 15,
        Block::Repeater {
            facing,
            powered: true,
            ..
        } if *facing == d.opposite() => 15,
        Block::Comparator { facing, output, .. } if *facing == d.opposite() => *output,
        Block::Observer {
            facing,
            powered: true,
        } if facing.opposite() == d.opposite() => 15,
        Block::Rail {
            kind: RailKind::Detector,
            powered: true,
            ..
        } => 15,
        Block::Dust { power, .. } => {
            if d == Dir::Up {
                *power
            } else if d.is_horizontal() {
                let mask = dust_pointing_mask_v(blocks, npos, rules);
                if (mask & dir_bit(d.opposite())) != 0 {
                    *power
                } else {
                    0
                }
            } else {
                0
            }
        }
        Block::Target { power } => (*power).max(weak_power_of_block_v(blocks, npos, rules)),
        b if b.is_conductor_in(rules) => weak_power_of_block_v(blocks, npos, rules),
        _ => 0,
    }
}

pub fn component_power_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    skip_dir: Option<Dir>,
    rules: VersionRules,
) -> u8 {
    let mut best = 0u8;
    for d in Dir::ALL {
        if Some(d) == skip_dir {
            continue;
        }
        let p = power_from_neighbor_to_component_v(blocks, pos, d, rules);
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

pub fn component_power(blocks: &BTreeMap<Pos, Block>, pos: Pos, skip_dir: Option<Dir>) -> u8 {
    component_power_v(blocks, pos, skip_dir, MinecraftVersion::Java1_21.rules())
}

/// Version-aware Piston / Dropper / Dispenser power check (respects Java QC vs Bedrock NO-QC!).
pub fn is_powered_with_qc_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    skip_dir: Option<Dir>,
    rules: VersionRules,
) -> bool {
    if component_power_v(blocks, pos, skip_dir, rules) > 0 {
        return true;
    }
    if !rules.quasi_connectivity {
        return false; // Bedrock Edition has NO Quasi-Connectivity!
    }
    let above = pos.offset(Dir::Up);
    component_power_v(blocks, above, Some(Dir::Down), rules) > 0
}

/// Fast cached-pointing-mask variant of `is_powered_with_qc_v`.
#[inline]
pub fn is_powered_with_qc_cached(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    skip_dir: Option<Dir>,
    rules: VersionRules,
    pointing_masks: &PointingCache,
) -> bool {
    if component_power_cached(blocks, pos, skip_dir, rules, pointing_masks) > 0 {
        return true;
    }
    if !rules.quasi_connectivity {
        return false;
    }
    let above = pos.offset(Dir::Up);
    component_power_cached(blocks, above, Some(Dir::Down), rules, pointing_masks) > 0
}

pub fn torch_support_powered_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    attached: Dir,
    rules: VersionRules,
) -> bool {
    let support_pos = pos.offset(attached);
    let support_blk = get_block(blocks, support_pos);
    match support_blk {
        Block::RedstoneBlock => true,
        Block::Custom { id, props, .. }
            if id == "jukebox" && jukebox_is_playing(props) =>
        {
            true
        }
        Block::Target { power } => *power > 0 || weak_power_of_block_v(blocks, support_pos, rules) > 0,
        Block::Observer { facing, powered: true } if *facing == attached => true,
        // Bedrock Edition soft-inversion: a Redstone Torch attached to a powered Piston turns OFF!
        Block::Piston { facing, .. } if rules.soft_inversion_piston_torch => {
            component_power_v(blocks, support_pos, Some(*facing), rules) > 0
        }
        b if b.is_conductor_in(rules) => weak_power_of_block_v(blocks, support_pos, rules) > 0,
        _ => false,
    }
}

pub fn diode_rear_signal_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
) -> u8 {
    let rear_dir = facing.opposite();
    let rear_pos = pos.offset(rear_dir);
    let rear_blk = get_block(blocks, rear_pos);
    match rear_blk {
        Block::Dust { power, .. } => *power,
        Block::RedstoneBlock => 15,
        Block::Torch { lit: true, .. } => 15,
        Block::Lever { powered: true, .. } => 15,
        Block::Button { powered: true, .. } => 15,
        Block::PressurePlate { power, .. } => *power,
        Block::SculkSensor {
            calibrated,
            facing: sf,
            power,
            ..
        } => {
            if *calibrated && sf.opposite() == facing {
                0
            } else {
                *power
            }
        }
        Block::DaylightDetector { power, .. } => *power,
        Block::Custom { id, props, .. } if id == "daylight_detector" => {
            props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
        }
        Block::Custom { id, props, .. } if (id == "lightning_rod" || id.ends_with("_lightning_rod")) && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Custom { id, props, .. } if id == "trapped_chest" => {
            props.get("viewers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
        }
        Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Container { kind: ContainerKind::Lectern, items, .. } if *items > 0 => 15,
        Block::Custom { id, props, .. } if id == "lectern" && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Repeater {
            facing: f2,
            powered: true,
            ..
        } if *f2 == facing => 15,
        Block::Comparator {
            facing: f2,
            output,
            ..
        } if *f2 == facing => *output,
        Block::Observer {
            facing: f2,
            powered: true,
        } if f2.opposite() == facing => 15,
        Block::Rail {
            kind: RailKind::Detector,
            powered: true,
            ..
        } => 15,
        Block::Target { power } => (*power).max(weak_power_of_block_v(blocks, rear_pos, rules)),
        Block::Custom { id, props, .. }
            if id == "jukebox" && jukebox_is_playing(props) =>
        {
            15
        }
        b if b.is_conductor_in(rules) => weak_power_of_block_v(blocks, rear_pos, rules),
        _ => 0,
    }
}

pub fn repeater_is_locked_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
) -> bool {
    if !rules.repeater_locking {
        return false; // Beta 1.7.3 had no repeater locking!
    }
    for side_dir in [facing.rotate_ccw(), facing.rotate_cw()] {
        let side_pos = pos.offset(side_dir);
        match get_block(blocks, side_pos) {
            Block::Repeater {
                facing: f2,
                powered: true,
                ..
            } if *f2 == side_dir.opposite() => return true,
            Block::Comparator {
                facing: f2,
                output,
                ..
            } if *f2 == side_dir.opposite() && *output > 0 => return true,
            _ => {}
        }
    }
    false
}

/// Read Detector Rail analog output (0..15) if a Chest/Hopper Minecart sits on it!
pub fn detector_rail_analog_signal(
    blocks: &BTreeMap<Pos, Block>,
    entities: Option<&[Entity]>,
    pos: Pos,
) -> Option<u8> {
    if !matches!(
        get_block(blocks, pos),
        Block::Rail {
            kind: RailKind::Detector,
            ..
        }
    ) {
        return None;
    }
    let Some(ents) = entities else {
        return Some(0);
    };
    for e in ents {
        if !e.alive {
            continue;
        }
        let hw = e.half_width();
        let on_rail = (e.pos[0] + hw) > (pos.x as f64 + 0.2)
            && (e.pos[0] - hw) < (pos.x as f64 + 0.8)
            && (e.pos[2] + hw) > (pos.z as f64 + 0.2)
            && (e.pos[2] - hw) < (pos.z as f64 + 0.8)
            && e.pos[1] >= (pos.y as f64 - 0.25)
            && e.pos[1] <= (pos.y as f64 + 1.25);
        if !on_rail {
            continue;
        }
        if let EntityKind::Minecart {
            variant: MinecartKind::Chest | MinecartKind::Hopper,
            inventory: Some(inv),
            ..
        } = &e.kind
        {
            return Some(inv.comparator_signal(false));
        }
    }
    Some(0)
}

/// Find a paired adjacent Chest / TrappedChest / CopperChest half (Double Chest 54-slot partner).
/// Supports BOTH `Block::Container { kind: Chest | CopperChest }` AND `Block::Custom("chest" | "trapped_chest")`,
/// honors explicit `type=single|left|right` + `facing` blockstate properties, and uses deterministic
/// non-overlapping pairwise grouping across rows of >= 3 untyped adjacent chests!
pub fn double_chest_partner(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> Option<Pos> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ChestFamily {
        Regular,
        Copper,
        Trapped,
    }
    let family_of = |b: &Block| -> Option<ChestFamily> {
        match b {
            Block::Container {
                kind: ContainerKind::Chest,
                ..
            } => Some(ChestFamily::Regular),
            Block::Container {
                kind: ContainerKind::CopperChest,
                ..
            } => Some(ChestFamily::Copper),
            Block::Custom { id, .. } if id == "chest" => Some(ChestFamily::Regular),
            Block::Custom { id, .. } if id == "trapped_chest" => Some(ChestFamily::Trapped),
            Block::Custom { id, .. } if id == "copper_chest" || id.ends_with("_copper_chest") => {
                Some(ChestFamily::Copper)
            }
            _ => None,
        }
    };
    let cur = get_block(blocks, pos);
    let fam = family_of(cur)?;

    // 1. Explicit vanilla `type` property on Custom("chest"|"trapped_chest")!
    if let Block::Custom { props, .. } = cur {
        if let Some(ctype) = props.get("type").map(String::as_str) {
            if ctype == "single" {
                return None;
            }
            if matches!(ctype, "left" | "right") {
                let facing = props
                    .get("facing")
                    .and_then(|s| Dir::from_str(s))
                    .unwrap_or(Dir::North);
                let seam = if ctype == "left" {
                    facing.rotate_cw()
                } else {
                    facing.rotate_ccw()
                };
                let np = pos.offset(seam);
                let nb = get_block(blocks, np);
                if family_of(nb) == Some(fam) {
                    if let Block::Custom { props: np_props, .. } = nb {
                        let exp_type = if ctype == "left" { "right" } else { "left" };
                        let ok_type = np_props
                            .get("type")
                            .map(String::as_str)
                            .map(|t| t == exp_type)
                            .unwrap_or(true);
                        if !ok_type {
                            return None;
                        }
                    }
                    return Some(np);
                }
                return None;
            }
        }
    }

    // 2. Implicit adjacent pairing with deterministic non-overlapping parity along X then Z!
    let is_untyped_same = |p: Pos| -> bool {
        let b = get_block(blocks, p);
        if family_of(b) != Some(fam) {
            return false;
        }
        if let Block::Custom { props, .. } = b {
            if props.get("type").map(String::as_str).is_some() {
                return false;
            }
        }
        true
    };
    // Check X-axis run first: walk west to find run start so 3+ chests pair (0,1), (2,3)... cleanly!
    if is_untyped_same(pos.offset(Dir::West)) || is_untyped_same(pos.offset(Dir::East)) {
        let mut run_start = pos.x;
        while is_untyped_same(Pos::new(run_start - 1, pos.y, pos.z)) {
            run_start -= 1;
        }
        let idx = pos.x - run_start;
        let cand = if idx % 2 == 0 {
            pos.offset(Dir::East)
        } else {
            pos.offset(Dir::West)
        };
        if is_untyped_same(cand) {
            return Some(cand);
        }
        return None;
    }
    // Check Z-axis run: walk north to find run start so 3+ chests pair (0,1), (2,3)... cleanly!
    if is_untyped_same(pos.offset(Dir::North)) || is_untyped_same(pos.offset(Dir::South)) {
        let mut run_start = pos.z;
        while is_untyped_same(Pos::new(pos.x, pos.y, run_start - 1)) {
            run_start -= 1;
        }
        let idx = pos.z - run_start;
        let cand = if idx % 2 == 0 {
            pos.offset(Dir::South)
        } else {
            pos.offset(Dir::North)
        };
        if is_untyped_same(cand) {
            return Some(cand);
        }
    }
    None
}

/// Exact Mojang `ChestBlock.isChestBlockedAt`: returns `true` if a Chest, Copper Chest, Trapped Chest,
/// or EITHER half of a Double Chest has a redstone-conducting solid block directly on top of it,
/// blocking Hoppers, Hopper Minecarts, Droppers, Crafters, and Comparators!
pub fn is_chest_blocked(blocks: &BTreeMap<Pos, Block>, pos: Pos, rules: VersionRules) -> bool {
    let blk = get_block(blocks, pos);
    let is_chest = matches!(
        blk,
        Block::Container {
            kind: ContainerKind::Chest | ContainerKind::CopperChest,
            ..
        }
    ) || matches!(blk, Block::Custom { id, .. } if matches!(id.as_str(), "chest" | "trapped_chest" | "copper_chest") || id.ends_with("_copper_chest"));
    if !is_chest {
        return false;
    }
    if get_block(blocks, pos.offset(Dir::Up)).is_conductor_in(rules) {
        return true;
    }
    if let Some(partner) = double_chest_partner(blocks, pos) {
        if get_block(blocks, partner.offset(Dir::Up)).is_conductor_in(rules) {
            return true;
        }
    }
    false
}

fn block_analog_with_double_chest(
    blocks: &BTreeMap<Pos, Block>,
    inventories: Option<&BTreeMap<Pos, Inventory>>,
    pos: Pos,
    rules: VersionRules,
) -> Option<u8> {
    if is_chest_blocked(blocks, pos, rules) {
        return Some(0);
    }
    let blk = get_block(blocks, pos);
    if let Some(partner) = double_chest_partner(blocks, pos) {
        if let Some(invs) = inventories {
            let inv_a = invs.get(&pos);
            let inv_b = invs.get(&partner);
            if inv_a.is_some() || inv_b.is_some() {
                let empty = Inventory::new(27);
                return Some(double_chest_comparator_signal(
                    inv_a.unwrap_or(&empty),
                    inv_b.unwrap_or(&empty),
                ));
            }
        }
        // Fallback for untyped Double Chests using shorthand `items` counts (54 slots total!)
        if let (
            Block::Container { items: ia, signal: sa, .. },
            Block::Container { items: ib, signal: sb, .. },
        ) = (blk, get_block(blocks, partner))
        {
            if (*ia > 0 || *ib > 0) && *sa == 0 && *sb == 0 {
                return Some(container_items_to_signal(ia.saturating_add(*ib), 54));
            }
        }
    }
    blk.analog_output_with_inv(inventories.and_then(|m| m.get(&pos)))
}

pub fn comparator_rear_signal_full_v(
    blocks: &BTreeMap<Pos, Block>,
    inventories: Option<&BTreeMap<Pos, Inventory>>,
    entities: Option<&[Entity]>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
) -> u8 {
    let rear_dir = facing.opposite();
    let rear_pos = pos.offset(rear_dir);
    let rear_blk = get_block(blocks, rear_pos);

    if let Some(analog) = detector_rail_analog_signal(blocks, entities, rear_pos) {
        return analog;
    }
    if let Some(analog) = block_analog_with_double_chest(blocks, inventories, rear_pos, rules) {
        return analog;
    }

    let direct = diode_rear_signal_v(blocks, pos, facing, rules);
    if rear_blk.is_conductor_in(rules) {
        let can_read_through = if rules.comparator_through_solid_override_15 {
            direct < 15
        } else {
            true
        };
        if can_read_through {
            let behind_pos = rear_pos.offset(rear_dir);
            // Exact Mojang `ComparatorBlock.getItemFrame`: reads ONLY through a solid conductor at
            // `pos.relative(rear_dir, 2)` facing `rear_dir`, AND requires `frames.len() == 1`!
            let frame_sig = entities.and_then(|ents| {
                let mut found: Option<u8> = None;
                let mut count = 0usize;
                for e in ents {
                    if let EntityKind::ItemFrame {
                        facing: ff,
                        has_item,
                        rotation,
                        ..
                    } = &e.kind
                    {
                        if e.alive && e.block_pos() == behind_pos && *ff == rear_dir {
                            count += 1;
                            if count == 1 {
                                found = Some(if *has_item { 1 + (*rotation % 8) } else { 0 });
                            } else {
                                return None;
                            }
                        }
                    }
                }
                if count == 1 { found } else { None }
            });
            let blk_sig = detector_rail_analog_signal(blocks, entities, behind_pos)
                .or_else(|| block_analog_with_double_chest(blocks, inventories, behind_pos, rules));
            // Exact Mojang ComparatorBlock.getInputSignal: block analog output takes precedence over ItemFrame!
            if let Some(sig) = blk_sig.or(frame_sig) {
                return sig;
            }
        }
    }
    direct
}

pub fn comparator_rear_signal_inv_v(
    blocks: &BTreeMap<Pos, Block>,
    inventories: Option<&BTreeMap<Pos, Inventory>>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
) -> u8 {
    comparator_rear_signal_full_v(blocks, inventories, None, pos, facing, rules)
}

pub fn comparator_rear_signal_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
) -> u8 {
    comparator_rear_signal_inv_v(blocks, None, pos, facing, rules)
}

pub fn comparator_side_signal_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
) -> u8 {
    let mut best = 0u8;
    for side_dir in [facing.rotate_ccw(), facing.rotate_cw()] {
        let side_pos = pos.offset(side_dir);
        let p = match get_block(blocks, side_pos) {
            Block::Dust { power, .. } => *power,
            // Live-verified: Java 1.9+ accepts RedstoneBlock on Comparator side; Java 1.5-1.8 & Bedrock ignore it!
            Block::RedstoneBlock if rules.comparator_side_redstone_block => 15,
            Block::Repeater {
                facing: f2,
                powered: true,
                ..
            } if *f2 == side_dir.opposite() => 15,
            Block::Comparator {
                facing: f2,
                output,
                ..
            } if *f2 == side_dir.opposite() => *output,
            Block::Custom { id, props, .. } if id == "redstone_wire" => {
                props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
            }
            Block::Custom { id, .. }
                if id == "redstone_block" && rules.comparator_side_redstone_block =>
            {
                15
            }
            Block::Custom { id, props, .. } if id == "repeater" => {
                let f2 = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
                let pow = props.get("powered").map(String::as_str) == Some("true");
                if pow && f2 == side_dir.opposite() { 15 } else { 0 }
            }
            Block::Custom { id, props, .. } if id == "comparator" => {
                let f2 = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
                if f2 == side_dir.opposite() {
                    props.get("output").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
                } else {
                    0
                }
            }
            _ => 0,
        };
        best = best.max(p);
    }
    best
}

pub fn comparator_side_signal(blocks: &BTreeMap<Pos, Block>, pos: Pos, facing: Dir) -> u8 {
    comparator_side_signal_v(blocks, pos, facing, MinecraftVersion::Java1_21.rules())
}

pub fn comparator_desired_output_full_v(
    blocks: &BTreeMap<Pos, Block>,
    inventories: Option<&BTreeMap<Pos, Inventory>>,
    entities: Option<&[Entity]>,
    pos: Pos,
    facing: Dir,
    mode: ComparatorMode,
    rules: VersionRules,
) -> u8 {
    let rear = comparator_rear_signal_full_v(blocks, inventories, entities, pos, facing, rules);
    let side = comparator_side_signal_v(blocks, pos, facing, rules);
    match mode {
        ComparatorMode::Compare => {
            if rear >= side {
                rear
            } else {
                0
            }
        }
        ComparatorMode::Subtract => rear.saturating_sub(side),
    }
}

/// Wave 19 Perf P0.3: L1-resident `FastCell` comparator evaluation avoiding BTreeMap lookups on sides,
/// non-container rears, and skipping entity scans when `has_minecart`/`has_item_frame` are false!
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn comparator_desired_output_fast(
    view: FastBlockView<'_>,
    inventories: Option<&BTreeMap<Pos, Inventory>>,
    entities: Option<&[Entity]>,
    has_minecart: bool,
    has_item_frame: bool,
    dust_masks: &PointingCache,
    pos: Pos,
    facing: Dir,
    mode: ComparatorMode,
) -> u8 {
    if !view.grid_valid {
        return comparator_desired_output_full_v(
            view.blocks,
            inventories,
            entities,
            pos,
            facing,
            mode,
            view.rules,
        );
    }

    let rear_dir = facing.opposite();
    let rear_pos = pos.offset(rear_dir);
    let rear_c = view.cell(rear_pos);
    let rtag = rear_c.tag();

    let rear = if rtag == FC_RAIL && rear_c.sub() == 2 && has_minecart {
        if let Some(a) = detector_rail_analog_signal(view.blocks, entities, rear_pos) {
            a
        } else {
            diode_rear_signal_fast(view, pos, facing, dust_masks)
        }
    } else if rtag == FC_BULB {
        if rear_c.b0() { 15 } else { 0 }
    } else if rear_c.has_analog() {
        if let Some(a) = block_analog_with_double_chest(view.blocks, inventories, rear_pos, view.rules) {
            a
        } else {
            diode_rear_signal_fast(view, pos, facing, dust_masks)
        }
    } else {
        let direct = diode_rear_signal_fast(view, pos, facing, dust_masks);
        if rear_c.is_conductor()
            && (!view.rules.comparator_through_solid_override_15 || direct < 15)
        {
            let behind_pos = rear_pos.offset(rear_dir);
            let behind_c = view.cell(behind_pos);
            let btag = behind_c.tag();
            let blk_sig = if btag == FC_RAIL && behind_c.sub() == 2 && has_minecart {
                detector_rail_analog_signal(view.blocks, entities, behind_pos)
            } else if btag == FC_BULB {
                Some(if behind_c.b0() { 15 } else { 0 })
            } else if behind_c.has_analog() {
                block_analog_with_double_chest(view.blocks, inventories, behind_pos, view.rules)
            } else {
                None
            };
            if let Some(sig) = blk_sig {
                sig
            } else if has_item_frame {
                let frame_sig = entities.and_then(|ents| {
                    let mut found: Option<u8> = None;
                    let mut count = 0usize;
                    for e in ents {
                        if let EntityKind::ItemFrame {
                            facing: ff,
                            has_item,
                            rotation,
                            ..
                        } = &e.kind
                        {
                            if e.alive && e.block_pos() == behind_pos && *ff == rear_dir {
                                count += 1;
                                if count == 1 {
                                    found = Some(if *has_item { 1 + (*rotation % 8) } else { 0 });
                                } else {
                                    return None;
                                }
                            }
                        }
                    }
                    if count == 1 { found } else { None }
                });
                frame_sig.unwrap_or(direct)
            } else {
                direct
            }
        } else {
            direct
        }
    };

    // Fast-grid side signal (zero BTreeMap lookups unless FC_FALLBACK!)
    let mut side = 0u8;
    for side_dir in [facing.rotate_ccw(), facing.rotate_cw()] {
        let side_pos = pos.offset(side_dir);
        let sc = view.cell(side_pos);
        let p = match sc.tag() {
            FC_AIR | FC_STATIC => 0,
            FC_DUST => sc.sig(),
            FC_RBLOCK if view.rules.comparator_side_redstone_block => 15,
            FC_REPEATER if sc.b0() && sc.dir() == side_dir.opposite() => 15,
            FC_COMPARATOR if sc.dir() == side_dir.opposite() => sc.sig(),
            FC_FALLBACK => match get_block(view.blocks, side_pos) {
                Block::Custom { id, props, .. } if id == "redstone_wire" => {
                    props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
                }
                Block::Custom { id, .. }
                    if id == "redstone_block" && view.rules.comparator_side_redstone_block =>
                {
                    15
                }
                Block::Custom { id, props, .. } if id == "repeater" => {
                    let f2 = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
                    let pow = props.get("powered").map(String::as_str) == Some("true");
                    if pow && f2 == side_dir.opposite() { 15 } else { 0 }
                }
                Block::Custom { id, props, .. } if id == "comparator" => {
                    let f2 = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
                    if f2 == side_dir.opposite() {
                        props.get("output").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
                    } else {
                        0
                    }
                }
                _ => 0,
            },
            _ => 0,
        };
        if p > side {
            side = p;
        }
    }

    match mode {
        ComparatorMode::Compare => {
            if rear >= side {
                rear
            } else {
                0
            }
        }
        ComparatorMode::Subtract => rear.saturating_sub(side),
    }
}

pub fn comparator_desired_output_inv_v(
    blocks: &BTreeMap<Pos, Block>,
    inventories: Option<&BTreeMap<Pos, Inventory>>,
    pos: Pos,
    facing: Dir,
    mode: ComparatorMode,
    rules: VersionRules,
) -> u8 {
    comparator_desired_output_full_v(blocks, inventories, None, pos, facing, mode, rules)
}

pub fn comparator_desired_output_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    mode: ComparatorMode,
    rules: VersionRules,
) -> u8 {
    comparator_desired_output_inv_v(blocks, None, pos, facing, mode, rules)
}

pub fn recompute_all_rails_v(blocks: &mut BTreeMap<Pos, Block>, rules: VersionRules) -> Vec<Pos> {
    recompute_all_rails_ordered_v(blocks, rules, &[])
}

/// Exact Mojang Java rail power & propagation-wave update order!
/// Computes powered state for all Powered/Activator rails (up to 8 blocks from source) AND emits
/// changed rail positions in exact BFS wave order starting from `trigger_sources` so left-to-right
/// vs right-to-left rail-line update order (0-tick generators, instant lines) matches Vanilla Java!
pub fn recompute_all_rails_ordered_v(
    blocks: &mut BTreeMap<Pos, Block>,
    rules: VersionRules,
    trigger_sources: &[Pos],
) -> Vec<Pos> {
    let rail_positions: Vec<(Pos, RailKind, RailAxis)> = blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Rail { kind, axis, .. }
                if matches!(kind, RailKind::Powered | RailKind::Activator) =>
            {
                Some((p, *kind, *axis))
            }
            _ => None,
        })
        .collect();
    recompute_all_rails_ordered_cached_v(blocks, rules, trigger_sources, &rail_positions, None)
}

/// Fast cached-rail solver with zero-allocation stack `u64` bitmasks for `<= 64` rails!
pub fn recompute_all_rails_ordered_cached_v(
    blocks: &mut BTreeMap<Pos, Block>,
    rules: VersionRules,
    trigger_sources: &[Pos],
    rail_positions: &[(Pos, RailKind, RailAxis)],
    pointing_masks: Option<&PointingCache>,
) -> Vec<Pos> {
    recompute_all_rails_ordered_fast_v(
        blocks,
        None,
        false,
        rules,
        trigger_sources,
        rail_positions,
        pointing_masks,
        None,
    )
}

/// Cache-line-packed powered/activator rail descriptor with inline `u64` reach & adjacency masks
/// plus precomputed `fast_idx` into `fast_grid`!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CachedPoweredRail {
    pub pos: Pos,
    pub kind: RailKind,
    pub axis: RailAxis,
    pub fast_idx: u32,
    pub reach_mask: u64,
    pub adj_mask: u64,
}

/// Precompute static 8-block reachability & 1-step adjacency `u64` bitmasks in-place for `<= 64` rails!
pub fn precompute_rail_masks_inplace(rails: &mut [CachedPoweredRail]) {
    let n = rails.len();
    if n == 0 || n > 64 {
        return;
    }
    for i in 0..n {
        let start = rails[i].pos;
        let kind = rails[i].kind;
        let axis = rails[i].axis;
        let mut rmask = 1u64 << i;
        let mut amask = 0u64;
        for dir in axis.dirs() {
            let mut cur = start;
            for step in 1..=8 {
                let base_next = cur.offset(dir);
                let mut found: Option<(usize, Pos)> = None;
                for dy in [0, 1, -1] {
                    let cand = base_next.add(0, dy, 0);
                    for (j, rj) in rails.iter().enumerate() {
                        if rj.pos == cand && rj.kind == kind && axis.is_same_powered_line(rj.axis) {
                            found = Some((j, cand));
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                if let Some((j, next_p)) = found {
                    rmask |= 1u64 << j;
                    if step == 1 {
                        amask |= 1u64 << j;
                    }
                    cur = next_p;
                } else {
                    break;
                }
            }
        }
        rails[i].reach_mask = rmask;
        rails[i].adj_mask = amask;
    }
}

/// Zero-allocation powered/activator rail recomputation using inline `CachedPoweredRail` masks,
/// incremental `direct_mask` caching (only re-evaluates rails within Manhattan distance <= 2 of
/// `trigger_sources`!), and L1 `FC_RAIL` guard in trigger-source discovery!
#[allow(clippy::too_many_arguments)]
pub fn recompute_all_rails_ordered_rails_v(
    blocks: &mut BTreeMap<Pos, Block>,
    mut fast_grid: Option<&mut DenseGrid3D<FastCell>>,
    fast_grid_valid: bool,
    rules: VersionRules,
    trigger_sources: &[Pos],
    rails: &[CachedPoweredRail],
    pointing_masks: Option<&PointingCache>,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
    cached_direct_mask: Option<(&mut u64, &mut bool)>,
    out: &mut Vec<Pos>,
) {
    out.clear();
    let n_rails = rails.len();
    if n_rails == 0 {
        return;
    }
    if n_rails <= 64 {
        let incremental = !trigger_sources.is_empty()
            && matches!(cached_direct_mask, Some((_, ref valid)) if **valid);
        let mut direct_mask = if incremental {
            match cached_direct_mask {
                Some((ref m, _)) => **m,
                None => 0u64,
            }
        } else {
            0u64
        };
        let prev_direct_mask = direct_mask;
        for (i, r) in rails.iter().enumerate() {
            if incremental {
                let mut near = false;
                for &s in trigger_sources {
                    let dist = (r.pos.x - s.x).abs() + (r.pos.y - s.y).abs() + (r.pos.z - s.z).abs();
                    if dist <= 2 {
                        near = true;
                        break;
                    }
                }
                if !near {
                    continue;
                }
            }
            let pw = match (fast_grid.as_deref(), fast_grid_valid, pointing_masks) {
                (Some(g), true, Some(pm)) => {
                    component_power_fast(FastBlockView::new(g, blocks, true, rules), r.pos, None, pm)
                }
                (_, _, Some(pm)) => component_power_cached(blocks, r.pos, None, rules, pm),
                _ => component_power_v(blocks, r.pos, None, rules),
            };
            if pw > 0 {
                direct_mask |= 1u64 << i;
            } else {
                direct_mask &= !(1u64 << i);
            }
        }
        if let Some((m, valid)) = cached_direct_mask {
            *m = direct_mask;
            *valid = true;
        }
        // Wave 19 Perf P0.5: When incremental direct_mask is unchanged, final_mask and every rail state are guaranteed unchanged!
        if incremental && direct_mask == prev_direct_mask {
            return;
        }
        let mut final_mask = direct_mask;
        let mut dm = direct_mask;
        while dm != 0 {
            let i = dm.trailing_zeros() as usize;
            dm &= dm - 1;
            final_mask |= rails[i].reach_mask;
        }
        let mut changed_mask = 0u64;
        let mut changed_count = 0usize;
        let mut single_pos = Pos::new(0, 0, 0);
        // Wave 18 P5.1: Direct fast_idx slice guard eliminating Option wrapping per rail!
        let fg_len = if fast_grid_valid {
            fast_grid.as_deref().map_or(0, |g| g.len())
        } else {
            0
        };
        for (i, r) in rails.iter().enumerate() {
            let want = ((final_mask >> i) & 1) != 0;
            if fg_len > 0 {
                if let Some(g) = fast_grid.as_deref() {
                    let fidx = r.fast_idx as usize;
                    let c = if fidx < fg_len {
                        g.get_idx_copy(fidx)
                    } else {
                        g.get(r.pos).copied().unwrap_or(FastCell::AIR)
                    };
                    if c.tag() == FC_RAIL && c.b0() == want {
                        continue;
                    }
                }
            }
            if let Some(Block::Rail { powered, .. }) = blocks.get_mut(&r.pos) {
                if *powered != want {
                    if let Some(dmap) = dirty_orig.as_deref_mut() {
                        dmap.entry(r.pos).or_insert(Some(Block::Rail {
                            kind: r.kind,
                            axis: r.axis,
                            powered: *powered,
                        }));
                    }
                    *powered = want;
                    if let Some(g) = fast_grid.as_deref_mut() {
                        let fidx = r.fast_idx as usize;
                        if fidx < fg_len {
                            let cell = g.get_idx_mut(fidx);
                            *cell = cell.with_b0(want);
                        } else if let Some(cell) = g.get_mut(r.pos) {
                            *cell = cell.with_b0(want);
                        }
                    }
                    changed_mask |= 1u64 << i;
                    changed_count += 1;
                    single_pos = r.pos;
                }
            }
        }
        if changed_count == 0 {
            return;
        }
        if changed_count == 1 {
            out.push(single_pos);
            return;
        }

        let mut visited_mask = 0u64;
        let mut queue = [0usize; 64];
        let mut qh = 0usize;
        let mut qt = 0usize;

        let find_changed = |pos: Pos| -> Option<usize> {
            if fast_grid_valid {
                if let Some(g) = fast_grid.as_deref() {
                    if g.get(pos).map_or(true, |c| c.tag() != FC_RAIL) {
                        return None;
                    }
                }
            }
            let mut cm = changed_mask;
            while cm != 0 {
                let idx = cm.trailing_zeros() as usize;
                cm &= cm - 1;
                if rails[idx].pos == pos {
                    return Some(idx);
                }
            }
            None
        };

        let is_cond = |pos: Pos| -> bool {
            if let (Some(g), true) = (fast_grid.as_deref(), fast_grid_valid) {
                g.get(pos).copied().unwrap_or(FastCell::AIR).is_conductor()
            } else {
                get_block(blocks, pos).is_conductor_in(rules)
            }
        };

        for &src in trigger_sources {
            if let Some(idx) = find_changed(src) {
                if (visited_mask & (1u64 << idx)) == 0 {
                    visited_mask |= 1u64 << idx;
                    queue[qt] = idx;
                    qt += 1;
                }
            }
            for d in Dir::UPDATE_ORDER {
                let n1 = src.offset(d);
                if let Some(idx) = find_changed(n1) {
                    if (visited_mask & (1u64 << idx)) == 0 {
                        visited_mask |= 1u64 << idx;
                        queue[qt] = idx;
                        qt += 1;
                    }
                }
                if is_cond(n1) {
                    for d2 in Dir::UPDATE_ORDER {
                        let n2 = n1.offset(d2);
                        if let Some(idx) = find_changed(n2) {
                            if (visited_mask & (1u64 << idx)) == 0 {
                                visited_mask |= 1u64 << idx;
                                queue[qt] = idx;
                                qt += 1;
                            }
                        }
                    }
                }
            }
        }

        let mut dm2 = changed_mask & direct_mask & !visited_mask;
        while dm2 != 0 {
            let idx = dm2.trailing_zeros() as usize;
            dm2 &= dm2 - 1;
            visited_mask |= 1u64 << idx;
            queue[qt] = idx;
            qt += 1;
        }

        loop {
            while qh < qt {
                let cur_idx = queue[qh];
                qh += 1;
                out.push(rails[cur_idx].pos);
                let mut nbrs = rails[cur_idx].adj_mask & changed_mask & !visited_mask;
                while nbrs != 0 {
                    let j = nbrs.trailing_zeros() as usize;
                    nbrs &= nbrs - 1;
                    visited_mask |= 1u64 << j;
                    queue[qt] = j;
                    qt += 1;
                }
            }
            let rem = changed_mask & !visited_mask;
            if rem == 0 {
                break;
            }
            let idx = rem.trailing_zeros() as usize;
            visited_mask |= 1u64 << idx;
            queue[qt] = idx;
            qt += 1;
        }
        return;
    }

    let tuples: Vec<(Pos, RailKind, RailAxis)> = rails.iter().map(|r| (r.pos, r.kind, r.axis)).collect();
    recompute_all_rails_ordered_precomp_v(
        blocks,
        fast_grid,
        fast_grid_valid,
        rules,
        trigger_sources,
        &tuples,
        None,
        None,
        pointing_masks,
        dirty_orig,
        out,
    );
}

/// Precompute static 8-block reachability & 1-step adjacency `u64` bitmasks for `<= 64` powered/activator rails!
pub fn precompute_rail_masks(rail_positions: &[(Pos, RailKind, RailAxis)]) -> ([u64; 64], [u64; 64]) {
    let mut reach = [0u64; 64];
    let mut adj = [0u64; 64];
    let n = rail_positions.len();
    if n == 0 || n > 64 {
        return (reach, adj);
    }
    let find_rail_idx = |cand: Pos, kind: RailKind, axis: RailAxis| -> Option<usize> {
        for (j, &(rp, rk, ra)) in rail_positions.iter().enumerate() {
            if rp == cand && rk == kind && axis.is_same_powered_line(ra) {
                return Some(j);
            }
        }
        None
    };
    for (i, &(start, kind, axis)) in rail_positions.iter().enumerate() {
        let mut rmask = 1u64 << i;
        let mut amask = 0u64;
        for dir in axis.dirs() {
            let mut cur = start;
            for step in 1..=8 {
                let base_next = cur.offset(dir);
                let mut found: Option<(usize, Pos)> = None;
                for dy in [0, 1, -1] {
                    let cand = base_next.add(0, dy, 0);
                    if let Some(j) = find_rail_idx(cand, kind, axis) {
                        found = Some((j, cand));
                        break;
                    }
                }
                if let Some((j, next_p)) = found {
                    rmask |= 1u64 << j;
                    if step == 1 {
                        amask |= 1u64 << j;
                    }
                    cur = next_p;
                } else {
                    break;
                }
            }
        }
        reach[i] = rmask;
        adj[i] = amask;
    }
    (reach, adj)
}

#[allow(clippy::too_many_arguments)]
pub fn recompute_all_rails_ordered_fast_v(
    blocks: &mut BTreeMap<Pos, Block>,
    fast_grid: Option<&mut DenseGrid3D<FastCell>>,
    fast_grid_valid: bool,
    rules: VersionRules,
    trigger_sources: &[Pos],
    rail_positions: &[(Pos, RailKind, RailAxis)],
    pointing_masks: Option<&PointingCache>,
    dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> Vec<Pos> {
    let mut out = Vec::new();
    recompute_all_rails_ordered_precomp_v(
        blocks,
        fast_grid,
        fast_grid_valid,
        rules,
        trigger_sources,
        rail_positions,
        None,
        None,
        pointing_masks,
        dirty_orig,
        &mut out,
    );
    out
}

#[allow(clippy::too_many_arguments)]
pub fn recompute_all_rails_ordered_precomp_v(
    blocks: &mut BTreeMap<Pos, Block>,
    mut fast_grid: Option<&mut DenseGrid3D<FastCell>>,
    fast_grid_valid: bool,
    rules: VersionRules,
    trigger_sources: &[Pos],
    rail_positions: &[(Pos, RailKind, RailAxis)],
    rail_reach_mask: Option<&[u64; 64]>,
    rail_adj_mask: Option<&[u64; 64]>,
    pointing_masks: Option<&PointingCache>,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
    out: &mut Vec<Pos>,
) {
    out.clear();
    if rail_positions.is_empty() {
        return;
    }

    let n_rails = rail_positions.len();

    // Fast path: <= 64 powered/activator rails -> 100% stack `u64` bitmasks, ZERO heap allocations!
    if n_rails <= 64 {
        let mut direct_mask = 0u64;
        for (i, &(p, _, _)) in rail_positions.iter().enumerate() {
            let pw = match (fast_grid.as_deref(), fast_grid_valid, pointing_masks) {
                (Some(g), true, Some(pm)) => {
                    component_power_fast(FastBlockView::new(g, blocks, true, rules), p, None, pm)
                }
                (_, _, Some(pm)) => component_power_cached(blocks, p, None, rules, pm),
                _ => component_power_v(blocks, p, None, rules),
            };
            if pw > 0 {
                direct_mask |= 1u64 << i;
            }
        }

        let mut final_mask = direct_mask;
        if let Some(rmasks) = rail_reach_mask {
            let mut dm = direct_mask;
            while dm != 0 {
                let i = dm.trailing_zeros() as usize;
                dm &= dm - 1;
                final_mask |= rmasks[i];
            }
        } else {
            let find_rail_idx = |cand: Pos, kind: RailKind, axis: RailAxis| -> Option<usize> {
                for (j, &(rp, rk, ra)) in rail_positions.iter().enumerate() {
                    if rp == cand && rk == kind && axis.is_same_powered_line(ra) {
                        return Some(j);
                    }
                }
                None
            };

            let mut dm = direct_mask;
            while dm != 0 {
                let i = dm.trailing_zeros() as usize;
                dm &= dm - 1;
                let (start, kind, axis) = rail_positions[i];
                for dir in axis.dirs() {
                    let mut cur = start;
                    for _step in 1..=8 {
                        let base_next = cur.offset(dir);
                        let mut found: Option<(usize, Pos)> = None;
                        for dy in [0, 1, -1] {
                            let cand = base_next.add(0, dy, 0);
                            if let Some(j) = find_rail_idx(cand, kind, axis) {
                                found = Some((j, cand));
                                break;
                            }
                        }
                        if let Some((j, next_p)) = found {
                            final_mask |= 1u64 << j;
                            cur = next_p;
                        } else {
                            break;
                        }
                    }
                }
            }
        }

        let mut changed_mask = 0u64;
        let mut changed_count = 0usize;
        let mut single_pos = Pos::new(0, 0, 0);
        for (i, &(p, kind, axis)) in rail_positions.iter().enumerate() {
            let want = ((final_mask >> i) & 1) != 0;
            // Fast skip via L1 `FastCell` bit `b0` when rail powered state is unchanged!
            if fast_grid_valid {
                if let Some(g) = fast_grid.as_deref() {
                    if let Some(&c) = g.get(p) {
                        if c.tag() == FC_RAIL && c.b0() == want {
                            continue;
                        }
                    }
                }
            }
            if let Some(Block::Rail { powered, .. }) = blocks.get_mut(&p) {
                if *powered != want {
                    if let Some(dmap) = dirty_orig.as_deref_mut() {
                        dmap.entry(p).or_insert(Some(Block::Rail {
                            kind,
                            axis,
                            powered: *powered,
                        }));
                    }
                    *powered = want;
                    if let Some(g) = fast_grid.as_deref_mut() {
                        if let Some(cell) = g.get_mut(p) {
                            *cell = cell.with_b0(want);
                        }
                    }
                    changed_mask |= 1u64 << i;
                    changed_count += 1;
                    single_pos = p;
                }
            }
        }
        if changed_count == 0 {
            return;
        }
        if changed_count == 1 {
            out.push(single_pos);
            return;
        }

        let mut visited_mask = 0u64;
        let mut queue = [0usize; 64];
        let mut qh = 0usize;
        let mut qt = 0usize;

        let find_changed = |pos: Pos| -> Option<usize> {
            let mut cm = changed_mask;
            while cm != 0 {
                let idx = cm.trailing_zeros() as usize;
                cm &= cm - 1;
                if rail_positions[idx].0 == pos {
                    return Some(idx);
                }
            }
            None
        };

        let is_cond = |pos: Pos| -> bool {
            if let (Some(g), true) = (fast_grid.as_deref(), fast_grid_valid) {
                g.get(pos).copied().unwrap_or(FastCell::AIR).is_conductor()
            } else {
                get_block(blocks, pos).is_conductor_in(rules)
            }
        };

        for &src in trigger_sources {
            if let Some(idx) = find_changed(src) {
                if (visited_mask & (1u64 << idx)) == 0 {
                    visited_mask |= 1u64 << idx;
                    queue[qt] = idx;
                    qt += 1;
                }
            }
            for d in Dir::UPDATE_ORDER {
                let n1 = src.offset(d);
                if let Some(idx) = find_changed(n1) {
                    if (visited_mask & (1u64 << idx)) == 0 {
                        visited_mask |= 1u64 << idx;
                        queue[qt] = idx;
                        qt += 1;
                    }
                }
                if is_cond(n1) {
                    for d2 in Dir::UPDATE_ORDER {
                        let n2 = n1.offset(d2);
                        if let Some(idx) = find_changed(n2) {
                            if (visited_mask & (1u64 << idx)) == 0 {
                                visited_mask |= 1u64 << idx;
                                queue[qt] = idx;
                                qt += 1;
                            }
                        }
                    }
                }
            }
        }

        let mut dm2 = changed_mask & direct_mask & !visited_mask;
        while dm2 != 0 {
            let idx = dm2.trailing_zeros() as usize;
            dm2 &= dm2 - 1;
            visited_mask |= 1u64 << idx;
            queue[qt] = idx;
            qt += 1;
        }

        loop {
            while qh < qt {
                let cur_idx = queue[qh];
                qh += 1;
                let (cur, kind, axis) = rail_positions[cur_idx];
                out.push(cur);
                if let Some(amasks) = rail_adj_mask {
                    let mut nbrs = amasks[cur_idx] & changed_mask & !visited_mask;
                    while nbrs != 0 {
                        let j = nbrs.trailing_zeros() as usize;
                        nbrs &= nbrs - 1;
                        visited_mask |= 1u64 << j;
                        queue[qt] = j;
                        qt += 1;
                    }
                } else {
                    for dir in axis.dirs() {
                        let base = cur.offset(dir);
                        for dy in [0, 1, -1] {
                            let cand = base.add(0, dy, 0);
                            let mut rem = changed_mask & !visited_mask;
                            while rem != 0 {
                                let j = rem.trailing_zeros() as usize;
                                rem &= rem - 1;
                                let (rp, rk, ra) = rail_positions[j];
                                if rp == cand && rk == kind && axis.is_same_powered_line(ra) {
                                    visited_mask |= 1u64 << j;
                                    queue[qt] = j;
                                    qt += 1;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            let rem = changed_mask & !visited_mask;
            if rem == 0 {
                break;
            }
            let idx = rem.trailing_zeros() as usize;
            visited_mask |= 1u64 << idx;
            queue[qt] = idx;
            qt += 1;
        }
        return;
    }

    let mut direct_powered: FastSet<Pos> = fast_set_with_capacity(n_rails);
    for &(p, _, _) in rail_positions {
        let pw = if let Some(pm) = pointing_masks {
            component_power_cached(blocks, p, None, rules, pm)
        } else {
            component_power_v(blocks, p, None, rules)
        };
        if pw > 0 {
            direct_powered.insert(p);
        }
    }

    let mut final_powered: FastSet<Pos> = direct_powered.clone();
    for &(start, kind, axis) in rail_positions {
        if !direct_powered.contains(&start) {
            continue;
        }
        for dir in axis.dirs() {
            let mut cur = start;
            for _step in 1..=8 {
                let base_next = cur.offset(dir);
                let mut found = None;
                for dy in [0, 1, -1] {
                    let cand = base_next.add(0, dy, 0);
                    if let Block::Rail {
                        kind: k2,
                        axis: a2,
                        ..
                    } = get_block(blocks, cand)
                    {
                        if *k2 == kind && axis.is_same_powered_line(*a2) {
                            found = Some(cand);
                            break;
                        }
                    }
                }
                if let Some(next_p) = found {
                    final_powered.insert(next_p);
                    cur = next_p;
                } else {
                    break;
                }
            }
        }
    }

    let mut changed_meta: FastMap<Pos, (RailKind, RailAxis)> = fast_map_with_capacity(n_rails);
    let mut changed_keys: Vec<Pos> = Vec::new();
    for &(p, kind, axis) in rail_positions {
        let want = final_powered.contains(&p);
        if let Some(Block::Rail { powered, .. }) = blocks.get_mut(&p) {
            if *powered != want {
                if let Some(dmap) = dirty_orig.as_deref_mut() {
                    dmap.entry(p).or_insert(Some(Block::Rail {
                        kind,
                        axis,
                        powered: *powered,
                    }));
                }
                *powered = want;
                if let Some(g) = fast_grid.as_deref_mut() {
                    g.set_if_in_bounds(
                        p,
                        FastCell::from_block(&Block::Rail { kind, axis, powered: want }, rules),
                    );
                }
                changed_meta.insert(p, (kind, axis));
                changed_keys.push(p);
            }
        }
    }
    if changed_keys.len() <= 1 {
        out.extend(changed_keys);
        return;
    }

    // Order changed rails in exact BFS propagation wave starting from `trigger_sources`!
    out.reserve(changed_keys.len());
    let mut visited: FastSet<Pos> = fast_set_with_capacity(changed_keys.len());
    let mut queue: VecDeque<Pos> = VecDeque::with_capacity(changed_keys.len());

    // 1. Seed rails directly at or adjacent to `trigger_sources` (in exact trigger order + Mojang W-E-D-U-N-S)
    for &src in trigger_sources {
        if changed_meta.contains_key(&src) && visited.insert(src) {
            queue.push_back(src);
        }
        for d in Dir::UPDATE_ORDER {
            let n1 = src.offset(d);
            if changed_meta.contains_key(&n1) && visited.insert(n1) {
                queue.push_back(n1);
            }
            if get_block(blocks, n1).is_conductor_in(rules) {
                for d2 in Dir::UPDATE_ORDER {
                    let n2 = n1.offset(d2);
                    if changed_meta.contains_key(&n2) && visited.insert(n2) {
                        queue.push_back(n2);
                    }
                }
            }
        }
    }
    // 2. Also seed any directly-powered changed rails not yet queued
    for &p in &changed_keys {
        if direct_powered.contains(&p) && visited.insert(p) {
            queue.push_back(p);
        }
    }

    let drain_bfs = |queue: &mut VecDeque<Pos>,
                     visited: &mut FastSet<Pos>,
                     ordered: &mut Vec<Pos>,
                     changed_meta: &FastMap<Pos, (RailKind, RailAxis)>| {
        while let Some(cur) = queue.pop_front() {
            ordered.push(cur);
            if let Some(&(kind, axis)) = changed_meta.get(&cur) {
                for dir in axis.dirs() {
                    let base = cur.offset(dir);
                    for dy in [0, 1, -1] {
                        let cand = base.add(0, dy, 0);
                        if let Some(&(k2, a2)) = changed_meta.get(&cand) {
                            if k2 == kind && axis.is_same_powered_line(a2) && visited.insert(cand) {
                                queue.push_back(cand);
                            }
                        }
                    }
                }
            }
        }
    };

    drain_bfs(&mut queue, &mut visited, out, &changed_meta);
    // 3. Drain any disconnected changed rails remaining
    for &p in &changed_keys {
        if visited.insert(p) {
            queue.push_back(p);
            drain_bfs(&mut queue, &mut visited, out, &changed_meta);
        }
    }
}

/// Mojang `RailState.place` T-junction Normal rail shape switching:
/// Given a Normal rail with >= 3 horizontal rail neighbors, flips between its unpowered
/// (S-E-W-N priority) and powered (N-E-W-S reverse priority) curved `RailAxis` when redstone power toggles!
#[allow(clippy::too_many_arguments)]
pub fn recompute_t_junction_rails_fast_v(
    blocks: &mut BTreeMap<Pos, Block>,
    mut fast_grid: Option<&mut DenseGrid3D<FastCell>>,
    fast_grid_valid: bool,
    rules: VersionRules,
    t_junctions: &[(Pos, RailAxis, RailAxis)],
    pointing_masks: &PointingCache,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> Vec<Pos> {
    if t_junctions.is_empty() {
        return Vec::new();
    }
    let mut changed = Vec::new();
    for &(pos, unpow_axis, pow_axis) in t_junctions {
        let want_pow = if let (Some(g), true) = (fast_grid.as_deref(), fast_grid_valid) {
            component_power_fast(FastBlockView::new(g, blocks, true, rules), pos, None, pointing_masks) > 0
        } else {
            component_power_cached(blocks, pos, None, rules, pointing_masks) > 0
        };
        let want_axis = if want_pow { pow_axis } else { unpow_axis };
        if let Some(Block::Rail {
            kind: RailKind::Normal,
            axis,
            powered,
        }) = blocks.get_mut(&pos)
        {
            if *axis != want_axis || *powered != want_pow {
                if let Some(dmap) = dirty_orig.as_deref_mut() {
                    dmap.entry(pos).or_insert(Some(Block::Rail {
                        kind: RailKind::Normal,
                        axis: *axis,
                        powered: *powered,
                    }));
                }
                *axis = want_axis;
                *powered = want_pow;
                if let Some(g) = fast_grid.as_deref_mut() {
                    g.set_if_in_bounds(
                        pos,
                        FastCell::from_block(
                            &Block::Rail {
                                kind: RailKind::Normal,
                                axis: want_axis,
                                powered: want_pow,
                            },
                            rules,
                        ),
                    );
                }
                changed.push(pos);
            }
        }
    }
    changed
}

/// Detect `(unpowered_curve, powered_curve)` for a Normal rail at `pos` if it forms a T-junction (>= 3 rail neighbors).
pub fn detect_t_junction_axes(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> Option<(RailAxis, RailAxis)> {
    let has_rail = |d: Dir| -> bool {
        let base = pos.offset(d);
        [-1, 0, 1].iter().any(|&dy| matches!(get_block(blocks, base.add(0, dy, 0)), Block::Rail { .. }))
    };
    let n = has_rail(Dir::North);
    let e = has_rail(Dir::East);
    let s = has_rail(Dir::South);
    let w = has_rail(Dir::West);
    let cnt = (n as u8) + (e as u8) + (s as u8) + (w as u8);
    if cnt < 3 {
        return None;
    }
    let unpow = if s && e {
        RailAxis::SouthEast
    } else if s && w {
        RailAxis::SouthWest
    } else if n && w {
        RailAxis::NorthWest
    } else {
        RailAxis::NorthEast
    };
    let pow = if n && e {
        RailAxis::NorthEast
    } else if n && w {
        RailAxis::NorthWest
    } else if s && w {
        RailAxis::SouthWest
    } else {
        RailAxis::SouthEast
    };
    if unpow != pow { Some((unpow, pow)) } else { None }
}

#[derive(Debug, Clone)]
pub struct PistonStructure {
    pub to_move_arr: [Pos; 12],
    pub to_move_len: u8,
    pub to_destroy_arr: [Pos; 12],
    pub to_destroy_len: u8,
    /// Overflow storage when a slime/honey sweep breaks > 12 blocks (zero heap alloc for <= 12!).
    pub to_destroy_extra: Vec<Pos>,
}

impl PistonStructure {
    #[inline]
    pub fn to_move(&self) -> &[Pos] {
        &self.to_move_arr[..self.to_move_len as usize]
    }
    #[inline]
    pub fn to_destroy(&self) -> &[Pos] {
        &self.to_destroy_arr[..self.to_destroy_len as usize]
    }
    #[inline]
    pub fn destroy_iter(&self) -> impl Iterator<Item = Pos> + '_ {
        self.to_destroy_arr[..self.to_destroy_len as usize]
            .iter()
            .copied()
            .chain(self.to_destroy_extra.iter().copied())
    }
    #[inline]
    pub fn destroy_count(&self) -> usize {
        self.to_destroy_len as usize + self.to_destroy_extra.len()
    }
    #[inline]
    fn push_destroy(&mut self, p: Pos) {
        let len = self.to_destroy_len as usize;
        if self.to_destroy_arr[..len].contains(&p) || self.to_destroy_extra.contains(&p) {
            return;
        }
        if len < 12 {
            self.to_destroy_arr[len] = p;
            self.to_destroy_len += 1;
        } else {
            self.to_destroy_extra.push(p);
        }
    }
}

/// Version-aware Piston Structure Resolver (12-block push limit, uncapped destroyed blocks, Slime/Honey separation,
/// Bedrock movable tile entities). Zero heap allocation for `<= 12` destroyed blocks!
pub fn resolve_piston_structure_v(
    blocks: &BTreeMap<Pos, Block>,
    piston_pos: Pos,
    move_dir: Dir,
    start_pos: Pos,
    rules: VersionRules,
) -> Option<PistonStructure> {
    let first_blk = get_block(blocks, start_pos);
    let mut out = PistonStructure {
        to_move_arr: [Pos::new(0, 0, 0); 12],
        to_move_len: 0,
        to_destroy_arr: [Pos::new(0, 0, 0); 12],
        to_destroy_len: 0,
        to_destroy_extra: Vec::new(),
    };
    if first_blk.is_air() {
        return Some(out);
    }
    if first_blk.breaks_when_pushed_in(rules) {
        out.push_destroy(start_pos);
        return Some(out);
    }
    if !first_blk.is_piston_movable_in(rules) {
        return None;
    }

    let mut to_move_len = 0usize;

    if !add_branch_line_stack_v(
        blocks,
        piston_pos,
        start_pos,
        move_dir,
        rules,
        &mut out,
        &mut to_move_len,
    ) {
        return None;
    }

    let mut q_head = 0usize;
    while q_head < to_move_len {
        let cur = out.to_move_arr[q_head];
        q_head += 1;
        let cur_blk = get_block(blocks, cur);
        if !cur_blk.is_sticky_block() {
            continue;
        }
        for d in Dir::ALL {
            let adj = cur.offset(d);
            if adj == piston_pos || out.to_move_arr[..to_move_len].contains(&adj) {
                continue;
            }
            let adj_blk = get_block(blocks, adj);
            if cur_blk.sticks_to_in(adj_blk, rules) {
                if !add_branch_line_stack_v(
                    blocks,
                    piston_pos,
                    adj,
                    move_dir,
                    rules,
                    &mut out,
                    &mut to_move_len,
                ) {
                    return None;
                }
            }
        }
    }

    out.to_move_len = to_move_len as u8;
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn add_branch_line_stack_v(
    blocks: &BTreeMap<Pos, Block>,
    piston_pos: Pos,
    origin: Pos,
    move_dir: Dir,
    rules: VersionRules,
    out: &mut PistonStructure,
    to_move_len: &mut usize,
) -> bool {
    let origin_blk = get_block(blocks, origin);
    if origin_blk.is_air() || out.to_move_arr[..*to_move_len].contains(&origin) || origin == piston_pos {
        return true;
    }
    if origin_blk.breaks_when_pushed_in(rules) {
        out.push_destroy(origin);
        return true;
    }
    if !origin_blk.is_piston_movable_in(rules) {
        return false;
    }

    let mut line = [Pos::new(0, 0, 0); 12];
    line[0] = origin;
    let mut line_len = 1usize;
    let mut back = origin;
    loop {
        let prev = back.offset(move_dir.opposite());
        if prev == piston_pos {
            break;
        }
        let back_blk = get_block(blocks, back);
        let prev_blk = get_block(blocks, prev);
        if !back_blk.is_sticky_block() || !back_blk.sticks_to_in(prev_blk, rules) {
            break;
        }
        if out.to_move_arr[..*to_move_len].contains(&prev) {
            break;
        }
        if *to_move_len + line_len >= 12 {
            return false;
        }
        line[line_len] = prev;
        line_len += 1;
        back = prev;
    }

    for idx in (0..line_len).rev() {
        let p = line[idx];
        if !out.to_move_arr[..*to_move_len].contains(&p) {
            if *to_move_len >= 12 {
                return false;
            }
            out.to_move_arr[*to_move_len] = p;
            *to_move_len += 1;
        }
    }

    let mut fwd = origin.offset(move_dir);
    loop {
        if fwd == piston_pos {
            return false;
        }
        if out.to_move_arr[..*to_move_len].contains(&fwd) {
            return true;
        }
        let blk = get_block(blocks, fwd);
        if blk.is_air() {
            return true;
        }
        if blk.breaks_when_pushed_in(rules) {
            out.push_destroy(fwd);
            return true;
        }
        if !blk.is_piston_movable_in(rules) {
            return false;
        }
        if *to_move_len >= 12 {
            return false;
        }
        out.to_move_arr[*to_move_len] = fwd;
        *to_move_len += 1;
        fwd = fwd.offset(move_dir);
    }
}

/// L1-resident zero-BTreeMap Piston Structure Resolver using `FastCell` bits 36..40!
pub fn resolve_piston_structure_fast(
    view: FastBlockView<'_>,
    piston_pos: Pos,
    move_dir: Dir,
    start_pos: Pos,
) -> Option<PistonStructure> {
    if !view.grid_valid {
        return resolve_piston_structure_v(view.blocks, piston_pos, move_dir, start_pos, view.rules);
    }
    let first_c = view.cell(start_pos);
    let mut out = PistonStructure {
        to_move_arr: [Pos::new(0, 0, 0); 12],
        to_move_len: 0,
        to_destroy_arr: [Pos::new(0, 0, 0); 12],
        to_destroy_len: 0,
        to_destroy_extra: Vec::new(),
    };
    if first_c.is_air() {
        return Some(out);
    }
    if first_c.breaks_when_pushed() {
        out.push_destroy(start_pos);
        return Some(out);
    }
    if !first_c.is_piston_movable() {
        return None;
    }

    let mut to_move_len = 0usize;
    if !add_branch_line_fast(view, piston_pos, start_pos, move_dir, &mut out, &mut to_move_len) {
        return None;
    }

    let mut q_head = 0usize;
    while q_head < to_move_len {
        let cur = out.to_move_arr[q_head];
        q_head += 1;
        let cur_c = view.cell(cur);
        if !cur_c.is_sticky_block() {
            continue;
        }
        for d in Dir::ALL {
            let adj = cur.offset(d);
            if adj == piston_pos || out.to_move_arr[..to_move_len].contains(&adj) {
                continue;
            }
            let adj_c = view.cell(adj);
            if cur_c.sticks_to(adj_c) {
                if !add_branch_line_fast(view, piston_pos, adj, move_dir, &mut out, &mut to_move_len) {
                    return None;
                }
            }
        }
    }

    out.to_move_len = to_move_len as u8;
    Some(out)
}

#[inline]
fn add_branch_line_fast(
    view: FastBlockView<'_>,
    piston_pos: Pos,
    origin: Pos,
    move_dir: Dir,
    out: &mut PistonStructure,
    to_move_len: &mut usize,
) -> bool {
    let origin_c = view.cell(origin);
    if origin_c.is_air() || out.to_move_arr[..*to_move_len].contains(&origin) || origin == piston_pos {
        return true;
    }
    if origin_c.breaks_when_pushed() {
        out.push_destroy(origin);
        return true;
    }
    if !origin_c.is_piston_movable() {
        return false;
    }

    let mut line = [Pos::new(0, 0, 0); 12];
    line[0] = origin;
    let mut line_len = 1usize;
    let mut back = origin;
    let mut back_c = origin_c;
    let opp_dir = move_dir.opposite();
    while back_c.is_sticky_block() {
        let prev = back.offset(opp_dir);
        if prev == piston_pos {
            break;
        }
        let prev_c = view.cell(prev);
        if !back_c.sticks_to(prev_c) {
            break;
        }
        if out.to_move_arr[..*to_move_len].contains(&prev) {
            break;
        }
        if *to_move_len + line_len >= 12 {
            return false;
        }
        line[line_len] = prev;
        line_len += 1;
        back = prev;
        back_c = prev_c;
    }

    for idx in (0..line_len).rev() {
        let p = line[idx];
        if !out.to_move_arr[..*to_move_len].contains(&p) {
            if *to_move_len >= 12 {
                return false;
            }
            out.to_move_arr[*to_move_len] = p;
            *to_move_len += 1;
        }
    }

    let mut fwd = origin.offset(move_dir);
    loop {
        if fwd == piston_pos {
            return false;
        }
        if out.to_move_arr[..*to_move_len].contains(&fwd) {
            return true;
        }
        let c = view.cell(fwd);
        if c.is_air() {
            return true;
        }
        if c.breaks_when_pushed() {
            out.push_destroy(fwd);
            return true;
        }
        if !c.is_piston_movable() {
            return false;
        }
        if *to_move_len >= 12 {
            return false;
        }
        out.to_move_arr[*to_move_len] = fwd;
        *to_move_len += 1;
        fwd = fwd.offset(move_dir);
    }
}

/// Read effective value of a named port under `rules`.
pub fn read_port_value_v(blocks: &BTreeMap<Pos, Block>, port: &Port, rules: VersionRules) -> u8 {
    let blk = get_block(blocks, port.pos);
    match port.kind {
        PortKind::BlockState => {
            if blk.is_air() {
                0
            } else {
                1
            }
        }
        PortKind::Analog => match blk {
            Block::Dust { power, .. } => *power,
            Block::Comparator { output, .. } => *output,
            Block::Repeater { powered, .. } => if *powered { 15 } else { 0 },
            Block::Target { power } => (*power).max(weak_power_of_block_v(blocks, port.pos, rules)),
            Block::Lamp { lit } => if *lit { 15 } else { 0 },
            Block::CopperBulb { lit, .. } => if *lit { 15 } else { 0 },
            Block::Torch { lit, .. } => if *lit { 15 } else { 0 },
            Block::Observer { powered, .. } => if *powered { 15 } else { 0 },
            Block::Lever { powered, .. } => if *powered { 15 } else { 0 },
            Block::Button { powered, .. } => if *powered { 15 } else { 0 },
            Block::PressurePlate { power, .. } => *power,
            Block::Tripwire { triggered } => if *triggered { 15 } else { 0 },
            Block::SculkSensor { power, .. } => *power,
            Block::DaylightDetector { power, .. } => *power,
            Block::Custom { id, props, .. } if id == "daylight_detector" => {
                props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
            }
            Block::RedstoneBlock => 15,
            Block::Piston { extended, .. } => if *extended { 15 } else { 0 },
            Block::NoteBlock { powered, .. } => if *powered { 15 } else { 0 },
            Block::Trapdoor { open } | Block::Door { open, .. } | Block::FenceGate { open } => {
                if *open { 15 } else { 0 }
            }
            Block::Rail { powered, .. } => if *powered { 15 } else { 0 },
            Block::Container { .. }
            | Block::Hopper { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. } => blk.analog_output().unwrap_or(0),
            Block::Custom { .. } if blk.analog_output().is_some() => blk.analog_output().unwrap_or(0),
            b if b.is_conductor_in(rules) => weak_power_of_block_v(blocks, port.pos, rules),
            _ => component_power_v(blocks, port.pos, None, rules),
        },
        PortKind::Digital => {
            let v = match blk {
                Block::Dust { power, .. } => *power,
                Block::Comparator { output, .. } => *output,
                Block::Repeater { powered, .. } => if *powered { 1 } else { 0 },
                Block::Target { power } => (*power).max(weak_power_of_block_v(blocks, port.pos, rules)),
                Block::Lamp { lit } => if *lit { 1 } else { 0 },
                Block::CopperBulb { lit, .. } => if *lit { 1 } else { 0 },
                Block::Torch { lit, .. } => if *lit { 1 } else { 0 },
                Block::Observer { powered, .. } => if *powered { 1 } else { 0 },
                Block::Lever { powered, .. } => if *powered { 1 } else { 0 },
                Block::Button { powered, .. } => if *powered { 1 } else { 0 },
                Block::PressurePlate { power, .. } => *power,
                Block::Tripwire { triggered } => if *triggered { 1 } else { 0 },
                Block::SculkSensor { power, .. } => *power,
                Block::DaylightDetector { power, .. } => *power,
                Block::Custom { id, props, .. } if id == "daylight_detector" => {
                    props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
                }
                Block::RedstoneBlock => 1,
                Block::Piston { extended, .. } => if *extended { 1 } else { 0 },
                Block::NoteBlock { powered, .. } => if *powered { 1 } else { 0 },
                Block::Trapdoor { open } | Block::Door { open, .. } | Block::FenceGate { open } => {
                    if *open { 1 } else { 0 }
                }
                Block::Custom { id, props, .. }
                    if id.ends_with("_trapdoor") || id.ends_with("_door") || id.ends_with("_fence_gate") =>
                {
                    if props.get("open").map(String::as_str) == Some("true") { 1 } else { 0 }
                }
                Block::Rail { powered, .. } => if *powered { 1 } else { 0 },
                b if b.is_conductor_in(rules) => weak_power_of_block_v(blocks, port.pos, rules),
                _ => component_power_v(blocks, port.pos, None, rules),
            };
            if v > 0 { 1 } else { 0 }
        }
    }
}

/// True if `blk` is a 1.19.3+ Mob Head / Skull placed on top of a Note Block (plays mob sound instead of muting!).
#[inline]
pub fn is_mob_head_block(blk: &Block) -> bool {
    matches!(
        blk,
        Block::Custom { id, .. }
            if matches!(
                id.as_str(),
                "zombie_head"
                    | "skeleton_skull"
                    | "creeper_head"
                    | "dragon_head"
                    | "wither_skeleton_skull"
                    | "piglin_head"
                    | "player_head"
            )
    )
}

/// Resolve vanilla Note Block instrument including mob heads on top and Java 26.1 ("Tiny Takeover") Copper Trumpet!
pub fn note_block_instrument_v(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    rules: VersionRules,
) -> &'static str {
    // Vanilla 1.19.3+: Mob head placed directly ON TOP of a Note Block overrides the instrument!
    if let Block::Custom { id, .. } = get_block(blocks, pos.offset(Dir::Up)) {
        match id.as_str() {
            "zombie_head" => return "zombie",
            "skeleton_skull" => return "skeleton",
            "creeper_head" => return "creeper",
            "dragon_head" => return "ender_dragon",
            "wither_skeleton_skull" => return "wither_skeleton",
            "piglin_head" => return "piglin",
            "player_head" => return "custom_head",
            _ => {}
        }
    }
    let below = get_block(blocks, pos.offset(Dir::Down));
    if rules.has_shelf_and_copper_golem {
        let cname = below.kind_name();
        if cname.contains("copper")
            && !matches!(
                cname.as_str(),
                "copper_ore" | "deepslate_copper_ore" | "raw_copper_block"
            )
        {
            let clean = cname.strip_prefix("waxed_").unwrap_or(&cname);
            return if clean.starts_with("oxidized_") {
                "trumpet_oxidized"
            } else if clean.starts_with("weathered_") {
                "trumpet_weathered"
            } else if clean.starts_with("exposed_") {
                "trumpet_exposed"
            } else {
                "trumpet"
            };
        }
    }
    match below {
        Block::Solid {
            material: Material::SoulSand,
        } => "cow_bell",
        Block::Solid {
            material: Material::HayBlock,
        } => "banjo",
        Block::Glowstone => "pling",
        Block::Solid {
            material: Material::IronBlock,
        } => "iron_xylophone",
        Block::Solid {
            material: Material::GoldBlock,
        } => "bell",
        Block::Solid {
            material: Material::EmeraldBlock,
        } => "bit",
        // Exact vanilla: Packed Ice plays `chime`, while Blue Ice plays `harp`!
        Block::Solid {
            material: Material::PackedIce,
        } => "chime",
        Block::Solid {
            material: Material::Wool(_),
        } => "guitar",
        Block::Glass
        | Block::Solid {
            material: Material::SeaLantern | Material::TintedGlass,
        } => "hat",
        Block::Falling {
            kind: GravityKind::Sand | GravityKind::RedSand | GravityKind::Gravel | GravityKind::ConcretePowder(_),
        } => "snare",
        Block::Solid {
            material: Material::OakPlanks | Material::OakLog,
        }
        | Block::Container {
            kind:
                ContainerKind::Chest
                | ContainerKind::Barrel
                | ContainerKind::Lectern
                | ContainerKind::Composter
                | ContainerKind::Shelf,
            ..
        } => "bass",
        Block::Solid {
            material:
                Material::Stone
                | Material::SmoothStone
                | Material::Cobblestone
                | Material::Deepslate
                | Material::Bricks
                | Material::Sandstone
                | Material::QuartzBlock
                | Material::Concrete(_)
                | Material::CryingObsidian
                | Material::Bedrock
                | Material::MagmaBlock,
        }
        | Block::Obsidian
        | Block::GlazedTerracotta => "basedrum",
        Block::Custom { id, .. } => match id.as_str() {
            "clay" => "flute",
            "bone_block" => "xylophone",
            "emerald_block" => "bit",
            "pumpkin" => "didgeridoo",
            "packed_ice" => "chime",
            "gold_block" => "bell",
            "iron_block" => "iron_xylophone",
            "soul_sand" => "cow_bell",
            "hay_block" => "banjo",
            "glowstone" => "pling",
            "sand" | "red_sand" | "gravel" => "snare",
            "note_block"
            | "bookshelf"
            | "chiseled_bookshelf"
            | "crafting_table"
            | "jukebox"
            | "beehive"
            | "bee_nest"
            | "chest"
            | "trapped_chest"
            | "barrel"
            | "lectern"
            | "composter" => "bass",
            "sea_lantern" | "beacon" | "tinted_glass" | "glass_pane" => "hat",
            "netherrack"
            | "blackstone"
            | "end_stone"
            | "prismarine"
            | "obsidian"
            | "crying_obsidian"
            | "bedrock"
            | "sandstone"
            | "red_sandstone"
            | "quartz_block"
            | "smooth_quartz"
            | "nether_bricks"
            | "stone_bricks"
            | "deepslate_bricks"
            | "polished_blackstone"
            | "magma_block" => "basedrum",
            _ if id.ends_with("_concrete") || id.ends_with("_terracotta") || id.ends_with("_stone") => "basedrum",
            _ if id.ends_with("_wool") => "guitar",
            _ if id.ends_with("_concrete_powder") => "snare",
            _ if id.ends_with("_planks") || id.ends_with("_log") || id.ends_with("_wood") => "bass",
            _ if id.ends_with("_stained_glass") || id.ends_with("_stained_glass_pane") || id == "glass" => "hat",
            _ => "harp",
        },
        _ => "harp",
    }
}

pub fn read_port_value(blocks: &BTreeMap<Pos, Block>, port: &Port) -> u8 {
    read_port_value_v(blocks, port, MinecraftVersion::Java1_21.rules())
}
