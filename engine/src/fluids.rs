//! How water and lava move, following Java's `FlowingFluid` cell by cell.
//!
//! Every cell of a fluid that is not a source works out its own level from its neighbours, and then the cell spreads:
//! down if it can, else to the sides, and there only towards the nearest drop. Checked against circuits recorded in
//! Java 1.21.4. What differs from the game on purpose: all cells of a fluid step on one shared clock (water every
//! 5 ticks) and not each on its own.

use std::collections::{BTreeMap, BTreeSet};

use crate::fast_hash::FastMap;
use crate::physics::{is_wl_at, note_dirty_opt, WaterFloodRecord};
use crate::mechanics::get_block;
use crate::types::{Block, Bounds, ContainerKind, Dir, FluidKind, Pos};
use crate::versions::VersionRules;
use crate::world_logic::{block_light_occlusion_mask, face_mask, face_occludes_between, OCC_BOTTOM_SLAB};

const FULL_CUBE: u32 = 0x00FF_FFFF;

/// Which quarters of each face the collision shape of a block closes, in the layout of `face_occludes_between`.
/// Only blocks that can share their space with a fluid matter here.
pub fn collision_face_mask(block: &Block, rules: VersionRules) -> u32 {
    let trapdoor = |open: bool, top: bool, facing: Dir| {
        face_mask(if open {
            facing.opposite()
        } else if top {
            Dir::Up
        } else {
            Dir::Down
        })
    };
    match block {
        Block::Air | Block::Fluid { .. } | Block::BubbleColumn { .. } | Block::Dust { .. } | Block::Rail { .. } => 0,
        Block::TopSlab => block_light_occlusion_mask(block),
        Block::Trapdoor { open } => trapdoor(*open, false, Dir::North),
        Block::SculkSensor { .. } => OCC_BOTTOM_SLAB,
        Block::Repeater { .. } | Block::Comparator { .. } => face_mask(Dir::Down),
        // Water inside leaves stays there on Java. On Bedrock it runs out.
        Block::Leaves { .. } if rules.version.is_bedrock() => 0,
        Block::Leaves { .. } => FULL_CUBE,
        Block::Container { kind: ContainerKind::Chest | ContainerKind::CopperChest, .. } => 0,
        Block::Custom { id, props, .. } => {
            let facing = || props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
            if id.ends_with("_slab") {
                if props.get("type").map(String::as_str) == Some("double") {
                    return FULL_CUBE;
                }
                return block_light_occlusion_mask(block);
            }
            if id.ends_with("_stairs") {
                return block_light_occlusion_mask(block);
            }
            if id.ends_with("_trapdoor") {
                let open = props.get("open").map(String::as_str) == Some("true");
                return trapdoor(open, props.get("half").map(String::as_str) == Some("top"), facing());
            }
            if id.ends_with("_leaves") || id == "mangrove_roots" {
                return if rules.version.is_bedrock() { 0 } else { FULL_CUBE };
            }
            if id.ends_with("_grate") || id == "barrier" {
                return FULL_CUBE;
            }
            match id.as_str() {
                "sculk_sensor" | "calibrated_sculk_sensor" | "sculk_shrieker" => OCC_BOTTOM_SLAB,
                "ladder" => face_mask(facing().opposite()),
                "scaffolding" => face_mask(Dir::Up),
                "campfire" | "soul_campfire" => face_mask(Dir::Down),
                _ => 0,
            }
        }
        _ => 0,
    }
}

/// `BlockState.isSolid`: two sources make a third one only above such a block (or above another source).
fn is_solid_floor(block: &Block) -> bool {
    block.is_collidable()
        || matches!(
            block,
            Block::PressurePlate { .. } | Block::Trapdoor { .. } | Block::Door { .. } | Block::FenceGate { .. }
        )
        || matches!(block, Block::Custom { id, .. } if id.ends_with("_pressure_plate")
            || id.ends_with("_trapdoor") || id.ends_with("_door") || id.ends_with("_fence_gate") || id.ends_with("_sign"))
}

struct Flow<'a> {
    kind: FluidKind,
    /// How much a fluid loses per block: 1, or 2 for lava outside the Nether.
    drop: u8,
    /// How many blocks away it looks for a drop.
    slope: u8,
    bounds: Bounds,
    rules: VersionRules,
    blocks: &'a mut BTreeMap<Pos, Block>,
    waterlogged: &'a mut BTreeSet<Pos>,
}

/// Amount 1..=8 of a fluid in a cell, and whether it is a source.
type Level = (u8, bool);

const SOURCE: Level = (8, true);

impl Flow<'_> {
    fn at(&self, pos: Pos) -> &Block {
        get_block(self.blocks, pos)
    }

    fn level_of(&self, block: &Block, pos: Pos) -> Option<Level> {
        match block {
            Block::Fluid { kind, level } if *kind == self.kind => Some(match *level {
                0 => SOURCE,
                l if l >= 8 => (8, false),
                l => (8 - l, false),
            }),
            Block::BubbleColumn { .. } if self.kind == FluidKind::Water => Some(SOURCE),
            _ if self.kind == FluidKind::Water && is_wl_at(block, pos, self.waterlogged) => Some(SOURCE),
            _ => None,
        }
    }

    fn open_between(&self, from: &Block, to: &Block, dir: Dir) -> bool {
        if matches!(from, Block::Air | Block::Fluid { .. }) && matches!(to, Block::Air | Block::Fluid { .. }) {
            return true;
        }
        let (a, b) = (collision_face_mask(from, self.rules), collision_face_mask(to, self.rules));
        a != FULL_CUBE && b != FULL_CUBE && !face_occludes_between(a, b, dir)
    }

    /// Can this block give way to a fluid or share its space with one at all?
    fn can_hold_any(&self, block: &Block) -> bool {
        matches!(block, Block::Air | Block::Fluid { .. })
            || block.is_waterlogged()
            || block.is_waterloggable_in(self.rules)
            || block.is_water_breakable_in(self.rules)
    }

    /// A slab, fence, sculk sensor and so on takes in only source water: flowing water stops in front of it.
    fn can_hold(&self, block: &Block, level: Level) -> bool {
        if block.is_waterlogged() || block.is_waterloggable_in(self.rules) {
            return self.kind == FluidKind::Water && level.1;
        }
        self.can_hold_any(block)
    }

    /// The level `pos` should have, and whether nothing but fluid and solid blocks stand at its four sides.
    fn new_level(&self, pos: Pos) -> (Option<Level>, bool) {
        let block = self.at(pos);
        let (mut most, mut sources, mut shut) = (0u8, 0u8, true);
        for d in Dir::HORIZONTAL {
            let np = pos.offset(d);
            let nb = self.at(np);
            shut &= matches!(nb, Block::Fluid { .. } | Block::Solid { .. });
            if let Some((amount, source)) = self.level_of(nb, np) {
                if self.open_between(block, nb, d) {
                    sources += source as u8;
                    most = most.max(amount);
                }
            }
        }
        if sources >= 2 && self.kind == FluidKind::Water {
            let bp = pos.offset(Dir::Down);
            let below = self.at(bp);
            if is_solid_floor(below) || self.level_of(below, bp) == Some(SOURCE) {
                return (Some(SOURCE), shut);
            }
        }
        let up = pos.offset(Dir::Up);
        let above = self.at(up);
        if self.level_of(above, up).is_some() && self.open_between(block, above, Dir::Up) {
            return (Some((8, false)), shut);
        }
        ((most > self.drop).then(|| (most - self.drop, false)), shut)
    }

    fn can_enter(&self, from: &Block, to: &Block, to_pos: Pos, dir: Dir) -> bool {
        self.bounds.contains(to_pos)
            && self.level_of(to, to_pos) != Some(SOURCE)
            && self.can_hold_any(to)
            && self.open_between(from, to, dir)
    }

    fn is_hole(&self, pos: Pos) -> bool {
        let bp = pos.offset(Dir::Down);
        if !self.bounds.contains(bp) {
            return false;
        }
        let below = self.at(bp);
        self.open_between(self.at(pos), below, Dir::Down)
            && (self.level_of(below, bp).is_some() || self.can_hold(below, (8, false)))
    }

    /// Steps from `start` (one block away from `origin`) to the nearest drop, or `u8::MAX`.
    fn slope_distance(&self, origin: Pos, start: Pos) -> u8 {
        if self.is_hole(start) {
            return 0;
        }
        let mut seen = [(start, 0u8); 64];
        let (mut head, mut tail) = (0usize, 1usize);
        while head < tail {
            let (cp, dist) = seen[head];
            head += 1;
            if dist >= self.slope {
                break;
            }
            for d in Dir::HORIZONTAL {
                let np = cp.offset(d);
                if np == origin || seen[..tail].iter().any(|s| s.0 == np) {
                    continue;
                }
                let nb = self.at(np);
                if !self.can_enter(self.at(cp), nb, np, d) || !self.can_hold(nb, (8, false)) {
                    continue;
                }
                if self.is_hole(np) {
                    return dist + 1;
                }
                if tail < seen.len() {
                    seen[tail] = (np, dist + 1);
                    tail += 1;
                }
            }
        }
        u8::MAX
    }

    /// Where this cell sends fluid now.
    fn spread(&self, pos: Pos, level: Level, shut: bool, out: &mut Vec<(Pos, Level)>) {
        out.clear();
        // Most cells of a settled pool have nowhere to go.
        let bp = pos.offset(Dir::Down);
        let wet = |block: &Block| matches!(block, Block::Fluid { kind, .. } if *kind == self.kind);
        let below = self.at(bp);
        if wet(below) && !level.1 {
            return;
        }
        let block = self.at(pos);
        if !matches!(below, Block::Fluid { .. }) && self.can_enter(block, below, bp, Dir::Down) {
            if let Some(new) = self.new_level(bp).0.filter(|&l| self.can_hold(below, l)) {
                out.push((bp, new));
                let feeders = Dir::HORIZONTAL
                    .iter()
                    .filter(|&&d| self.level_of(self.at(pos.offset(d)), pos.offset(d)) == Some(SOURCE))
                    .count();
                if feeders < 3 {
                    return;
                }
                self.spread_to_sides(pos, level, out);
                return;
            }
        }
        if shut {
            return;
        }
        self.spread_to_sides(pos, level, out);
        if !level.1 && !out.is_empty() && self.is_hole(pos) {
            out.clear();
        }
    }

    fn spread_to_sides(&self, pos: Pos, level: Level, out: &mut Vec<(Pos, Level)>) {
        // Falling water spreads like a source.
        if level.0 <= self.drop {
            return;
        }
        let block = self.at(pos);
        let mut sides: [Option<(Pos, Level, bool)>; 4] = [None; 4];
        let mut count = 0;
        // Water that is there already works out its own level, so only dry cells are filled: look at those first.
        for dry in [true, false] {
            for (slot, d) in sides.iter_mut().zip(Dir::HORIZONTAL) {
                let np = pos.offset(d);
                let nb = self.at(np);
                if dry == matches!(nb, Block::Fluid { .. }) || !self.can_enter(block, nb, np, d) {
                    continue;
                }
                if let Some(new) = self.new_level(np).0.filter(|&l| self.can_hold(nb, l)) {
                    *slot = Some((np, new, dry));
                    count += 1;
                }
            }
            if count == 0 {
                return;
            }
        }
        let dist = sides.map(|s| match s {
            Some((np, ..)) if count > 1 => self.slope_distance(pos, np),
            Some(_) => 0,
            None => u8::MAX,
        });
        let best = dist.iter().zip(&sides).filter(|(_, s)| s.is_some()).map(|(d, _)| *d).min().unwrap_or(u8::MAX);
        for (d, side) in dist.iter().zip(sides) {
            if let Some((np, new, true)) = side {
                if *d == best {
                    out.push((np, new));
                }
            }
        }
    }

    fn block_for(&self, level: Level) -> Block {
        let level = match level {
            (_, true) => 0,
            (8.., false) => 8,
            (amount, false) => 8 - amount,
        };
        Block::Fluid { kind: self.kind, level }
    }
}

/// One step of all water or all lava.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_fluid(
    gt: u64,
    kind: FluidKind,
    drop: u8,
    slope: u8,
    bounds: Bounds,
    rules: VersionRules,
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &mut BTreeSet<Pos>,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
    changed: &mut Vec<Pos>,
    floods: &mut Vec<WaterFloodRecord>,
) {
    let flow = Flow { kind, drop, slope, bounds, rules, blocks, waterlogged };
    let mut cells: Vec<(Pos, Level, bool)> =
        flow.blocks.iter().filter_map(|(&p, b)| flow.level_of(b, p).map(|l| (p, l, false))).collect();
    if cells.is_empty() {
        return;
    }

    // Every cell works out its level from how things stood at the start of the step.
    let mut updates: Vec<(Pos, Option<Level>)> = Vec::new();
    for (pos, level, shut) in &mut cells {
        if level.1 {
            continue;
        }
        let (new, closed) = flow.new_level(*pos);
        *shut = closed;
        if new != Some(*level) {
            updates.push((*pos, new));
            *level = new.unwrap_or((0, false));
        }
    }
    // What was seen at the sides holds until the first change.
    let mut calm = updates.is_empty();
    for (pos, new) in updates {
        note_dirty_opt(dirty_orig, flow.blocks, pos);
        match new {
            Some(level) => {
                let block = flow.block_for(level);
                flow.blocks.insert(pos, block);
            }
            None => {
                flow.blocks.remove(&pos);
            }
        }
        changed.push(pos);
    }

    let mut out: Vec<(Pos, Level)> = Vec::new();
    for (pos, level, shut) in cells {
        if level.0 == 0 {
            continue;
        }
        flow.spread(pos, level, shut && calm, &mut out);
        calm &= out.is_empty();
        for &(p, new) in &out {
            note_dirty_opt(dirty_orig, flow.blocks, p);
            let old = get_block(flow.blocks, p);
            changed.push(p);
            if old.is_waterloggable_in(rules) {
                match flow.blocks.get_mut(&p) {
                    Some(Block::Custom { id, props, .. }) => {
                        props.insert("waterlogged".into(), "true".into());
                        if matches!(id.as_str(), "campfire" | "soul_campfire") {
                            props.insert("lit".into(), "false".into());
                        }
                    }
                    _ => {
                        flow.waterlogged.insert(p);
                    }
                }
                continue;
            }
            if old.is_water_breakable_in(rules) {
                floods.push(WaterFloodRecord { gt, pos: p, destroyed_kind: old.kind_name() });
            }
            let block = flow.block_for(new);
            flow.blocks.insert(p, block);
        }
    }
}
